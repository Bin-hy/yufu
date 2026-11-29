use super::{super::common::IdentityFixture, identity_support::*};
use auth::security::identity::SecretToken;
use sea_orm::{ConnectionTrait, DbBackend, Statement};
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

fn batch_service(f: &IdentityFixture) -> AccessBatchService {
    AccessBatchService::new(Arc::new(repository(f)), f.clock.clone())
}

fn directory_service(f: &IdentityFixture) -> AccessDirectoryService {
    AccessDirectoryService::new(Arc::new(repository(f)), f.clock.clone())
}

fn assignment_service(f: &IdentityFixture) -> AssignmentService {
    AssignmentService::new(Arc::new(repository(f)), f.clock.clone())
}

async fn evidence(f: &IdentityFixture, user: i32) -> BrowserWriteEvidence {
    let (_, secret) = center_secret(f, user).await;
    write_evidence(
        f,
        Some(&secret),
        &IssuedSecret::from_entropy([19; 32]).into_response(),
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
    let receipt = assignment_service(f)
        .mutate(
            &evidence,
            AssignmentMutation::CreateGroup {
                name: name.into(),
                description: None,
            },
            "access-group",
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

async fn group_revision(f: &IdentityFixture, group_id: Uuid) -> u64 {
    scalar(
        f,
        &format!("SELECT revision AS value FROM identity_user_group WHERE id='{group_id}'"),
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
async fn access_batch_assignments_are_atomic_idempotent_and_revision_checked() {
    let f = IdentityFixture::start().await;
    let a = app(&f, "access-batch-assign", false).await;
    let u1 = account(&f, "access-batch-u1").await;
    let u2 = account(&f, "access-batch-u2").await;
    let u3 = account(&f, "access-batch-u3").await;
    let group_id = group(&f, "Access batch group", a.owner).await;
    let e = evidence(&f, a.owner).await;
    let service = batch_service(&f);

    let add = AccessBatchMutation::SetAssignments {
        present: true,
        changes: vec![
            change(a.app, 0, AssignmentTarget::User(u2)),
            change(a.app, 0, AssignmentTarget::Group(group_id)),
        ],
    };
    let receipt = service
        .mutate(
            &e,
            add.clone(),
            "access-batch-add",
            Uuid::new_v4(),
            &budget(&f),
        )
        .await
        .unwrap();
    assert_eq!(
        scalar(
            &f,
            &format!(
                "SELECT COUNT(*)::bigint AS value FROM identity_app_assignment WHERE application_id={}",
                a.app
            )
        )
        .await,
        2
    );
    assert_eq!(app_revision(&f, a.app).await, 1);
    assert_eq!(receipt.summary["affected_count"].as_u64(), Some(2));
    assert!(
        !receipt
            .summary
            .to_string()
            .to_lowercase()
            .contains("secret")
    );
    assert_eq!(
        scalar(
            &f,
            "SELECT COUNT(*)::bigint AS value FROM identity_audit_event WHERE action='access.assignments.batch'"
        )
        .await,
        1
    );

    let repeat = service
        .mutate(&e, add, "access-batch-add", Uuid::new_v4(), &budget(&f))
        .await
        .unwrap();
    assert_eq!(receipt.operation_id, repeat.operation_id);
    assert_eq!(app_revision(&f, a.app).await, 1);

    let different = AccessBatchMutation::SetAssignments {
        present: true,
        changes: vec![change(a.app, 1, AssignmentTarget::User(u3))],
    };
    assert_eq!(
        service
            .mutate(
                &e,
                different,
                "access-batch-add",
                Uuid::new_v4(),
                &budget(&f)
            )
            .await
            .unwrap_err(),
        IdentityError::Conflict
    );

    let stale = AccessBatchMutation::SetAssignments {
        present: true,
        changes: vec![change(a.app, 0, AssignmentTarget::User(u3))],
    };
    assert_eq!(
        service
            .mutate(&e, stale, "access-batch-stale", Uuid::new_v4(), &budget(&f))
            .await
            .unwrap_err(),
        IdentityError::Conflict
    );
    assert_eq!(app_revision(&f, a.app).await, 1);

    let invalid = AccessBatchMutation::SetAssignments {
        present: true,
        changes: vec![
            change(a.app, 1, AssignmentTarget::User(u3)),
            change(a.app, 1, AssignmentTarget::User(999_999)),
        ],
    };
    assert_eq!(
        service
            .mutate(
                &e,
                invalid,
                "access-batch-invalid",
                Uuid::new_v4(),
                &budget(&f)
            )
            .await
            .unwrap_err(),
        IdentityError::Forbidden
    );
    assert_eq!(
        scalar(
            &f,
            &format!(
                "SELECT COUNT(*)::bigint AS value FROM identity_app_assignment WHERE application_id={}",
                a.app
            )
        )
        .await,
        2
    );
    assert_eq!(app_revision(&f, a.app).await, 1);

    let add_third = AccessBatchMutation::SetAssignments {
        present: true,
        changes: vec![change(a.app, 1, AssignmentTarget::User(u3))],
    };
    service
        .mutate(
            &e,
            add_third,
            "access-batch-third",
            Uuid::new_v4(),
            &budget(&f),
        )
        .await
        .unwrap();
    assert_eq!(app_revision(&f, a.app).await, 2);

    service
        .mutate(
            &e,
            AccessBatchMutation::SetGroupMembers {
                group_id,
                present: true,
                user_ids: vec![u2],
                expected_revision: 0,
            },
            "access-batch-member",
            Uuid::new_v4(),
            &budget(&f),
        )
        .await
        .unwrap();
    assert_eq!(group_revision(&f, group_id).await, 1);

    let revision = app_revision(&f, a.app).await;
    service
        .mutate(
            &e,
            AccessBatchMutation::SetAssignments {
                present: false,
                changes: vec![change(a.app, revision, AssignmentTarget::User(u2))],
            },
            "access-batch-remove-direct",
            Uuid::new_v4(),
            &budget(&f),
        )
        .await
        .unwrap();
    let (_, secret) = center_secret(&f, a.owner).await;
    let members = directory_service(&f)
        .app_members(&secret, a.app, 0, 50, None, &budget(&f))
        .await
        .unwrap();
    let u2_member = members
        .items
        .iter()
        .find(|member| member.user_id == u2)
        .expect("u2 keeps group access");
    assert!(
        u2_member
            .sources
            .iter()
            .any(|source| source.label == "Access batch group")
    );

    let oversized = AccessBatchMutation::SetAssignments {
        present: true,
        changes: (1..=51)
            .map(|id| change(a.app, revision, AssignmentTarget::User(id)))
            .collect(),
    };
    assert_eq!(
        service
            .mutate(
                &e,
                oversized,
                "access-batch-too-large",
                Uuid::new_v4(),
                &budget(&f)
            )
            .await
            .unwrap_err(),
        IdentityError::InvalidInput
    );
    assert!(u1 > 0);
}

#[tokio::test]
async fn access_batch_group_members_and_test_users_are_revisioned() {
    let f = IdentityFixture::start().await;
    let a = app(&f, "access-batch-members", false).await;
    let u1 = account(&f, "access-batch-m1").await;
    let u2 = account(&f, "access-batch-m2").await;
    let group_id = group(&f, "Access member group", a.owner).await;
    let e = evidence(&f, a.owner).await;
    let service = batch_service(&f);

    service
        .mutate(
            &e,
            AccessBatchMutation::SetGroupMembers {
                group_id,
                present: true,
                user_ids: vec![u1, u2],
                expected_revision: 0,
            },
            "access-member-add",
            Uuid::new_v4(),
            &budget(&f),
        )
        .await
        .unwrap();
    assert_eq!(group_revision(&f, group_id).await, 1);
    assert_eq!(
        scalar(
            &f,
            &format!(
                "SELECT COUNT(*)::bigint AS value FROM identity_group_member WHERE group_id='{group_id}'"
            )
        )
        .await,
        2
    );
    service
        .mutate(
            &e,
            AccessBatchMutation::SetGroupMembers {
                group_id,
                present: true,
                user_ids: vec![u1, u2],
                expected_revision: 1,
            },
            "access-member-repeat",
            Uuid::new_v4(),
            &budget(&f),
        )
        .await
        .unwrap();
    assert_eq!(group_revision(&f, group_id).await, 1);
    service
        .mutate(
            &e,
            AccessBatchMutation::SetGroupMembers {
                group_id,
                present: false,
                user_ids: vec![u2],
                expected_revision: 1,
            },
            "access-member-remove",
            Uuid::new_v4(),
            &budget(&f),
        )
        .await
        .unwrap();
    assert_eq!(group_revision(&f, group_id).await, 2);

    let revision = app_revision(&f, a.app).await;
    service
        .mutate(
            &e,
            AccessBatchMutation::SetTestUsers {
                application_id: a.app,
                environment_id: a.development,
                present: true,
                user_ids: vec![u1, u2],
                expected_revision: revision,
            },
            "access-test-user-add",
            Uuid::new_v4(),
            &budget(&f),
        )
        .await
        .unwrap();
    assert_eq!(app_revision(&f, a.app).await, revision + 1);
    assert_eq!(
        scalar(
            &f,
            &format!(
                "SELECT COUNT(*)::bigint AS value FROM identity_app_test_user WHERE environment_id='{}'",
                a.development
            )
        )
        .await,
        2
    );
    let revision = app_revision(&f, a.app).await;
    service
        .mutate(
            &e,
            AccessBatchMutation::SetTestUsers {
                application_id: a.app,
                environment_id: a.development,
                present: false,
                user_ids: vec![u1],
                expected_revision: revision,
            },
            "access-test-user-remove",
            Uuid::new_v4(),
            &budget(&f),
        )
        .await
        .unwrap();
    assert_eq!(app_revision(&f, a.app).await, revision + 1);
    assert_eq!(
        scalar(
            &f,
            &format!(
                "SELECT COUNT(*)::bigint AS value FROM identity_app_test_user WHERE environment_id='{}'",
                a.development
            )
        )
        .await,
        1
    );

    let revision = app_revision(&f, a.app).await;
    assert_eq!(
        service
            .mutate(
                &e,
                AccessBatchMutation::SetTestUsers {
                    application_id: a.app,
                    environment_id: a.production,
                    present: true,
                    user_ids: vec![u1],
                    expected_revision: revision,
                },
                "access-test-user-production",
                Uuid::new_v4(),
                &budget(&f),
            )
            .await
            .unwrap_err(),
        IdentityError::InvalidInput
    );
}

#[tokio::test]
async fn access_batch_ordinary_account_is_forbidden() {
    let f = IdentityFixture::start().await;
    let a = app(&f, "access-batch-auth", false).await;
    let ordinary = account(&f, "access-batch-ordinary").await;
    let e = evidence(&f, ordinary).await;
    let service = batch_service(&f);
    assert_eq!(
        service
            .mutate(
                &e,
                AccessBatchMutation::SetAssignments {
                    present: true,
                    changes: vec![change(a.app, 0, AssignmentTarget::User(ordinary))],
                },
                "access-batch-ordinary",
                Uuid::new_v4(),
                &budget(&f),
            )
            .await
            .unwrap_err(),
        IdentityError::Forbidden
    );
    let (_, secret) = center_secret(&f, ordinary).await;
    assert_eq!(
        directory_service(&f)
            .apps(&secret, 0, 25, None, &budget(&f))
            .await
            .unwrap_err(),
        IdentityError::Forbidden
    );
}

#[tokio::test]
async fn access_batch_large_group_member_change_only_loads_requested_users() {
    let f = IdentityFixture::start().await;
    let a = app(&f, "access-batch-large", false).await;
    let group_id = Uuid::new_v4();
    let hash = bcrypt::hash("bulk", 4).unwrap();
    f.db.execute_raw(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "INSERT INTO \"user\" (username,password,nickname,role_id,description,create_time,update_time)
         SELECT 'bulk-'||g,$1,'Bulk '||g,2,'',NOW(),NOW() FROM generate_series(1,1001) g",
        [hash.into()],
    ))
    .await
    .unwrap();
    f.db.execute_raw(Statement::from_sql_and_values(
        DbBackend::Postgres,
        "INSERT INTO identity_user_group (id,name,description,revision,created_by,created_at,updated_at) VALUES ($1,'Large access group',NULL,0,$2,0,0)",
        [group_id.into(), a.owner.into()],
    ))
    .await
    .unwrap();
    f.db.execute_unprepared(&format!(
        "INSERT INTO identity_group_member (group_id,user_id,created_by,created_at)
         SELECT '{group_id}',id,{},(extract(epoch from now())*1000)::bigint FROM \"user\" WHERE username LIKE 'bulk-%'",
        a.owner
    ))
    .await
    .unwrap();
    let member = scalar(
        &f,
        "SELECT MIN(id)::bigint AS value FROM \"user\" WHERE username LIKE 'bulk-%'",
    )
    .await as i32;
    let e = evidence(&f, a.owner).await;
    batch_service(&f)
        .mutate(
            &e,
            AccessBatchMutation::SetGroupMembers {
                group_id,
                present: false,
                user_ids: vec![member],
                expected_revision: 0,
            },
            "access-large-remove",
            Uuid::new_v4(),
            &budget(&f),
        )
        .await
        .unwrap();
    assert_eq!(group_revision(&f, group_id).await, 1);
    assert_eq!(
        scalar(
            &f,
            &format!(
                "SELECT COUNT(*)::bigint AS value FROM identity_group_member WHERE group_id='{group_id}'"
            )
        )
        .await,
        1000
    );
    let (_, secret) = center_secret(&f, a.owner).await;
    let detail = directory_service(&f)
        .group(&secret, group_id, &budget(&f))
        .await
        .unwrap();
    assert_eq!(detail.member_count, 1000);
    let page = directory_service(&f)
        .group_members(&secret, group_id, 0, 50, None, &budget(&f))
        .await
        .unwrap();
    assert_eq!(page.items.len(), 50);
}
