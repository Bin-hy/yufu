//! Enterprise administrator delegation is superadmin-only and uses live account state.
use super::super::common::IdentityFixture;
use super::identity_browser::{BrowserCookies, http_csrf, http_login};
use super::identity_support::*;
use auth::security::identity::SecretToken;
use sea_orm::{ConnectionTrait, DbBackend, Statement};
use serde_json::{Value, json};
use std::sync::Arc;
use uuid::Uuid;
use yufu::domain::identity::{
    account::{IssuedSecret, PersonKind},
    error::IdentityError,
};
use yufu::service::identity::{
    account::AccountService,
    repository::{
        IdentityRepository, IdentityWrite, IdentityWriteResult, NewAccountWrite,
        PgIdentityRepository,
    },
};

fn service(f: &IdentityFixture) -> AccountService {
    AccountService::new(
        Arc::new(PgIdentityRepository::new(f.db.clone(), f.clock.clone())),
        f.clock.clone(),
        f.config.clone(),
    )
    .unwrap()
}

async fn create_account(f: &IdentityFixture, username: &str, developer: bool) -> i32 {
    let mut tx = repository(f).begin(&budget(f)).await.unwrap();
    let IdentityWriteResult::Account(user) = tx
        .apply(IdentityWrite::CreateAccount(NewAccountWrite {
            username: username.into(),
            nickname: username.into(),
            password_hash: SecretToken::new("fixture-unused-password".into()).unwrap(),
            person_kind: PersonKind::Employee,
            developer_enabled: developer,
        }))
        .await
        .unwrap()
    else {
        panic!("account expected")
    };
    tx.commit().await.unwrap();
    user.user_id
}

async fn account_cookies(f: &IdentityFixture, user_id: i32) -> BrowserCookies {
    let (_, secret) = center_secret(f, user_id).await;
    let mut cookies = BrowserCookies::default();
    cookies.0.insert("yufu-dev-sso".into(), secret);
    cookies
}

async fn revision(f: &IdentityFixture, user_id: i32) -> u64 {
    scalar(
        f,
        &format!("SELECT identity_revision AS value FROM \"user\" WHERE id={user_id}"),
    )
    .await as u64
}

async fn get(f: &IdentityFixture, cookies: &BrowserCookies, path: &str) -> reqwest::Response {
    f.client
        .get(format!("{}/api/v1{path}", f.base_url))
        .header("cookie", cookies.header())
        .send()
        .await
        .unwrap()
}

async fn set_administrator_http(
    f: &IdentityFixture,
    cookies: &mut BrowserCookies,
    user_id: i32,
    present: bool,
    expected_revision: u64,
) -> reqwest::Response {
    let csrf = http_csrf(f, cookies).await;
    f.client
        .patch(format!(
            "{}/api/v1/admin/administrators/{user_id}",
            f.base_url
        ))
        .header("cookie", cookies.header())
        .header("origin", &f.base_url)
        .header("x-csrf-token", csrf)
        .json(&json!({ "present": present, "expected_revision": expected_revision }))
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn identity_administrator_delegation_grants_and_revokes_live_management_access() {
    let f = IdentityFixture::start().await;
    let root = admin_id(&f).await;
    let target = create_account(&f, "delegated-admin", true).await;

    let mut root_cookies = BrowserCookies::default();
    let root_csrf = http_login(&f, &mut root_cookies).await;
    assert!(!root_csrf.is_empty());

    let listed = get(&f, &root_cookies, "/admin/administrators").await;
    assert_eq!(listed.status(), 200);
    let page: Value = listed.json().await.unwrap();
    assert!(
        page["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["user_id"] == root && item["source"] == "super")
    );

    let mut target_cookies = account_cookies(&f, target).await;
    assert_eq!(
        get(&f, &target_cookies, "/admin/administrators")
            .await
            .status(),
        403
    );
    assert_eq!(get(&f, &target_cookies, "/admin/apps").await.status(), 403);

    let granted = set_administrator_http(&f, &mut root_cookies, target, true, 0).await;
    assert_eq!(granted.status(), 200);
    let granted: Value = granted.json().await.unwrap();
    assert_eq!(granted["changed"], true);
    assert_eq!(granted["administrator"], true);
    assert_eq!(granted["revision"], 1);

    assert_eq!(get(&f, &target_cookies, "/admin/apps").await.status(), 200);
    assert_eq!(
        get(&f, &target_cookies, "/admin/accounts").await.status(),
        200
    );
    assert_eq!(
        get(&f, &target_cookies, "/admin/administrators")
            .await
            .status(),
        403,
        "delegated administrators cannot manage administrators"
    );
    assert_eq!(
        get(&f, &target_cookies, "/admin/site-settings")
            .await
            .status(),
        403,
        "delegated administrators cannot manage site settings"
    );
    assert_eq!(
        set_administrator_http(&f, &mut target_cookies, target, false, 1)
            .await
            .status(),
        403,
        "delegated administrators cannot revoke themselves"
    );

    let repeated = set_administrator_http(&f, &mut root_cookies, target, true, 1).await;
    assert_eq!(repeated.status(), 200);
    let repeated: Value = repeated.json().await.unwrap();
    assert_eq!(repeated["changed"], false);
    assert_eq!(repeated["revision"], 1);

    let revoked = set_administrator_http(&f, &mut root_cookies, target, false, 1).await;
    assert_eq!(revoked.status(), 200);
    let revoked: Value = revoked.json().await.unwrap();
    assert_eq!(revoked["changed"], true);
    assert_eq!(revoked["administrator"], false);
    assert_eq!(revoked["revision"], 2);

    assert_eq!(get(&f, &target_cookies, "/admin/apps").await.status(), 403);
    assert_eq!(
        get(&f, &target_cookies, "/admin/accounts").await.status(),
        403
    );

    let repeated_revoke = set_administrator_http(&f, &mut root_cookies, target, false, 2).await;
    assert_eq!(repeated_revoke.status(), 200);
    assert_eq!(
        repeated_revoke.json::<Value>().await.unwrap()["changed"],
        false
    );

    let people = service(&f)
        .list_administrators(&root_cookies.0["yufu-dev-sso"], 0, 50, None, &budget(&f))
        .await
        .unwrap();
    assert!(people.items.iter().all(|item| item.user_id != target));

    assert!(
        !service(&f)
            .set_administrator(
                &root_evidence_value(&f).await,
                target,
                false,
                2,
                Uuid::new_v4(),
                &budget(&f),
            )
            .await
            .unwrap()
            .changed
    );
    assert_eq!(
        scalar(
            &f,
            "SELECT COUNT(*)::bigint AS value FROM identity_audit_event WHERE action='account.administrator.change'"
        )
        .await,
        2
    );
    assert_eq!(
        scalar(
            &f,
            &format!(
                "SELECT developer_enabled::int::bigint AS value FROM \"user\" WHERE id={target}"
            )
        )
        .await,
        1,
        "revoking administrator must not remove developer qualification"
    );
    f.close().await;
}

async fn root_evidence_value(
    f: &IdentityFixture,
) -> yufu::service::identity::browser::BrowserWriteEvidence {
    let (_, secret) = center_secret(f, admin_id(f).await).await;
    write_evidence(
        f,
        Some(&secret),
        &IssuedSecret::from_entropy([12; 32]).into_response(),
    )
}

#[tokio::test]
async fn identity_administrator_grant_requires_enabled_account_and_legacy_grants_are_ignored() {
    let f = IdentityFixture::start().await;
    let root = admin_id(&f).await;
    let disabled = create_account(&f, "disabled-admin", false).await;
    f.db.execute_raw(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "UPDATE \"user\" SET enabled=false WHERE id=$1",
        [disabled.into()],
    ))
    .await
    .unwrap();

    let mut root_cookies = BrowserCookies::default();
    http_login(&f, &mut root_cookies).await;
    let root_revision = revision(&f, root).await;

    assert_eq!(
        set_administrator_http(&f, &mut root_cookies, disabled, true, 0)
            .await
            .status(),
        400
    );
    assert_eq!(
        set_administrator_http(&f, &mut root_cookies, root, false, root_revision)
            .await
            .status(),
        403,
        "the built-in super administrator cannot be revoked"
    );
    let unchanged = set_administrator_http(&f, &mut root_cookies, root, true, root_revision).await;
    assert_eq!(unchanged.status(), 200);
    assert_eq!(unchanged.json::<Value>().await.unwrap()["changed"], false);

    let legacy = create_account(&f, "legacy-authority-admin", false).await;
    f.db.execute_unprepared(&format!(
        "INSERT INTO user_authority (user_id,authority_id,allow,create_time,update_time) SELECT {legacy},id,true,NOW(),NOW() FROM authority WHERE method='GET' AND authority_uri='/admin/apps'"
    ))
    .await
    .unwrap();
    let legacy_cookies = account_cookies(&f, legacy).await;
    assert_eq!(
        get(&f, &legacy_cookies, "/admin/apps").await.status(),
        403,
        "legacy authority allows no longer grant administrator access"
    );
    f.close().await;
}

#[tokio::test]
async fn identity_administrator_revoke_requires_an_admin_configured_owner_handover() {
    let f = IdentityFixture::start().await;
    let target = create_account(&f, "admin-app-owner", false).await;
    let a = app(&f, "administrator-owner-app", false).await;
    f.db.execute_raw(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "UPDATE application SET management_mode='admin_configured' WHERE id=$1",
        [a.app.into()],
    ))
    .await
    .unwrap();
    f.db.execute_raw(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "UPDATE identity_app_member SET user_id=$2 WHERE application_id=$1 AND member_role='owner'",
        [a.app.into(), target.into()],
    ))
    .await
    .unwrap();

    let mut root_cookies = BrowserCookies::default();
    http_login(&f, &mut root_cookies).await;
    let granted = set_administrator_http(&f, &mut root_cookies, target, true, 0).await;
    assert_eq!(granted.status(), 200);
    let blocked = set_administrator_http(&f, &mut root_cookies, target, false, 1).await;
    assert_eq!(blocked.status(), 409);
    assert_eq!(
        blocked.json::<Value>().await.unwrap()["code"],
        "owner_required"
    );

    f.db.execute_raw(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "UPDATE application SET lifecycle='suspended' WHERE id=$1",
        [a.app.into()],
    ))
    .await
    .unwrap();
    let revoked = set_administrator_http(&f, &mut root_cookies, target, false, 1).await;
    assert_eq!(revoked.status(), 200);
    assert_eq!(revoked.json::<Value>().await.unwrap()["changed"], true);
    f.close().await;
}

#[tokio::test]
async fn identity_administrator_service_rejects_non_superadmin_actors() {
    let f = IdentityFixture::start().await;
    let target = create_account(&f, "service-target", false).await;
    let actor = create_account(&f, "service-actor", true).await;
    let root = root_evidence_value(&f).await;
    service(&f)
        .set_administrator(&root, actor, true, 0, Uuid::new_v4(), &budget(&f))
        .await
        .unwrap();
    let actor_evidence = {
        let (_, secret) = center_secret(&f, actor).await;
        write_evidence(
            &f,
            Some(&secret),
            &IssuedSecret::from_entropy([13; 32]).into_response(),
        )
    };
    assert_eq!(
        service(&f)
            .set_administrator(
                &actor_evidence,
                target,
                true,
                0,
                Uuid::new_v4(),
                &budget(&f),
            )
            .await
            .err(),
        Some(IdentityError::Forbidden)
    );
    let (_, actor_secret) = center_secret(&f, actor).await;
    assert_eq!(
        service(&f)
            .list_administrators(&actor_secret, 0, 50, None, &budget(&f))
            .await
            .err(),
        Some(IdentityError::Forbidden)
    );
    f.close().await;
}
