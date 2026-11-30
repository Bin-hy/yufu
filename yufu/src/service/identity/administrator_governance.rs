use super::{
    AccountService,
    actions::{audit, current_digest},
    authenticate_current_actor, read_current_actor,
};
use crate::domain::identity::{
    account::{EnterpriseAdministratorPage, SecretDigest, VerifiedActor, validate_account_change},
    error::IdentityError,
    operation::IdentityOperation,
};
use crate::service::identity::{
    browser::BrowserWriteEvidence,
    repository::*,
    search, sso,
    transaction::{IdentityUnitOfWork, execute_identity},
};
use crate::service::security::repository::now;
use auth::security::budget::SecurityBudget;
use uuid::Uuid;

#[derive(serde::Serialize)]
pub struct AdministratorChangeResult {
    pub user_id: i32,
    pub administrator: bool,
    pub super_administrator: bool,
    pub revision: u64,
    pub changed: bool,
}

impl AccountService {
    pub async fn list_administrators(
        &self,
        secret: &str,
        after: i32,
        limit: u32,
        search: Option<String>,
        budget: &SecurityBudget,
    ) -> Result<EnterpriseAdministratorPage, IdentityError> {
        if after < 0 || !(1..=50).contains(&limit) {
            return Err(IdentityError::InvalidInput);
        }
        let search = search::normalize_query(search.as_deref())?;
        sso::validate_opaque(secret)?;
        let mut transaction = self.repository.begin(budget).await?;
        let result = async {
            let actor = read_current_actor(
                transaction.as_mut(),
                &SecretDigest::of(secret),
                now(self.clock.as_ref())?,
            )
            .await?;
            if !actor.account().super_administrator {
                return Err(IdentityError::Forbidden);
            }
            transaction
                .authorize_identity_operation(&actor, IdentityOperation::AdministratorRead)
                .await?;
            let limit = limit as usize;
            let mut rows = transaction
                .enterprise_administrators(after, limit as u32 + 1, search.as_deref())
                .await?;
            let has_more = rows.len() > limit;
            rows.truncate(limit);
            let next = has_more
                .then(|| rows.last().map(|row| row.user_id))
                .flatten();
            Ok(EnterpriseAdministratorPage { items: rows, next })
        }
        .await;
        transaction.rollback().await?;
        result
    }

    pub async fn set_administrator(
        &self,
        evidence: &BrowserWriteEvidence,
        user_id: i32,
        present: bool,
        expected_revision: u64,
        request_id: Uuid,
        budget: &SecurityBudget,
    ) -> Result<AdministratorChangeResult, IdentityError> {
        if user_id <= 0 || expected_revision == u64::MAX {
            return Err(IdentityError::InvalidInput);
        }
        execute_identity(
            self.repository.as_ref(),
            budget,
            &AdministratorMutation {
                service: self,
                evidence,
                user_id,
                present,
                expected_revision,
                request_id,
            },
        )
        .await
    }
}

struct AdministratorMutation<'a> {
    service: &'a AccountService,
    evidence: &'a BrowserWriteEvidence,
    user_id: i32,
    present: bool,
    expected_revision: u64,
    request_id: Uuid,
}

#[async_trait::async_trait]
impl IdentityUnitOfWork for AdministratorMutation<'_> {
    type Output = AdministratorChangeResult;

    async fn apply(
        &self,
        transaction: &mut dyn IdentityTransaction,
    ) -> Result<Self::Output, IdentityError> {
        let digest = current_digest(self.evidence)?;
        let root = transaction
            .load_browser_session(digest)
            .await?
            .ok_or(IdentityError::Unauthenticated)?;
        let account = transaction
            .load_account(root.user_id)
            .await?
            .ok_or(IdentityError::Unauthenticated)?;
        root.validate(&account, now(self.service.clock.as_ref())?)?;
        let preflight = VerifiedActor::verified(account, root.principal.issuer(), root.id)?;
        if !preflight.account().super_administrator {
            return Err(IdentityError::Forbidden);
        }
        transaction
            .authorize_identity_operation(&preflight, IdentityOperation::AdministratorChange)
            .await?;

        let initial = transaction.account_governance(self.user_id).await?;
        let keys = initial.locks.keys().to_vec();
        let actor = authenticate_current_actor(
            transaction,
            digest,
            now(self.service.clock.as_ref())?,
            &IdentityLockScope::new(keys)?,
        )
        .await?;
        if !actor.account().super_administrator {
            return Err(IdentityError::Forbidden);
        }
        transaction
            .authorize_identity_operation(&actor, IdentityOperation::AdministratorChange)
            .await?;

        let current = transaction.account_governance(self.user_id).await?;
        if current.revision != self.expected_revision
            || current.locks.keys() != initial.locks.keys()
        {
            return Err(IdentityError::Conflict);
        }

        if current.account.super_administrator {
            if self.present {
                return Ok(change_result(&current, false));
            }
            return Err(IdentityError::Forbidden);
        }
        if self.present {
            if !current.account.enabled {
                return Err(IdentityError::InvalidInput);
            }
            if current.account.administrator {
                return Ok(change_result(&current, false));
            }
        } else if !current.account.administrator {
            return Ok(change_result(&current, false));
        }

        let mut proposed = current.account.clone();
        proposed.administrator = self.present;
        validate_account_change(
            &current.account,
            &proposed,
            current.enabled_administrator_ids.len(),
            &current.active_owned_modes,
        )?;

        let IdentityWriteResult::Account(updated) = transaction
            .apply(IdentityWrite::SetEnterpriseAdministrator {
                user_id: self.user_id,
                present: self.present,
                expected_revision: self.expected_revision,
                actor_id: actor.account().user_id,
            })
            .await?
        else {
            return Err(IdentityError::DependencyUnavailable);
        };
        let remaining = transaction.account_governance(self.user_id).await?;
        audit(
            transaction,
            Some(actor.account().user_id),
            self.request_id,
            "account.administrator.change",
            "account",
            self.user_id.to_string(),
            serde_json::json!({
                "user_id": self.user_id,
                "present": self.present,
                "revision": remaining.revision,
            }),
        )
        .await?;
        Ok(AdministratorChangeResult {
            user_id: self.user_id,
            administrator: updated.administrator,
            super_administrator: updated.super_administrator,
            revision: remaining.revision,
            changed: true,
        })
    }
}

fn change_result(
    governance: &crate::service::identity::repository::AccountGovernanceSnapshot,
    changed: bool,
) -> AdministratorChangeResult {
    AdministratorChangeResult {
        user_id: governance.account.user_id,
        administrator: governance.account.administrator,
        super_administrator: governance.account.super_administrator,
        revision: governance.revision,
        changed,
    }
}
