use super::{super::common::IdentityFixture, identity_support::*};
use auth::security::identity::SecretToken;
use std::sync::Arc;
use uuid::Uuid;
use yufu::{
    domain::identity::{
        account::{IssuedSecret, PersonKind},
        application::AssignmentTarget,
        error::IdentityError,
    },
    service::identity::{
        access_batch::{AccessBatchMutation, AccessBatchService, AssignmentChange},
        access_directory::AccessDirectoryService,
        assignment::{AssignmentMutation, AssignmentService},
        browser::BrowserWriteEvidence,
        repository::*,
    },
};

fn directory_service(f: &IdentityFixture) -> AccessDirectoryService {
    AccessDirectoryService::new(Arc::new(repository(f)), f.clock.clone())
}

fn batch_service(f: &IdentityFixture) -> AccessBatchService {
    AccessBatchService::new(Arc::new(repository(f)), f.clock.clone())
}

async fn evidence(f: &IdentityFixture, user: i32) -> BrowserWriteEvidence {
    let (_, secret) = center_secret(f, user).await;
    write_evidence(
        f,
        Some(&secret),
        &IssuedSecret::from_entropy([21; 32]).into_response(),
    )
}

async fn account(f: &IdentityFixture, username: &str) -> i32 {
    let mut tx = repository(f).begin(&budget(f)).await.unwrap();
    let IdentityWriteResult::Account(account) = tx
        .apply(IdentityWrite::CreateAccount(NewAccountWrite {
            username: username.into(),
            nickname: username.into(),
            password_hash: SecretToken::new("fixture-unused".into()).unwrap(),
            person_kind: PersonKind::Collaborator,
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

async fn group(f: &IdentityFixture, name: &str, owner: i32) -> Uuid {
    let evidence = evidence(f, owner).await;
    let receipt = AssignmentService::new(Arc::new(repository(f)), f.clock.clone())
        .mutate(
            &evidence,
            AssignmentMutation::CreateGroup {
                name: name.into(),
                description: None,
            },
            "directory-group",
            Uuid::new_v4(),
            &budget(f),
        )
        .await
        .unwrap();
    serde_json::from_value(receipt.summary["group_id"].clone()).unwrap()
}

async fn app_revision(f: &IdentityFixture, application_id: i32) -> u64 {
    scalar(
        f,
        &format!("SELECT identity_revision AS value FROM application WHERE id={application_id}"),
    )
    .await as u64
}

fn change(application_id: i32, revision: u64, target: AssignmentTarget) -> AssignmentChange {
    AssignmentChange {
        application_id,
        expected_revision: revision,
        target,
    }
}

#[tokio::test]
async fn access_directory_reports_counts_sources_and_pagination() {
    let f = IdentityFixture::start().await;
    let a = app(&f, "access-directory", false).await;
    let empty = app(&f, "access-directory-empty", false).await;
    let u1 = account(&f, "directory-u1").await;
    let u2 = account(&f, "directory-u2").await;
    let u3 = account(&f, "directory-u3").await;
    let group_id = group(&f, "Directory group", a.owner).await;
    let e = evidence(&f, a.owner).await;
    let batch = batch_service(&f);
    batch
        .mutate(
            &e,
            AccessBatchMutation::SetGroupMembers {
                group_id,
                present: true,
                user_ids: vec![u1, u2],
                expected_revision: 0,
            },
            "directory-members",
            Uuid::new_v4(),
            &budget(&f),
        )
        .await
        .unwrap();
    batch
        .mutate(
            &e,
            AccessBatchMutation::SetAssignments {
                present: true,
                changes: vec![
                    change(a.app, 0, AssignmentTarget::Group(group_id)),
                    change(a.app, 0, AssignmentTarget::User(u2)),
                    change(a.app, 0, AssignmentTarget::User(u3)),
                ],
            },
            "directory-assignments",
            Uuid::new_v4(),
            &budget(&f),
        )
        .await
        .unwrap();
    let revision = app_revision(&f, a.app).await;
    batch
        .mutate(
            &e,
            AccessBatchMutation::SetTestUsers {
                application_id: a.app,
                environment_id: a.development,
                present: true,
                user_ids: vec![u1],
                expected_revision: revision,
            },
            "directory-test-user",
            Uuid::new_v4(),
            &budget(&f),
        )
        .await
        .unwrap();

    let (_, secret) = center_secret(&f, a.owner).await;
    let service = directory_service(&f);
    let apps = service
        .apps(&secret, 0, 10, Some("access-directory"), &budget(&f))
        .await
        .unwrap();
    assert_eq!(apps.items.len(), 2);
    let app = apps
        .items
        .iter()
        .find(|item| item.application_id == a.app)
        .expect("app");
    assert_eq!(app.counts.direct_users, 2);
    assert_eq!(app.counts.direct_groups, 1);
    assert_eq!(app.counts.effective_users, 3);
    assert_eq!(app.counts.test_users, 1);
    let empty_app = apps
        .items
        .iter()
        .find(|item| item.application_id == empty.app)
        .expect("empty app");
    assert_eq!(empty_app.counts.effective_users, 0);
    let first = service
        .apps(&secret, 0, 1, Some("access-directory"), &budget(&f))
        .await
        .unwrap();
    assert_eq!(first.items.len(), 1);
    assert!(first.next.is_some());

    let detail = service.app(&secret, a.app, &budget(&f)).await.unwrap();
    assert_eq!(detail.development_environment_id, a.development);
    assert_eq!(detail.direct_assignments.len(), 3);
    assert_eq!(detail.test_users.len(), 1);
    assert_eq!(detail.counts.effective_users, 3);

    let members = service
        .app_members(&secret, a.app, 0, 50, None, &budget(&f))
        .await
        .unwrap();
    assert_eq!(members.items.len(), 3);
    let u2_member = members
        .items
        .iter()
        .find(|member| member.user_id == u2)
        .expect("u2");
    assert_eq!(u2_member.sources.len(), 2);
    and_sources(&u2_member.sources, "Directory group");

    let groups = service
        .groups(&secret, None, 10, Some("Directory"), &budget(&f))
        .await
        .unwrap();
    assert_eq!(groups.items.len(), 1);
    assert_eq!(groups.items[0].member_count, 2);
    assert_eq!(groups.items[0].app_count, 1);
    let group_detail = service.group(&secret, group_id, &budget(&f)).await.unwrap();
    assert_eq!(group_detail.member_count, 2);
    assert_eq!(group_detail.app_count, 1);
    let group_members = service
        .group_members(&secret, group_id, 0, 50, None, &budget(&f))
        .await
        .unwrap();
    assert_eq!(group_members.items.len(), 2);
    let group_apps = service
        .group_apps(&secret, group_id, 0, 50, None, &budget(&f))
        .await
        .unwrap();
    assert_eq!(group_apps.items.len(), 1);
    assert_eq!(group_apps.items[0].application_id, a.app);

    let accounts = service
        .accounts(&secret, 0, 10, Some("directory-u"), None, &budget(&f))
        .await
        .unwrap();
    assert_eq!(accounts.items.len(), 3);
    let u1_row = accounts
        .items
        .iter()
        .find(|row| row.user_id == u1)
        .expect("u1");
    assert_eq!(
        (
            u1_row.direct_apps,
            u1_row.inherited_apps,
            u1_row.effective_apps
        ),
        (0, 1, 1)
    );
    let u2_row = accounts
        .items
        .iter()
        .find(|row| row.user_id == u2)
        .expect("u2");
    assert_eq!(
        (
            u2_row.direct_apps,
            u2_row.inherited_apps,
            u2_row.effective_apps
        ),
        (1, 1, 1)
    );
    let u3_row = accounts
        .items
        .iter()
        .find(|row| row.user_id == u3)
        .expect("u3");
    assert_eq!(
        (
            u3_row.direct_apps,
            u3_row.inherited_apps,
            u3_row.effective_apps
        ),
        (1, 0, 1)
    );

    let account_detail = service.account(&secret, u2, &budget(&f)).await.unwrap();
    assert_eq!(account_detail.groups.len(), 1);
    assert_eq!(account_detail.groups[0].group_id, group_id);
    let account_apps = service
        .account_apps(&secret, u2, 0, 50, None, &budget(&f))
        .await
        .unwrap();
    assert_eq!(account_apps.items.len(), 1);
    assert_eq!(account_apps.items[0].application_id, a.app);
    assert_eq!(account_apps.items[0].sources.len(), 2);

    assert_eq!(
        scalar(
            &f,
            "SELECT COUNT(*)::bigint AS value FROM pg_indexes WHERE indexname='identity_assignment_user'"
        )
        .await,
        1
    );
}

fn and_sources(sources: &[yufu::domain::identity::access::AccessSource], label: &str) {
    assert!(sources.iter().any(|source| source.label == label));
}

#[tokio::test]
async fn access_directory_requires_admin_and_indexes_user_direct_assignments() {
    let f = IdentityFixture::start().await;
    let a = app(&f, "access-directory-auth", false).await;
    let ordinary = account(&f, "directory-ordinary").await;
    let (_, secret) = center_secret(&f, ordinary).await;
    assert_eq!(
        directory_service(&f)
            .apps(&secret, 0, 25, None, &budget(&f))
            .await
            .unwrap_err(),
        IdentityError::Forbidden
    );
    let (_, admin) = center_secret(&f, a.owner).await;
    assert!(
        directory_service(&f)
            .apps(&admin, 0, 25, None, &budget(&f))
            .await
            .is_ok()
    );
}
