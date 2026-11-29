//! Atomic access batch mutations over the shared identity transaction.
use super::{
    account::{authenticate_current_actor, read_current_actor},
    browser::BrowserWriteEvidence,
    repository::*,
    transaction::{IdentityUnitOfWork, execute_identity},
};
use crate::{
    domain::identity::{
        application::{AppEnvironmentKind, AssignmentTarget},
        error::IdentityError,
        operation::IdentityOperation,
        registration::validate_idempotency_key,
        session::IdentityRevocationScope,
    },
    service::security::repository::now,
};
use auth::security::budget::{Clock, SecurityBudget};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
use uuid::Uuid;

const MAX_BATCH: usize = 50;
const MAX_PAIRS: usize = 10_000;

#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum AccessBatchMutation {
    SetAssignments {
        present: bool,
        changes: Vec<AssignmentChange>,
    },
    SetGroupMembers {
        group_id: Uuid,
        present: bool,
        user_ids: Vec<i32>,
        expected_revision: u64,
    },
    SetTestUsers {
        application_id: i32,
        environment_id: Uuid,
        present: bool,
        user_ids: Vec<i32>,
        expected_revision: u64,
    },
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct AssignmentChange {
    pub application_id: i32,
    pub expected_revision: u64,
    pub target: AssignmentTarget,
}

impl AccessBatchMutation {
    fn kind(&self) -> &'static str {
        match self {
            Self::SetAssignments { .. } => "access.assignments.batch",
            Self::SetGroupMembers { .. } => "group.members.batch",
            Self::SetTestUsers { .. } => "application.test_users.batch",
        }
    }

    fn operation(&self) -> IdentityOperation {
        match self {
            Self::SetAssignments { .. } => IdentityOperation::AccessAssignmentBatch,
            Self::SetGroupMembers { .. } => IdentityOperation::GroupMemberBatch,
            Self::SetTestUsers { .. } => IdentityOperation::ApplicationTestUserBatch,
        }
    }

    fn normalize(&mut self) -> Result<(), IdentityError> {
        match self {
            Self::SetAssignments { changes, .. } => {
                if changes.is_empty() || changes.len() > MAX_BATCH {
                    return Err(IdentityError::InvalidInput);
                }
                let mut by_app: BTreeMap<i32, u64> = BTreeMap::new();
                let mut seen: BTreeSet<(i32, AssignmentTarget)> = BTreeSet::new();
                for change in changes.iter() {
                    if change.application_id <= 0
                        || change.expected_revision >= i64::MAX as u64
                        || !target_valid(&change.target)
                    {
                        return Err(IdentityError::InvalidInput);
                    }
                    if let Some(expected) =
                        by_app.insert(change.application_id, change.expected_revision)
                        && expected != change.expected_revision
                    {
                        return Err(IdentityError::InvalidInput);
                    }
                    if !seen.insert((change.application_id, change.target.clone())) {
                        return Err(IdentityError::InvalidInput);
                    }
                }
                changes.sort_by(|left, right| {
                    (left.application_id, &left.target).cmp(&(right.application_id, &right.target))
                });
            }
            Self::SetGroupMembers {
                group_id,
                user_ids,
                expected_revision,
                ..
            } => {
                if group_id.is_nil()
                    || *expected_revision >= i64::MAX as u64
                    || !normalize_ids(user_ids)
                {
                    return Err(IdentityError::InvalidInput);
                }
            }
            Self::SetTestUsers {
                application_id,
                environment_id,
                user_ids,
                expected_revision,
                ..
            } => {
                if *application_id <= 0
                    || environment_id.is_nil()
                    || *expected_revision >= i64::MAX as u64
                    || !normalize_ids(user_ids)
                {
                    return Err(IdentityError::InvalidInput);
                }
            }
        }
        Ok(())
    }
}

fn target_valid(target: &AssignmentTarget) -> bool {
    match target {
        AssignmentTarget::User(id) => *id > 0,
        AssignmentTarget::Group(id) => !id.is_nil(),
    }
}

fn normalize_ids(user_ids: &mut Vec<i32>) -> bool {
    if user_ids.is_empty() || user_ids.len() > MAX_BATCH || user_ids.iter().any(|id| *id <= 0) {
        return false;
    }
    user_ids.sort_unstable();
    user_ids.dedup();
    true
}

pub struct AccessBatchService {
    repository: Arc<dyn IdentityRepository>,
    clock: Arc<dyn Clock>,
}

impl AccessBatchService {
    pub fn new(repository: Arc<dyn IdentityRepository>, clock: Arc<dyn Clock>) -> Self {
        Self { repository, clock }
    }

    pub async fn mutate(
        &self,
        evidence: &BrowserWriteEvidence,
        mut mutation: AccessBatchMutation,
        key: &str,
        request_id: Uuid,
        budget: &SecurityBudget,
    ) -> Result<SafeOperationReceipt, IdentityError> {
        validate_idempotency_key(key)?;
        mutation.normalize()?;
        let hash = hex::encode(Sha256::digest(
            serde_json::to_vec(&mutation).map_err(|_| IdentityError::InvalidInput)?,
        ));
        execute_identity(
            self.repository.as_ref(),
            budget,
            &AccessBatchUnit {
                service: self,
                evidence,
                mutation: &mutation,
                key,
                request_id,
                hash: &hash,
                operation_id: Uuid::new_v4(),
            },
        )
        .await
    }
}

struct PlannedApp {
    expected: Option<u64>,
    workspace: ApplicationWorkspace,
}

struct GroupPlan {
    group_id: Uuid,
    expected_revision: u64,
    app_ids: Vec<i32>,
    current_members: Vec<i32>,
}

struct TestUserPlan {
    current_users: Vec<i32>,
}

struct AccessBatchPlan {
    locks: IdentityLockScope,
    apps: Vec<PlannedApp>,
    groups: Vec<GroupWorkspace>,
    group: Option<GroupPlan>,
    test_users: Option<TestUserPlan>,
    pairs: BTreeSet<(Uuid, i32)>,
    revocations: Vec<(IdentityRevocationScope, IdentityRevocationPlan)>,
    rp_ids: Vec<Uuid>,
}

impl AccessBatchPlan {
    async fn load(
        tx: &mut dyn IdentityTransaction,
        mutation: &AccessBatchMutation,
    ) -> Result<Self, IdentityError> {
        match mutation {
            AccessBatchMutation::SetAssignments { present, changes } => {
                Self::load_assignments(tx, *present, changes).await
            }
            AccessBatchMutation::SetGroupMembers {
                group_id,
                present,
                user_ids,
                expected_revision,
            } => {
                Self::load_group_members(tx, *group_id, *present, user_ids, *expected_revision)
                    .await
            }
            AccessBatchMutation::SetTestUsers {
                application_id,
                environment_id,
                present,
                user_ids,
                expected_revision,
            } => {
                Self::load_test_users(
                    tx,
                    *application_id,
                    *environment_id,
                    *present,
                    user_ids,
                    *expected_revision,
                )
                .await
            }
        }
    }

    async fn load_assignments(
        tx: &mut dyn IdentityTransaction,
        present: bool,
        changes: &[AssignmentChange],
    ) -> Result<Self, IdentityError> {
        let mut app_ids = BTreeSet::new();
        let mut expected = BTreeMap::new();
        let mut direct_users = BTreeSet::new();
        let mut target_groups = BTreeSet::new();
        for change in changes {
            app_ids.insert(change.application_id);
            expected.insert(change.application_id, change.expected_revision);
            match &change.target {
                AssignmentTarget::User(id) => {
                    direct_users.insert(*id);
                }
                AssignmentTarget::Group(id) => {
                    target_groups.insert(*id);
                }
            }
        }
        let mut keys = Vec::new();
        let mut apps = Vec::new();
        for app_id in app_ids {
            let workspace = tx.application_workspace(app_id).await?;
            keys.push(IdentityLockKey::Application(app_id));
            keys.extend(workspace.locks.keys().iter().cloned());
            apps.push(PlannedApp {
                expected: expected.get(&app_id).copied(),
                workspace,
            });
        }
        let mut groups = Vec::new();
        let mut users = direct_users.clone();
        for group_id in target_groups {
            let group = tx.group_workspace(group_id).await?;
            keys.push(IdentityLockKey::Group(group_id));
            keys.extend(group.members.iter().map(|id| IdentityLockKey::User(*id)));
            users.extend(group.members.iter().copied());
            groups.push(group);
        }
        if present {
            for user_id in &direct_users {
                require_enabled(tx, *user_id).await?;
            }
        }
        keys.extend(users.iter().map(|id| IdentityLockKey::User(*id)));
        let (pairs, revocations, rp_ids) = plan_effects(tx, &apps, &users, &mut keys).await?;
        let locks = IdentityLockScope::new(keys)?;
        Ok(Self {
            locks,
            apps,
            groups,
            group: None,
            test_users: None,
            pairs,
            revocations,
            rp_ids,
        })
    }

    async fn load_group_members(
        tx: &mut dyn IdentityTransaction,
        group_id: Uuid,
        present: bool,
        user_ids: &[i32],
        expected_revision: u64,
    ) -> Result<Self, IdentityError> {
        let Some((_revision, app_ids)) = tx.group_access_meta(group_id).await? else {
            return Err(IdentityError::NotFound);
        };
        let current_members = tx.group_member_subset(group_id, user_ids).await?;
        let mut keys = vec![IdentityLockKey::Group(group_id)];
        if present {
            for user_id in user_ids {
                require_enabled(tx, *user_id).await?;
            }
        }
        keys.extend(user_ids.iter().map(|id| IdentityLockKey::User(*id)));
        let mut apps = Vec::new();
        for app_id in &app_ids {
            let workspace = tx.application_workspace(*app_id).await?;
            keys.push(IdentityLockKey::Application(*app_id));
            keys.extend(workspace.locks.keys().iter().cloned());
            apps.push(PlannedApp {
                expected: None,
                workspace,
            });
        }
        let users = user_ids.iter().copied().collect::<BTreeSet<_>>();
        let (pairs, revocations, rp_ids) = plan_effects(tx, &apps, &users, &mut keys).await?;
        Ok(Self {
            locks: IdentityLockScope::new(keys)?,
            apps,
            groups: Vec::new(),
            group: Some(GroupPlan {
                group_id,
                expected_revision,
                app_ids,
                current_members,
            }),
            test_users: None,
            pairs,
            revocations,
            rp_ids,
        })
    }

    async fn load_test_users(
        tx: &mut dyn IdentityTransaction,
        application_id: i32,
        environment_id: Uuid,
        present: bool,
        user_ids: &[i32],
        expected_revision: u64,
    ) -> Result<Self, IdentityError> {
        let workspace = tx.application_workspace(application_id).await?;
        let environment = workspace
            .environments
            .iter()
            .find(|environment| environment.environment_id == environment_id)
            .ok_or(IdentityError::NotFound)?;
        if environment.kind != AppEnvironmentKind::Development {
            return Err(IdentityError::InvalidInput);
        }
        let current_users = tx.test_user_subset(environment_id, user_ids).await?;
        let mut keys = vec![
            IdentityLockKey::Application(application_id),
            IdentityLockKey::Environment(environment_id),
        ];
        keys.extend(workspace.locks.keys().iter().cloned());
        if present {
            for user_id in user_ids {
                require_enabled(tx, *user_id).await?;
            }
        }
        keys.extend(user_ids.iter().map(|id| IdentityLockKey::User(*id)));
        let mut pairs = BTreeSet::new();
        for user_id in user_ids {
            pairs.insert((environment_id, *user_id));
        }
        if pairs.len() > MAX_PAIRS {
            return Err(IdentityError::InvalidInput);
        }
        let (revocations, rp_ids) = plan_revocations(tx, &pairs, &mut keys).await?;
        Ok(Self {
            locks: IdentityLockScope::new(keys)?,
            apps: vec![PlannedApp {
                expected: Some(expected_revision),
                workspace,
            }],
            groups: Vec::new(),
            group: None,
            test_users: Some(TestUserPlan { current_users }),
            pairs,
            revocations,
            rp_ids,
        })
    }
}

async fn plan_effects(
    tx: &mut dyn IdentityTransaction,
    apps: &[PlannedApp],
    users: &BTreeSet<i32>,
    keys: &mut Vec<IdentityLockKey>,
) -> Result<
    (
        BTreeSet<(Uuid, i32)>,
        Vec<(IdentityRevocationScope, IdentityRevocationPlan)>,
        Vec<Uuid>,
    ),
    IdentityError,
> {
    let mut pairs = BTreeSet::new();
    for app in apps {
        for environment in &app.workspace.environments {
            for user_id in users {
                pairs.insert((environment.environment_id, *user_id));
            }
        }
    }
    if pairs.len() > MAX_PAIRS {
        return Err(IdentityError::InvalidInput);
    }
    let (revocations, rp_ids) = plan_revocations(tx, &pairs, keys).await?;
    Ok((pairs, revocations, rp_ids))
}

async fn plan_revocations(
    tx: &mut dyn IdentityTransaction,
    pairs: &BTreeSet<(Uuid, i32)>,
    keys: &mut Vec<IdentityLockKey>,
) -> Result<
    (
        Vec<(IdentityRevocationScope, IdentityRevocationPlan)>,
        Vec<Uuid>,
    ),
    IdentityError,
> {
    let mut revocations = Vec::with_capacity(pairs.len());
    let mut rp_ids = BTreeSet::new();
    for (environment_id, user_id) in pairs {
        let scope = IdentityRevocationScope::EnvironmentUser {
            environment_id: *environment_id,
            user_id: *user_id,
        };
        let plan = tx.revocation_plan(&scope).await?;
        keys.extend(plan.locks.keys().iter().cloned());
        rp_ids.extend(plan.rp_session_ids.iter().copied());
        revocations.push((scope, plan));
    }
    Ok((revocations, rp_ids.into_iter().collect()))
}

async fn require_enabled(
    tx: &mut dyn IdentityTransaction,
    user_id: i32,
) -> Result<(), IdentityError> {
    if tx
        .load_account(user_id)
        .await?
        .is_none_or(|account| !account.enabled)
    {
        Err(IdentityError::Forbidden)
    } else {
        Ok(())
    }
}

impl AccessBatchPlan {
    async fn recheck(&self, tx: &mut dyn IdentityTransaction) -> Result<(), IdentityError> {
        for group in &self.groups {
            if tx.group_workspace(group.group_id).await? != *group {
                return Err(IdentityError::Conflict);
            }
        }
        for app in &self.apps {
            let current = tx
                .application_workspace(app.workspace.application_id)
                .await?;
            if current.locks.keys() != app.workspace.locks.keys() {
                return Err(IdentityError::Conflict);
            }
            if let Some(expected) = app.expected {
                if current.revision != expected {
                    return Err(IdentityError::Conflict);
                }
            } else if current.revision != app.workspace.revision {
                return Err(IdentityError::Conflict);
            }
        }
        if let Some(group) = &self.group
            && tx.group_access_meta(group.group_id).await?
                != Some((group.expected_revision, group.app_ids.clone()))
        {
            return Err(IdentityError::Conflict);
        }
        for (scope, plan) in &self.revocations {
            let current = tx.revocation_plan(scope).await?;
            if current.locks.keys() != plan.locks.keys()
                || current.rp_session_ids != plan.rp_session_ids
            {
                return Err(IdentityError::Conflict);
            }
        }
        Ok(())
    }

    async fn apply(
        &self,
        tx: &mut dyn IdentityTransaction,
        mutation: &AccessBatchMutation,
        actor_id: i32,
        operation_id: Uuid,
    ) -> Result<(serde_json::Value, String, bool), IdentityError> {
        match mutation {
            AccessBatchMutation::SetAssignments { present, changes } => {
                let mut by_app: BTreeMap<i32, Vec<AssignmentTarget>> = BTreeMap::new();
                for change in changes {
                    by_app
                        .entry(change.application_id)
                        .or_default()
                        .push(change.target.clone());
                }
                let app_count = by_app.len();
                let single_app = (app_count == 1).then(|| {
                    *by_app
                        .keys()
                        .next()
                        .expect("validated non-empty assignment batch")
                });
                let expected = self
                    .apps
                    .iter()
                    .map(|app| {
                        (
                            app.workspace.application_id,
                            app.expected.unwrap_or(app.workspace.revision),
                        )
                    })
                    .collect::<BTreeMap<_, _>>();
                let mut total_changed = 0usize;
                let mut changed_fields = Vec::new();
                let mut single_revision = None;
                for (app_id, targets) in by_app {
                    let current = tx.assignment_targets(app_id).await?;
                    let requested = targets.len();
                    let mut changed = Vec::new();
                    for target in targets {
                        if current.contains(&target) != *present {
                            changed.push(target);
                        }
                    }
                    total_changed += changed.len();
                    let revision = expected
                        .get(&app_id)
                        .copied()
                        .ok_or(IdentityError::DependencyUnavailable)?;
                    if !changed.is_empty() {
                        tx.apply(IdentityWrite::SetAssignments {
                            application_id: app_id,
                            targets: changed.clone(),
                            present: *present,
                            expected_revision: revision,
                            actor_id,
                        })
                        .await?;
                    }
                    let next_revision = revision + u64::from(!changed.is_empty());
                    if app_count == 1 {
                        single_revision = Some(next_revision);
                    }
                    changed_fields.push(format!(
                        "app:{app_id}:changed={}:skipped={}:rev={next_revision}",
                        changed.len(),
                        requested - changed.len()
                    ));
                }
                let resource = single_app
                    .map(|id| id.to_string())
                    .unwrap_or_else(|| format!("access-batch:{operation_id}"));
                Ok((
                    json!({
                        "affected_count": total_changed,
                        "present": *present,
                        "application_id": single_app,
                        "revision": single_revision,
                        "changed_fields": changed_fields,
                    }),
                    resource,
                    total_changed > 0,
                ))
            }
            AccessBatchMutation::SetGroupMembers {
                group_id,
                present,
                user_ids,
                expected_revision,
            } => {
                let current = &self
                    .group
                    .as_ref()
                    .ok_or(IdentityError::DependencyUnavailable)?
                    .current_members;
                let changed = user_ids
                    .iter()
                    .copied()
                    .filter(|user_id| current.contains(user_id) != *present)
                    .collect::<Vec<_>>();
                if !changed.is_empty() {
                    tx.apply(IdentityWrite::SetGroupMembers {
                        group_id: *group_id,
                        user_ids: changed.clone(),
                        present: *present,
                        expected_revision: *expected_revision,
                        actor_id,
                    })
                    .await?;
                }
                Ok((
                    json!({
                        "affected_count": changed.len(),
                        "present": *present,
                        "group_id": group_id,
                        "revision": *expected_revision + u64::from(!changed.is_empty()),
                        "changed_fields": [format!(
                            "members:changed={}:skipped={}",
                            changed.len(),
                            user_ids.len() - changed.len()
                        )],
                    }),
                    group_id.to_string(),
                    !changed.is_empty(),
                ))
            }
            AccessBatchMutation::SetTestUsers {
                application_id,
                environment_id,
                present,
                user_ids,
                expected_revision,
            } => {
                let current = &self
                    .test_users
                    .as_ref()
                    .ok_or(IdentityError::DependencyUnavailable)?
                    .current_users;
                let changed = user_ids
                    .iter()
                    .copied()
                    .filter(|user_id| current.contains(user_id) != *present)
                    .collect::<Vec<_>>();
                if !changed.is_empty() {
                    tx.apply(IdentityWrite::SetTestUsers {
                        environment_id: *environment_id,
                        user_ids: changed.clone(),
                        present: *present,
                        expected_revision: *expected_revision,
                        actor_id,
                    })
                    .await?;
                }
                Ok((
                    json!({
                        "affected_count": changed.len(),
                        "present": *present,
                        "application_id": application_id,
                        "environment_id": environment_id,
                        "revision": *expected_revision + u64::from(!changed.is_empty()),
                        "changed_fields": [format!(
                            "test_users:changed={}:skipped={}",
                            changed.len(),
                            user_ids.len() - changed.len()
                        )],
                    }),
                    application_id.to_string(),
                    !changed.is_empty(),
                ))
            }
        }
    }
}

struct AccessBatchUnit<'a> {
    service: &'a AccessBatchService,
    evidence: &'a BrowserWriteEvidence,
    mutation: &'a AccessBatchMutation,
    key: &'a str,
    request_id: Uuid,
    hash: &'a str,
    operation_id: Uuid,
}

fn checked_receipt(
    receipt: SafeOperationReceipt,
    hash: &str,
) -> Result<SafeOperationReceipt, IdentityError> {
    if receipt.request_hash == hash {
        Ok(receipt)
    } else {
        Err(IdentityError::Conflict)
    }
}

fn object_kind(mutation: &AccessBatchMutation) -> &'static str {
    match mutation {
        AccessBatchMutation::SetAssignments { .. } => "access",
        AccessBatchMutation::SetGroupMembers { .. } => "group",
        AccessBatchMutation::SetTestUsers { .. } => "application",
    }
}

#[async_trait::async_trait]
impl IdentityUnitOfWork for AccessBatchUnit<'_> {
    type Output = SafeOperationReceipt;

    async fn apply(&self, tx: &mut dyn IdentityTransaction) -> Result<Self::Output, IdentityError> {
        let digest = self
            .evidence
            .current_center_digest
            .as_ref()
            .ok_or(IdentityError::Unauthenticated)?;
        let actor = read_current_actor(tx, digest, now(self.service.clock.as_ref())?).await?;
        tx.authorize_identity_operation(&actor, self.mutation.operation())
            .await?;
        if let Some(receipt) = tx
            .operation_receipt(actor.account().user_id, self.mutation.kind(), self.key)
            .await?
        {
            return checked_receipt(receipt, self.hash);
        }
        let plan = AccessBatchPlan::load(tx, self.mutation).await?;
        let actor =
            authenticate_current_actor(tx, digest, now(self.service.clock.as_ref())?, &plan.locks)
                .await?;
        tx.authorize_identity_operation(&actor, self.mutation.operation())
            .await?;
        if let Some(receipt) = tx
            .operation_receipt(actor.account().user_id, self.mutation.kind(), self.key)
            .await?
        {
            return checked_receipt(receipt, self.hash);
        }
        plan.recheck(tx).await?;
        let (mut summary, resource, changed) = plan
            .apply(
                tx,
                self.mutation,
                actor.account().user_id,
                self.operation_id,
            )
            .await?;
        let revoked = if changed {
            for (environment_id, user_id) in &plan.pairs {
                tx.apply(IdentityWrite::RecomputeGeneration {
                    environment_id: *environment_id,
                    user_id: *user_id,
                })
                .await?;
            }
            let remaining = tx.live_rp_ids(&plan.rp_ids).await?;
            plan.rp_ids
                .iter()
                .copied()
                .filter(|id| !remaining.contains(id))
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        if !revoked.is_empty()
            && let Some(fields) = summary
                .get_mut("changed_fields")
                .and_then(serde_json::Value::as_array_mut)
        {
            fields.push(json!(format!("sessions_revoked={}", revoked.len())));
        }
        tx.apply(IdentityWrite::SaveOperation(OperationReceiptWrite {
            id: self.operation_id,
            actor_id: actor.account().user_id,
            operation_kind: self.mutation.kind(),
            idempotency_key: self.key.into(),
            request_hash: self.hash.into(),
            resource_id: resource.clone(),
            summary: summary.clone(),
        }))
        .await?;
        let event_id = Uuid::new_v4();
        tx.append_audit(&AuditEvent {
            id: event_id,
            request_id: self.request_id,
            actor_id: Some(actor.account().user_id),
            action: self.mutation.kind(),
            object_kind: object_kind(self.mutation),
            object_id: resource,
            result: AuditResult::Success,
            reason: None,
            change_summary: summary,
            operation_id: Some(self.operation_id),
            commit_marker: Some(event_id),
        })
        .await?;
        if !revoked.is_empty() {
            tx.enqueue_logout(&LogoutEvent {
                audit_event_id: event_id,
                rp_session_ids: revoked,
            })
            .await?;
        }
        for app in &plan.apps {
            tx.associate_audit_application(event_id, app.workspace.application_id, None)
                .await?;
        }
        checked_receipt(
            tx.operation_receipt(actor.account().user_id, self.mutation.kind(), self.key)
                .await?
                .ok_or(IdentityError::DependencyUnavailable)?,
            self.hash,
        )
    }
}
