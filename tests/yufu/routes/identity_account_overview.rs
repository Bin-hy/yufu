use super::{super::common::IdentityFixture, identity_support::*};
use auth::security::{budget::Clock, identity::SecretToken};
use sea_orm::{ConnectionTrait, DbBackend, Statement};
use std::sync::Arc;
use uuid::Uuid;
use yufu::{
    domain::identity::{account::PersonKind, application::AssignmentTarget},
    service::identity::{account_overview::AccountOverviewService, repository::*},
};

fn service(f: &IdentityFixture) -> AccountOverviewService {
    AccountOverviewService::new(Arc::new(repository(f)), f.clock.clone())
}

async fn account(f: &IdentityFixture, username: &str) -> i32 {
    let mut tx = repository(f).begin(&budget(f)).await.unwrap();
    let IdentityWriteResult::Account(account) = tx
        .apply(IdentityWrite::CreateAccount(NewAccountWrite {
            username: username.into(),
            nickname: username.into(),
            password_hash: SecretToken::new("fixture-unused".into()).unwrap(),
            person_kind: PersonKind::Employee,
            developer_enabled: false,
        }))
        .await
        .unwrap()
    else {
        panic!("account")
    };
    tx.commit().await.unwrap();
    account.user_id
}

async fn insert_event(
    f: &IdentityFixture,
    actor: Option<i32>,
    action: &str,
    at: i64,
    success: bool,
) {
    let id = Uuid::new_v4();
    let result = if success { "success" } else { "failure" };
    f.db.execute_raw(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "INSERT INTO identity_audit_event (id,request_id,actor_id,action,object_kind,object_id,happened_at,result,reason_code,change_summary,operation_id,commit_marker) VALUES ($1,$2,$3,$4,'account','fixture',$5,$6,NULL,'{}'::jsonb,NULL,$7)",
        vec![
            id.into(),
            Uuid::new_v4().into(),
            actor.into(),
            action.into(),
            at.into(),
            result.into(),
            success.then_some(id).into(),
        ],
    ))
    .await
    .unwrap();
}

#[tokio::test]
async fn account_overview_counts_access_security_and_only_own_security_events() {
    let f = IdentityFixture::start().await;
    let app = app(&f, "account-overview", false).await;
    let user = account(&f, "overview-user").await;
    let other = account(&f, "overview-other").await;
    let admin = admin_id(&f).await;
    let mut tx = repository(&f).begin(&budget(&f)).await.unwrap();
    tx.apply(IdentityWrite::SetAssignment {
        application_id: app.app,
        target: AssignmentTarget::User(user),
        present: true,
        actor_id: admin,
    })
    .await
    .unwrap();
    tx.commit().await.unwrap();
    f.db.execute_unprepared(&format!(
        "UPDATE identity_app_environment SET active_version_id='{}' WHERE id='{}'",
        app.prod_version, app.production
    ))
    .await
    .unwrap();
    f.db.execute_unprepared(&format!(
        "INSERT INTO oauth_consent (user_id,client_id,scope,create_time,update_time,environment_id,config_version_id) VALUES ({user},'fixture-client','openid',NOW(),NOW(),'{}','{}')",
        app.development, app.dev_version
    ))
    .await
    .unwrap();
    let (_, secret) = center_secret(&f, user).await;
    let now = f.clock.now().unwrap().unix_millis as i64;
    insert_event(&f, Some(user), "session.login", now - 4_000, true).await;
    insert_event(&f, Some(user), "account.profile.update", now - 3_000, true).await;
    insert_event(&f, Some(user), "token.refresh", now - 2_000, true).await;
    insert_event(&f, Some(other), "session.login", now - 1_000, true).await;

    let overview = service(&f).overview(&secret, &budget(&f)).await.unwrap();
    assert_eq!(overview.access.production, 1);
    assert_eq!(overview.access.development, 1);
    assert_eq!(overview.security.consents, 1);
    assert_eq!(overview.security.external_identities, 0);
    assert_eq!(overview.security.active_rp_sessions, 0);
    assert!(overview.security.active_centers >= 1);
    assert_eq!(overview.recent_events.len(), 2);
    let actions = overview
        .recent_events
        .iter()
        .map(|event| event.action.as_str())
        .collect::<Vec<_>>();
    assert!(actions.contains(&"session.login"));
    assert!(actions.contains(&"account.profile.update"));
    assert!(!actions.contains(&"token.refresh"));
    assert!(
        overview
            .recent_events
            .iter()
            .all(|event| event.actor_id == Some(user))
    );
}
