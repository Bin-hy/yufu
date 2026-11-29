use super::{super::common::IdentityFixture, identity_support::*};
use auth::security::{budget::Clock, identity::SecretToken};
use sea_orm::ConnectionTrait;
use std::sync::Arc;
use yufu::{
    domain::identity::{account::PersonKind, error::IdentityError},
    service::identity::{account_overview::AccountOverviewService, repository::*},
};

fn service(f: &IdentityFixture) -> AccountOverviewService {
    AccountOverviewService::new(Arc::new(repository(f)), f.clock.clone())
}

async fn account(f: &IdentityFixture, username: &str, developer: bool) -> i32 {
    let mut tx = repository(f).begin(&budget(f)).await.unwrap();
    let IdentityWriteResult::Account(account) = tx
        .apply(IdentityWrite::CreateAccount(NewAccountWrite {
            username: username.into(),
            nickname: username.into(),
            password_hash: SecretToken::new("fixture-unused".into()).unwrap(),
            person_kind: PersonKind::Employee,
            developer_enabled: developer,
        }))
        .await
        .unwrap()
    else {
        panic!("account")
    };
    tx.commit().await.unwrap();
    account.user_id
}

#[tokio::test]
async fn developer_overview_only_counts_apps_the_user_maintains() {
    let f = IdentityFixture::start().await;
    let owned = app(&f, "dev-overview-owned", false).await;
    let maintained = app(&f, "dev-overview-maintained", false).await;
    let developer = account(&f, "overview-developer", true).await;
    let ordinary = account(&f, "overview-ordinary", false).await;
    let admin = owned.owner;
    let at = f.clock.now().unwrap().unix_millis as i64;
    f.db.execute_unprepared(&format!(
        "UPDATE application SET lifecycle='suspended' WHERE id={}",
        owned.app
    ))
    .await
    .unwrap();
    f.db.execute_unprepared(&format!(
        "INSERT INTO identity_app_member (application_id,user_id,member_role,created_by,created_at) VALUES ({},{},'maintainer',{},{})",
        maintained.app, developer, admin, at
    ))
    .await
    .unwrap();

    let (_, developer_secret) = center_secret(&f, developer).await;
    let developer_view = service(&f)
        .developer_overview(&developer_secret, &budget(&f))
        .await
        .unwrap();
    assert_eq!(developer_view.apps, 1);
    assert_eq!(developer_view.pending_approvals, 0);
    assert_eq!(developer_view.inactive_apps, 0);
    assert_eq!(developer_view.environments_without_active_config, 1);
    assert_eq!(developer_view.environments_without_reader, 1);

    let (_, admin_secret) = center_secret(&f, admin).await;
    let admin_view = service(&f)
        .developer_overview(&admin_secret, &budget(&f))
        .await
        .unwrap();
    assert_eq!(admin_view.apps, 2);
    assert_eq!(admin_view.inactive_apps, 1);
    assert_eq!(admin_view.environments_without_active_config, 2);
    assert_eq!(admin_view.environments_without_reader, 2);

    let (_, ordinary_secret) = center_secret(&f, ordinary).await;
    assert_eq!(
        service(&f)
            .developer_overview(&ordinary_secret, &budget(&f))
            .await
            .unwrap_err(),
        IdentityError::Forbidden
    );
}
