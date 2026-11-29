use super::{account::read_current_actor, application::finish_read, repository::*};
use crate::{
    domain::identity::{
        account::SecretDigest,
        account_overview::{AccountOverview, DeveloperOverview},
        error::IdentityError,
    },
    service::security::repository::now,
};
use auth::security::budget::{Clock, SecurityBudget};
use std::sync::Arc;

pub struct AccountOverviewService {
    repository: Arc<dyn IdentityRepository>,
    clock: Arc<dyn Clock>,
}

impl AccountOverviewService {
    pub fn new(repository: Arc<dyn IdentityRepository>, clock: Arc<dyn Clock>) -> Self {
        Self { repository, clock }
    }

    pub async fn overview(
        &self,
        secret: &str,
        budget: &SecurityBudget,
    ) -> Result<AccountOverview, IdentityError> {
        super::sso::validate_opaque(secret)?;
        let mut tx = self.repository.begin(budget).await?;
        let result = async {
            let actor = read_current_actor(
                tx.as_mut(),
                &SecretDigest::of(secret),
                now(self.clock.as_ref())?,
            )
            .await?;
            tx.account_overview(actor.account().user_id, now(self.clock.as_ref())?, 8)
                .await
        }
        .await;
        finish_read(tx, result, budget).await
    }

    pub async fn developer_overview(
        &self,
        secret: &str,
        budget: &SecurityBudget,
    ) -> Result<DeveloperOverview, IdentityError> {
        super::sso::validate_opaque(secret)?;
        let mut tx = self.repository.begin(budget).await?;
        let result = async {
            let actor = read_current_actor(
                tx.as_mut(),
                &SecretDigest::of(secret),
                now(self.clock.as_ref())?,
            )
            .await?;
            if !actor.account().developer_enabled && !actor.account().administrator {
                return Err(IdentityError::Forbidden);
            }
            tx.developer_overview(actor.account().user_id).await
        }
        .await;
        finish_read(tx, result, budget).await
    }
}
