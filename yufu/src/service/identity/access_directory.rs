use super::{
    account::read_current_actor, application::finish_read, repository::*, search::normalize_query,
};
use crate::{
    domain::identity::{
        access_directory::*, account::SecretDigest, error::IdentityError,
        operation::IdentityOperation,
    },
    service::security::repository::now,
};
use auth::security::budget::{Clock, SecurityBudget};
use std::sync::Arc;
use uuid::Uuid;

pub struct AccessDirectoryService {
    repository: Arc<dyn IdentityRepository>,
    clock: Arc<dyn Clock>,
}

impl AccessDirectoryService {
    pub fn new(repository: Arc<dyn IdentityRepository>, clock: Arc<dyn Clock>) -> Self {
        Self { repository, clock }
    }

    fn limit(limit: u32) -> Result<(), IdentityError> {
        if (1..=50).contains(&limit) {
            Ok(())
        } else {
            Err(IdentityError::InvalidInput)
        }
    }

    fn after(after: i32) -> Result<(), IdentityError> {
        if after < 0 {
            Err(IdentityError::InvalidInput)
        } else {
            Ok(())
        }
    }

    async fn read<T>(
        &self,
        secret: &str,
        operation: IdentityOperation,
        query: AccessQuery,
        budget: &SecurityBudget,
        select: fn(AccessResult) -> Option<T>,
    ) -> Result<T, IdentityError> {
        super::sso::validate_opaque(secret)?;
        let mut tx = self.repository.begin(budget).await?;
        let result = async {
            let actor = read_current_actor(
                tx.as_mut(),
                &SecretDigest::of(secret),
                now(self.clock.as_ref())?,
            )
            .await?;
            tx.authorize_identity_operation(&actor, operation).await?;
            let value = tx.access_read(query).await?;
            select(value).ok_or(IdentityError::DependencyUnavailable)
        }
        .await;
        finish_read(tx, result, budget).await
    }

    pub async fn apps(
        &self,
        secret: &str,
        after: i32,
        limit: u32,
        search: Option<&str>,
        budget: &SecurityBudget,
    ) -> Result<AccessPage<AccessAppSummary, i32>, IdentityError> {
        Self::limit(limit)?;
        Self::after(after)?;
        let search = normalize_query(search)?;
        self.read(
            secret,
            IdentityOperation::ApplicationRead,
            AccessQuery::Apps {
                after,
                limit,
                search,
            },
            budget,
            |result| match result {
                AccessResult::Apps(page) => Some(page),
                _ => None,
            },
        )
        .await
    }

    pub async fn app(
        &self,
        secret: &str,
        application_id: i32,
        budget: &SecurityBudget,
    ) -> Result<AccessAppDetail, IdentityError> {
        if application_id <= 0 {
            return Err(IdentityError::InvalidInput);
        }
        self.read(
            secret,
            IdentityOperation::ApplicationRead,
            AccessQuery::AppDetail { application_id },
            budget,
            |result| match result {
                AccessResult::AppDetail(detail) => Some(detail),
                _ => None,
            },
        )
        .await
    }

    pub async fn app_members(
        &self,
        secret: &str,
        application_id: i32,
        after: i32,
        limit: u32,
        search: Option<&str>,
        budget: &SecurityBudget,
    ) -> Result<AccessPage<EffectiveMember, i32>, IdentityError> {
        if application_id <= 0 {
            return Err(IdentityError::InvalidInput);
        }
        Self::limit(limit)?;
        Self::after(after)?;
        let search = normalize_query(search)?;
        self.read(
            secret,
            IdentityOperation::ApplicationRead,
            AccessQuery::AppMembers {
                application_id,
                after,
                limit,
                search,
            },
            budget,
            |result| match result {
                AccessResult::AppMembers(page) => Some(page),
                _ => None,
            },
        )
        .await
    }

    pub async fn groups(
        &self,
        secret: &str,
        after: Option<Uuid>,
        limit: u32,
        search: Option<&str>,
        budget: &SecurityBudget,
    ) -> Result<AccessPage<AccessGroupSummary, Uuid>, IdentityError> {
        Self::limit(limit)?;
        let search = normalize_query(search)?;
        self.read(
            secret,
            IdentityOperation::GroupRead,
            AccessQuery::Groups {
                after,
                limit,
                search,
            },
            budget,
            |result| match result {
                AccessResult::Groups(page) => Some(page),
                _ => None,
            },
        )
        .await
    }

    pub async fn group(
        &self,
        secret: &str,
        group_id: Uuid,
        budget: &SecurityBudget,
    ) -> Result<AccessGroupDetail, IdentityError> {
        if group_id.is_nil() {
            return Err(IdentityError::InvalidInput);
        }
        self.read(
            secret,
            IdentityOperation::GroupRead,
            AccessQuery::GroupDetail { group_id },
            budget,
            |result| match result {
                AccessResult::GroupDetail(detail) => Some(detail),
                _ => None,
            },
        )
        .await
    }

    pub async fn group_members(
        &self,
        secret: &str,
        group_id: Uuid,
        after: i32,
        limit: u32,
        search: Option<&str>,
        budget: &SecurityBudget,
    ) -> Result<AccessPage<AccessGroupMember, i32>, IdentityError> {
        if group_id.is_nil() {
            return Err(IdentityError::InvalidInput);
        }
        Self::limit(limit)?;
        Self::after(after)?;
        let search = normalize_query(search)?;
        self.read(
            secret,
            IdentityOperation::GroupRead,
            AccessQuery::GroupMembers {
                group_id,
                after,
                limit,
                search,
            },
            budget,
            |result| match result {
                AccessResult::GroupMembers(page) => Some(page),
                _ => None,
            },
        )
        .await
    }

    pub async fn group_apps(
        &self,
        secret: &str,
        group_id: Uuid,
        after: i32,
        limit: u32,
        search: Option<&str>,
        budget: &SecurityBudget,
    ) -> Result<AccessPage<AccessGroupApp, i32>, IdentityError> {
        if group_id.is_nil() {
            return Err(IdentityError::InvalidInput);
        }
        Self::limit(limit)?;
        Self::after(after)?;
        let search = normalize_query(search)?;
        self.read(
            secret,
            IdentityOperation::GroupRead,
            AccessQuery::GroupApps {
                group_id,
                after,
                limit,
                search,
            },
            budget,
            |result| match result {
                AccessResult::GroupApps(page) => Some(page),
                _ => None,
            },
        )
        .await
    }

    pub async fn accounts(
        &self,
        secret: &str,
        after: i32,
        limit: u32,
        search: Option<&str>,
        enabled: Option<bool>,
        budget: &SecurityBudget,
    ) -> Result<AccessPage<AccessAccountSummary, i32>, IdentityError> {
        Self::limit(limit)?;
        Self::after(after)?;
        let search = normalize_query(search)?;
        self.read(
            secret,
            IdentityOperation::AccountRead,
            AccessQuery::Accounts {
                after,
                limit,
                search,
                enabled,
            },
            budget,
            |result| match result {
                AccessResult::Accounts(page) => Some(page),
                _ => None,
            },
        )
        .await
    }

    pub async fn account(
        &self,
        secret: &str,
        user_id: i32,
        budget: &SecurityBudget,
    ) -> Result<AccessAccountDetail, IdentityError> {
        if user_id <= 0 {
            return Err(IdentityError::InvalidInput);
        }
        self.read(
            secret,
            IdentityOperation::AccountRead,
            AccessQuery::AccountDetail { user_id },
            budget,
            |result| match result {
                AccessResult::AccountDetail(detail) => Some(detail),
                _ => None,
            },
        )
        .await
    }

    pub async fn account_apps(
        &self,
        secret: &str,
        user_id: i32,
        after: i32,
        limit: u32,
        search: Option<&str>,
        budget: &SecurityBudget,
    ) -> Result<AccessPage<EffectiveApp, i32>, IdentityError> {
        if user_id <= 0 {
            return Err(IdentityError::InvalidInput);
        }
        Self::limit(limit)?;
        Self::after(after)?;
        let search = normalize_query(search)?;
        self.read(
            secret,
            IdentityOperation::AccountRead,
            AccessQuery::AccountApps {
                user_id,
                after,
                limit,
                search,
            },
            budget,
            |result| match result {
                AccessResult::AccountApps(page) => Some(page),
                _ => None,
            },
        )
        .await
    }
}
