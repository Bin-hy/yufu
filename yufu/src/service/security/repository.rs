//! Primary-only, deadline-bounded security transactions. No replica or cache fallback.
#[path = "repository_bounds.rs"]
mod bounds;
#[path = "repository_identity.rs"]
mod identity;
#[path = "repository_mcp.rs"]
mod mcp;
#[path = "repository_revocation.rs"]
mod revocation;
use std::{future::Future, sync::Arc};

use auth::security::{
    budget::{Clock, SecurityBudget},
    credential::{CredentialRef, SecurityAccessClaims},
    error::SecurityError,
    identity::{IdentityBinding, PrincipalKind, PrincipalRef, SecretToken, TokenUse},
    policy::{
        CredentialBounds, OperationContext, OperationId, PolicyRule, PolicySnapshot, PolicySubject,
        ResourceConstraint, ResourceFacts, ResourceRef, ResourceScope, ResourceSelector,
        ResourceTarget, RuleEffect, ScopedOperation,
    },
};
use sea_orm::{
    AccessMode, ActiveModelTrait, ColumnTrait, ConnectionTrait, DatabaseConnection,
    DatabaseTransaction, DbBackend, DbErr, EntityTrait, IsolationLevel, QueryFilter, Set,
    Statement, TransactionTrait,
};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::entity::{
    application, authority, authority_role, oauth_authorization_code, oauth_client, permission,
    role, role_permission, security_binding, security_credential as credential,
    security_grant as grant, security_refresh_family as family, security_session as session, user,
    user_authority, user_permission,
};

pub fn refresh_digest(secret: &SecretToken) -> [u8; 32] {
    Sha256::digest(secret.expose_secret().as_bytes()).into()
}
pub(crate) fn unavailable(error: DbErr) -> SecurityError {
    if let DbErr::Exec(sea_orm::RuntimeErr::SqlxError(e))
    | DbErr::Query(sea_orm::RuntimeErr::SqlxError(e)) = &error
        && e.as_database_error()
            .and_then(|e| e.code())
            .is_some_and(|code| code == "40001" || code == "40P01")
    {
        return SecurityError::Conflict;
    }
    SecurityError::DependencyUnavailable
}
pub(super) fn decode<T: serde::de::DeserializeOwned>(
    value: serde_json::Value,
) -> Result<T, SecurityError> {
    serde_json::from_value(value).map_err(|_| SecurityError::DependencyUnavailable)
}
pub(crate) fn now(clock: &dyn Clock) -> Result<u64, SecurityError> {
    let reading = clock.now()?;
    if !reading.synchronized {
        return Err(SecurityError::DependencyUnavailable);
    }
    Ok(reading.unix_millis)
}
fn validate_application(application: &str) -> Result<(), SecurityError> {
    ResourceRef::new(application, ResourceTarget::Application).map(|_| ())
}
fn validate_binding(binding: &IdentityBinding, application: &str) -> Result<(), SecurityError> {
    let target = match binding {
        IdentityBinding::None => ResourceTarget::Application,
        IdentityBinding::Gateway { gateway_id } => ResourceTarget::Gateway {
            gateway_id: gateway_id.clone(),
        },
        IdentityBinding::Device {
            gateway_id,
            device_id,
        } => ResourceTarget::Device {
            gateway_id: gateway_id.clone(),
            device_id: device_id.clone(),
        },
    };
    ResourceRef::new(application, target)
        .map(|_| ())
        .map_err(|_| SecurityError::DependencyUnavailable)
}

#[derive(Clone)]
pub struct ServiceBindingKey {
    pub principal: PrincipalRef,
    pub token_use: TokenUse,
    pub application: String,
    pub audience: String,
}
#[derive(Debug, Clone)]
pub struct ServiceBinding {
    pub(super) identity: IdentityBinding,
    bounds: CredentialBounds,
}
impl ServiceBinding {
    pub fn bounds(&self) -> &CredentialBounds {
        &self.bounds
    }
    pub fn identity(&self) -> &IdentityBinding {
        &self.identity
    }
}

#[derive(Clone)]
pub(super) struct RegisteredState {
    pub credential: credential::Model,
    pub grant: grant::Model,
    pub session: Option<session::Model>,
    pub family: Option<family::Model>,
    pub service_binding: Option<ServiceBinding>,
    pub identity: Option<IdentitySessionState>,
}
#[derive(Clone)]
pub(super) struct IdentitySessionState {
    pub token_expires_at: u64,
    pub managed: Option<crate::domain::identity::session::IdentityTokenContext>,
}
/// Trusted storage facts only, not an authentication or policy decision.
pub struct CredentialSnapshot {
    reference: CredentialRef,
    pub(super) checked_at: u64,
    pub(super) current: RegisteredState,
    pub(super) parent: Option<RegisteredState>,
}
impl CredentialSnapshot {
    pub fn reference(&self) -> &CredentialRef {
        &self.reference
    }
    pub fn checked_at(&self) -> u64 {
        self.checked_at
    }
}
impl std::fmt::Debug for CredentialSnapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CredentialSnapshot")
            .field("reference", &self.reference)
            .field("checked_at", &self.checked_at)
            .finish_non_exhaustive()
    }
}

#[async_trait::async_trait]
// async_trait emits redundant must_use attributes on boxed Futures on Rust 1.99.
#[allow(clippy::double_must_use)]
pub trait SecurityRepository: Send + Sync {
    async fn begin(
        &self,
        budget: &SecurityBudget,
    ) -> Result<Box<dyn SecurityTransaction>, SecurityError>;
}
/// A single consistent primary snapshot shared by lifecycle and permission reads.
/// Writes/conditional consumption are added by their lifecycle tasks, using the
/// same transaction boundary. Queries retain consumed refresh rows for replay detection.
#[async_trait::async_trait]
#[allow(clippy::double_must_use)]
pub trait SecurityTransaction: Send {
    fn checked_at(&self) -> u64;
    /// Restart the request-local deadline after a separately bounded CPU step
    /// (bcrypt). The snapshot, locks and per-statement timeout stay unchanged;
    /// only the Rust-side deadline for the remaining database work is renewed.
    fn renew_budget(&mut self) -> Result<(), SecurityError>;
    /// A renewed budget for work that runs outside this transaction, such as
    /// session signing after password verification.
    fn renewed_budget(&self) -> Result<SecurityBudget, SecurityError>;
    /// Plan acting and target account resources before any management lock.
    /// This does not widen the eventual mutation or replace authorization.
    async fn prepare_management_mutation(
        &mut self,
        principal: &PrincipalRef,
        target: Option<&PrincipalRef>,
    ) -> Result<(), SecurityError>;
    async fn lock_credential(
        &mut self,
        reference: &CredentialRef,
    ) -> Result<Option<CredentialSnapshot>, SecurityError>;
    async fn revoke_scope(
        &mut self,
        principal: &PrincipalRef,
        scope: &super::revocation::StoredRevocationScope,
        at: u64,
    ) -> Result<(), SecurityError>;
    async fn consent_application(
        &mut self,
        principal: &PrincipalRef,
        consent_id: i32,
    ) -> Result<String, SecurityError>;
    async fn local_user(&mut self, username: &str) -> Result<Option<user::Model>, SecurityError>;
    async fn register_local_user(
        &mut self,
        username: &str,
        password_hash: &SecretToken,
        nickname: &str,
    ) -> Result<user::Model, SecurityError>;
    async fn oidc_client(
        &mut self,
        client_id: &str,
    ) -> Result<Option<oauth_client::Model>, SecurityError>;
    /// Compatibility issuance must serialize with explicit client adoption.
    async fn legacy_oidc_client(
        &mut self,
        client_id: &str,
    ) -> Result<Option<oauth_client::Model>, SecurityError> {
        self.oidc_client(client_id).await
    }
    async fn authorization_code(
        &mut self,
        secret: &SecretToken,
    ) -> Result<Option<oauth_authorization_code::Model>, SecurityError>;
    async fn session_client(
        &mut self,
        issuer: &str,
        client_id: &str,
    ) -> Result<Option<security_binding::session_client::Model>, SecurityError>;
    async fn consume_code(&mut self, id: i32, at: u64) -> Result<(), SecurityError>;
    async fn session_bounds(
        &mut self,
        claims: &SecurityAccessClaims,
    ) -> Result<CredentialBounds, SecurityError>;
    async fn register_session_pair(
        &mut self,
        registration: SessionRegistration,
    ) -> Result<(), SecurityError>;
    async fn application_bounds(
        &mut self,
        claims: &SecurityAccessClaims,
        application: &str,
    ) -> Result<CredentialBounds, SecurityError>;
    async fn prepare_mcp_creation(&mut self, principal: &PrincipalRef)
    -> Result<(), SecurityError>;
    async fn register_mcp(
        &mut self,
        registration: McpRegistration,
    ) -> Result<crate::entity::mcp_token::Model, SecurityError>;
    async fn mcp_metadata(
        &mut self,
        principal: &PrincipalRef,
        id: crate::IdType,
    ) -> Result<Option<crate::entity::mcp_token::Model>, SecurityError>;
    async fn consume_mcp(&mut self, old: &CredentialRef, at: u64) -> Result<(), SecurityError>;
    async fn list_mcp(
        &mut self,
        principal: &PrincipalRef,
    ) -> Result<Vec<crate::entity::mcp_token::Model>, SecurityError>;
    async fn rename_mcp(
        &mut self,
        principal: &PrincipalRef,
        id: crate::IdType,
        name: &str,
    ) -> Result<(), SecurityError>;
    async fn lock_refresh(
        &mut self,
        issuer: &str,
        secret: &SecretToken,
    ) -> Result<Option<CredentialSnapshot>, SecurityError>;
    async fn consume_refresh_pair(
        &mut self,
        old: &CredentialRef,
        paired_access: &CredentialRef,
        at: u64,
    ) -> Result<(), SecurityError>;
    async fn link_refresh_replacement(
        &mut self,
        old: &CredentialRef,
        replacement: &str,
    ) -> Result<(), SecurityError>;
    async fn revoke_refresh_family(
        &mut self,
        consumed: &CredentialRef,
        at: u64,
    ) -> Result<(), SecurityError>;
    async fn revoke_session_pair(
        &mut self,
        refresh: &CredentialRef,
        at: u64,
    ) -> Result<(), SecurityError>;
    async fn application_policy(
        &mut self,
        claims: &SecurityAccessClaims,
        operation: &OperationContext,
    ) -> Result<PolicySnapshot, SecurityError>;
    async fn uri_policy(
        &mut self,
        claims: &SecurityAccessClaims,
        method: &str,
        route: &str,
    ) -> Result<(PolicySnapshot, OperationContext), SecurityError>;
    async fn credential(
        &mut self,
        reference: &CredentialRef,
    ) -> Result<Option<CredentialSnapshot>, SecurityError>;
    async fn refresh(
        &mut self,
        issuer: &str,
        secret: &SecretToken,
    ) -> Result<Option<CredentialSnapshot>, SecurityError>;
    async fn service_binding(
        &mut self,
        key: &ServiceBindingKey,
    ) -> Result<Option<ServiceBinding>, SecurityError>;
    async fn commit(self: Box<Self>) -> Result<(), SecurityError>;
    async fn rollback(self: Box<Self>) -> Result<(), SecurityError>;
}

/// Trusted lifecycle output. No access JWT or refresh plaintext is persisted.
pub struct SessionRegistration {
    pub(super) client_id: Option<String>,
    pub(super) claims: SecurityAccessClaims,
    pub(super) key_id: String,
    pub(super) refresh_jti: String,
    pub(super) refresh_digest: [u8; 32],
    pub(super) refresh_expires_at: u64,
    pub(super) token_expires_at: Option<u64>,
    pub(super) minted_by: Option<CredentialRef>,
    pub(super) new_roots: bool,
}

pub struct PgSecurityRepository {
    primary: DatabaseConnection,
    clock: Arc<dyn Clock>,
}

pub struct McpRegistration {
    pub(super) claims: SecurityAccessClaims,
    pub(super) key_id: String,
    pub(super) name: String,
    pub(super) minted_by: CredentialRef,
    pub(super) new_root: bool,
}
impl PgSecurityRepository {
    pub fn new(primary: DatabaseConnection, clock: Arc<dyn Clock>) -> Self {
        Self { primary, clock }
    }
}
pub(crate) struct PgSecurityTransaction {
    pub(crate) transaction: DatabaseTransaction,
    pub(crate) budget: SecurityBudget,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) checked_at: u64,
    pub(crate) identity_locks: std::sync::Mutex<
        std::collections::BTreeSet<crate::service::identity::repository::IdentityLockKey>,
    >,
    /// Account rows held with `FOR SHARE` while minting new roots. Mints are
    /// compatible with each other and still conflict with the exclusive write
    /// barrier that revocations take.
    pub(crate) identity_shared_locks: std::sync::Mutex<
        std::collections::BTreeSet<crate::service::identity::repository::IdentityLockKey>,
    >,
}
#[async_trait::async_trait]
impl SecurityRepository for PgSecurityRepository {
    async fn begin(
        &self,
        budget: &SecurityBudget,
    ) -> Result<Box<dyn SecurityTransaction>, SecurityError> {
        Ok(Box::new(self.begin_shared(budget).await?))
    }
}
impl PgSecurityRepository {
    /// The identity adapter extends this concrete transaction. There is one
    /// primary snapshot, one inherited deadline and one commit for both domains.
    pub(crate) async fn begin_shared(
        &self,
        budget: &SecurityBudget,
    ) -> Result<PgSecurityTransaction, SecurityError> {
        let checked_at = now(self.clock.as_ref())?;
        if self.primary.get_database_backend() != DbBackend::Postgres {
            return Err(SecurityError::DependencyUnavailable);
        }
        let txn = budget
            .run(self.primary.begin_with_config(
                Some(IsolationLevel::RepeatableRead),
                Some(AccessMode::ReadWrite),
            ))
            .await?
            .map_err(unavailable)?;
        let row=budget.run(txn.query_one_raw(Statement::from_string(DbBackend::Postgres,
            "SELECT pg_is_in_recovery() AS standby, current_setting('transaction_read_only')::boolean AS readonly".to_owned())))
            .await?.map_err(unavailable)?.ok_or(SecurityError::DependencyUnavailable)?;
        if row.try_get::<bool>("", "standby").map_err(unavailable)?
            || row.try_get::<bool>("", "readonly").map_err(unavailable)?
        {
            return Err(SecurityError::DependencyUnavailable);
        }
        let timeout = budget.remaining()?.as_millis().max(1).to_string();
        budget
            .run(txn.execute_raw(Statement::from_sql_and_values(
                DbBackend::Postgres,
                "SELECT set_config('statement_timeout', $1, true)",
                [timeout.into()],
            )))
            .await?
            .map_err(unavailable)?;
        Ok(PgSecurityTransaction {
            transaction: txn,
            budget: budget.clone(),
            clock: self.clock.clone(),
            checked_at,
            identity_locks: Default::default(),
            identity_shared_locks: Default::default(),
        })
    }
}
impl PgSecurityTransaction {
    async fn policy_user(
        &self,
        claims: &SecurityAccessClaims,
    ) -> Result<Option<(user::Model, Option<role::Model>)>, SecurityError> {
        if claims.principal_kind != PrincipalKind::User {
            return Ok(None);
        }
        let id = claims
            .sub
            .parse::<crate::IdType>()
            .map_err(|_| SecurityError::InvalidCredential)?;
        if id <= 0 || id.to_string() != claims.sub {
            return Err(SecurityError::InvalidCredential);
        }
        self.run(
            user::Entity::find_by_id(id)
                .filter(user::Column::Enabled.eq(true))
                .find_also_related(role::Entity)
                .one(&self.transaction),
        )
        .await
    }
    pub(crate) async fn run<T>(
        &self,
        future: impl Future<Output = Result<T, DbErr>>,
    ) -> Result<T, SecurityError> {
        self.budget.run(future).await?.map_err(unavailable)
    }
    async fn registered(
        &mut self,
        row: credential::Model,
    ) -> Result<RegisteredState, SecurityError> {
        let grant = self
            .run(grant::Entity::find_by_id(row.grant_id).one(&self.transaction))
            .await?
            .ok_or(SecurityError::DependencyUnavailable)?;
        let session = match row.session_id {
            Some(id) => {
                self.run(session::Entity::find_by_id(id).one(&self.transaction))
                    .await?
            }
            None => None,
        };
        let family = match row.family_id {
            Some(id) => {
                self.run(family::Entity::find_by_id(id).one(&self.transaction))
                    .await?
            }
            None => None,
        };
        let kind: PrincipalKind = decode(row.principal_kind.clone().into())?;
        let token_use: TokenUse = decode(row.token_use.clone().into())?;
        let principal = PrincipalRef::new(&row.issuer, kind, &row.subject)?;
        let service_binding =
            if kind == PrincipalKind::Machine && token_use != TokenUse::GatewayOperation {
                self.service_binding(&ServiceBindingKey {
                    principal: principal.clone(),
                    token_use,
                    application: row.application.clone(),
                    audience: row.audience.clone(),
                })
                .await?
            } else {
                None
            };
        let identity = if let Some(session) = &session {
            self.identity_session_state(session, &row).await?
        } else {
            None
        };
        Ok(RegisteredState {
            credential: row,
            grant,
            session,
            family,
            service_binding,
            identity,
        })
    }
    async fn snapshot(
        &mut self,
        row: credential::Model,
    ) -> Result<CredentialSnapshot, SecurityError> {
        let reference = CredentialRef::new(&row.issuer, &row.jti)?;
        let parent = match &row.revocation_parent_jti {
            Some(jti) => match self
                .run(
                    credential::Entity::find_by_id((row.issuer.clone(), jti.clone()))
                        .one(&self.transaction),
                )
                .await?
            {
                Some(parent) => Some(self.registered(parent).await?),
                None => None,
            },
            None => None,
        };
        let current = self.registered(row).await?;
        Ok(CredentialSnapshot {
            reference,
            checked_at: self.checked_at,
            current,
            parent,
        })
    }
}
#[async_trait::async_trait]
impl SecurityTransaction for PgSecurityTransaction {
    async fn prepare_management_mutation(
        &mut self,
        principal: &PrincipalRef,
        target: Option<&PrincipalRef>,
    ) -> Result<(), SecurityError> {
        if self
            .run(crate::entity::identity_provider::Entity::find().one(&self.transaction))
            .await?
            .is_none()
        {
            return Ok(());
        }
        let mut keys = Vec::new();
        for account in std::iter::once(principal).chain(target) {
            if account.kind() != PrincipalKind::User || account.issuer() != principal.issuer() {
                return Err(SecurityError::Forbidden);
            }
            let user_id = account
                .subject()
                .parse::<i32>()
                .map_err(|_| SecurityError::InvalidCredential)?;
            if user_id <= 0 || user_id.to_string() != account.subject() {
                return Err(SecurityError::InvalidCredential);
            }
            keys.extend(
                self.plan_identity_revocation(
                    &crate::domain::identity::session::IdentityRevocationScope::UserAll { user_id },
                )
                .await?
                .locks
                .keys()
                .iter()
                .cloned(),
            );
        }
        self.acquire_identity_scope(
            &crate::service::identity::repository::IdentityLockScope::new(keys)?,
        )
        .await
        .map_err(Into::into)
    }
    async fn lock_credential(
        &mut self,
        reference: &CredentialRef,
    ) -> Result<Option<CredentialSnapshot>, SecurityError> {
        self.lock_revocation_credential(reference).await
    }
    async fn revoke_scope(
        &mut self,
        principal: &PrincipalRef,
        scope: &super::revocation::StoredRevocationScope,
        at: u64,
    ) -> Result<(), SecurityError> {
        self.revoke_stored_scope(principal, scope, at).await
    }
    async fn consent_application(
        &mut self,
        principal: &PrincipalRef,
        consent_id: i32,
    ) -> Result<String, SecurityError> {
        self.resolve_consent_application(principal, consent_id)
            .await
    }
    async fn local_user(&mut self, username: &str) -> Result<Option<user::Model>, SecurityError> {
        self.run(
            user::Entity::find()
                .filter(user::Column::Username.eq(username))
                .one(&self.transaction),
        )
        .await
    }
    async fn register_local_user(
        &mut self,
        username: &str,
        password_hash: &SecretToken,
        nickname: &str,
    ) -> Result<user::Model, SecurityError> {
        let role = self
            .run(role::Entity::find_by_id(role::RoleEnum::User.default_id()).one(&self.transaction))
            .await?
            .ok_or(SecurityError::DependencyUnavailable)?;
        if role.name != role::RoleEnum::User.get_name() {
            return Err(SecurityError::DependencyUnavailable);
        }
        let time = chrono::DateTime::from_timestamp_millis(
            i64::try_from(now(self.clock.as_ref())?)
                .map_err(|_| SecurityError::DependencyUnavailable)?,
        )
        .ok_or(SecurityError::DependencyUnavailable)?
        .naive_utc();
        let insert = user::ActiveModel {
            id: sea_orm::ActiveValue::NotSet,
            username: Set(username.to_owned()),
            password: Set(Some(password_hash.expose_secret().to_owned())),
            nickname: Set(Some(nickname.to_owned())),
            role_id: Set(role.id),
            create_time: Set(time),
            update_time: Set(time),
            description: Set(None),
            ..Default::default()
        };
        self.budget
            .run(insert.insert(&self.transaction))
            .await?
            .map_err(|error| {
                if matches!(
                    error.sql_err(),
                    Some(sea_orm::SqlErr::UniqueConstraintViolation(_))
                ) {
                    SecurityError::Conflict
                } else {
                    unavailable(error)
                }
            })
    }
    async fn session_client(
        &mut self,
        issuer: &str,
        client_id: &str,
    ) -> Result<Option<security_binding::session_client::Model>, SecurityError> {
        use security_binding::session_client;
        self.run(
            session_client::Entity::find_by_id((issuer.to_owned(), client_id.to_owned()))
                .filter(session_client::Column::Enabled.eq(true))
                .one(&self.transaction),
        )
        .await
    }
    fn checked_at(&self) -> u64 {
        self.checked_at
    }
    fn renew_budget(&mut self) -> Result<(), SecurityError> {
        self.budget = self.budget.renewed()?;
        Ok(())
    }
    fn renewed_budget(&self) -> Result<SecurityBudget, SecurityError> {
        self.budget.renewed()
    }
    async fn oidc_client(
        &mut self,
        client_id: &str,
    ) -> Result<Option<oauth_client::Model>, SecurityError> {
        self.run(
            oauth_client::Entity::find()
                .filter(oauth_client::Column::ClientId.eq(client_id))
                .one(&self.transaction),
        )
        .await
    }
    async fn legacy_oidc_client(
        &mut self,
        client_id: &str,
    ) -> Result<Option<oauth_client::Model>, SecurityError> {
        let Some(initial) = self.oidc_client(client_id).await? else {
            return Ok(None);
        };
        self.acquire_identity_scope(
            &crate::service::identity::repository::IdentityLockScope::new(vec![
                crate::service::identity::repository::IdentityLockKey::OAuthClient(initial.id),
            ])?,
        )
        .await
        .map_err(SecurityError::from)?;
        let current = self.oidc_client(client_id).await?;
        if current
            .as_ref()
            .is_none_or(|c| c.management_state != "legacy_unmanaged")
        {
            return Err(SecurityError::InvalidCredential);
        }
        Ok(current)
    }
    async fn authorization_code(
        &mut self,
        secret: &SecretToken,
    ) -> Result<Option<oauth_authorization_code::Model>, SecurityError> {
        self.run(
            oauth_authorization_code::Entity::find()
                .filter(
                    sea_orm::Condition::any()
                        .add(
                            oauth_authorization_code::Column::CodeDigest
                                .eq(Sha256::digest(secret.expose_secret().as_bytes()).to_vec()),
                        )
                        .add(
                            sea_orm::Condition::all()
                                .add(oauth_authorization_code::Column::CodeDigest.is_null())
                                .add(
                                    sea_orm::Condition::any()
                                        .add(oauth_authorization_code::Column::Code.eq(format!(
                                            "sha256:{}",
                                            hex::encode(Sha256::digest(
                                                secret.expose_secret().as_bytes()
                                            ))
                                        )))
                                        .add(
                                            sea_orm::Condition::all()
                                                .add(
                                                    oauth_authorization_code::Column::Code
                                                        .not_like("sha256:%"),
                                                )
                                                .add(
                                                    oauth_authorization_code::Column::Code
                                                        .eq(secret.expose_secret()),
                                                ),
                                        ),
                                ),
                        ),
                )
                .one(&self.transaction),
        )
        .await
    }
    async fn consume_code(&mut self, id: i32, at: u64) -> Result<(), SecurityError> {
        let deadline = chrono::DateTime::from_timestamp_millis(
            i64::try_from(
                at.checked_add(1000)
                    .ok_or(SecurityError::InvalidCredential)?,
            )
            .map_err(|_| SecurityError::InvalidCredential)?,
        )
        .ok_or(SecurityError::InvalidCredential)?
        .naive_utc();
        let result = self
            .run(
                oauth_authorization_code::Entity::update_many()
                    .col_expr(
                        oauth_authorization_code::Column::Used,
                        sea_orm::sea_query::Expr::value(true),
                    )
                    .filter(oauth_authorization_code::Column::Id.eq(id))
                    .filter(oauth_authorization_code::Column::Used.eq(false))
                    .filter(oauth_authorization_code::Column::ExpiresAt.gt(deadline))
                    .exec(&self.transaction),
            )
            .await?;
        if result.rows_affected != 1 {
            return Err(SecurityError::InvalidCredential);
        }
        Ok(())
    }
    async fn session_bounds(
        &mut self,
        claims: &SecurityAccessClaims,
    ) -> Result<CredentialBounds, SecurityError> {
        use crate::service::authority::{uri_operation, uri_resource};
        let Some((user, role)) = self.policy_user(claims).await? else {
            return Err(SecurityError::InvalidCredential);
        };
        let superadmin = role
            .as_ref()
            .is_some_and(|r| r.name == role::RoleEnum::Superadmin.get_name());
        let mut grants = Vec::new();
        if claims.application == "yufu" {
            let rows = self
                .run(authority::Entity::find().all(&self.transaction))
                .await?;
            let overrides = self
                .run(
                    user_authority::Entity::find()
                        .filter(user_authority::Column::UserId.eq(user.id))
                        .all(&self.transaction),
                )
                .await?;
            let allowed = self
                .run(
                    authority_role::Entity::find()
                        .filter(authority_role::Column::RoleId.eq(user.role_id))
                        .all(&self.transaction),
                )
                .await?;
            for row in rows {
                if overrides
                    .iter()
                    .any(|r| r.authority_id == row.id && !r.allow)
                {
                    continue;
                }
                if overrides
                    .iter()
                    .any(|r| r.authority_id == row.id && r.allow)
                    || (role.is_some()
                        && (superadmin || allowed.iter().any(|r| r.authority_id == row.id)))
                {
                    let resource =
                        uri_resource(&claims.application, &row.method, &row.authority_uri)?;
                    grants.push(ScopedOperation::new(
                        uri_operation(row.id)?,
                        vec![ResourceSelector::new(
                            &claims.application,
                            ResourceScope::Exact {
                                target: resource.target().clone(),
                            },
                        )?],
                    )?);
                }
            }
            // New interactive management credentials carry a separately scoped
            // ceiling for the MCP resource server. Refresh retains the old ceiling.
            let applications = self
                .run(application::Entity::find().all(&self.transaction))
                .await?;
            for app in applications {
                if app.app_key != "yufu" {
                    grants.extend(
                        self.current_application_bounds(claims, &app.app_key)
                            .await?
                            .grants()
                            .iter()
                            .cloned(),
                    );
                }
            }
        } else {
            return self
                .current_application_bounds(claims, &claims.application)
                .await;
        }
        Ok(CredentialBounds::new(grants))
    }
    async fn application_bounds(
        &mut self,
        claims: &SecurityAccessClaims,
        application: &str,
    ) -> Result<CredentialBounds, SecurityError> {
        self.current_application_bounds(claims, application).await
    }
    async fn prepare_mcp_creation(
        &mut self,
        principal: &PrincipalRef,
    ) -> Result<(), SecurityError> {
        self.serialize_user_roots(principal).await?;
        self.check_mcp_quota(principal).await
    }
    async fn register_mcp(
        &mut self,
        registration: McpRegistration,
    ) -> Result<crate::entity::mcp_token::Model, SecurityError> {
        self.insert_mcp(registration).await
    }
    async fn mcp_metadata(
        &mut self,
        principal: &PrincipalRef,
        id: crate::IdType,
    ) -> Result<Option<crate::entity::mcp_token::Model>, SecurityError> {
        self.owned_mcp_metadata(principal, id).await
    }
    async fn consume_mcp(&mut self, old: &CredentialRef, at: u64) -> Result<(), SecurityError> {
        self.consume_mcp_credential(old, at).await
    }
    async fn list_mcp(
        &mut self,
        principal: &PrincipalRef,
    ) -> Result<Vec<crate::entity::mcp_token::Model>, SecurityError> {
        self.active_mcp_metadata(principal).await
    }
    async fn rename_mcp(
        &mut self,
        principal: &PrincipalRef,
        id: crate::IdType,
        name: &str,
    ) -> Result<(), SecurityError> {
        self.rename_owned_mcp(principal, id, name).await
    }
    async fn register_session_pair(&mut self, r: SessionRegistration) -> Result<(), SecurityError> {
        if r.new_roots {
            self.serialize_session_mint(&PrincipalRef::new(
                &r.claims.iss,
                r.claims.principal_kind,
                &r.claims.sub,
            )?)
            .await?;
        }
        fn uuid(value: &str) -> Result<Uuid, SecurityError> {
            value.parse().map_err(|_| SecurityError::InvalidCredential)
        }
        fn millis(seconds: u64) -> Result<i64, SecurityError> {
            i64::try_from(
                seconds
                    .checked_mul(1000)
                    .ok_or(SecurityError::InvalidCredential)?,
            )
            .map_err(|_| SecurityError::InvalidCredential)
        }
        let c = r.claims;
        let grant_id = uuid(&c.grant_id)?;
        let session_id = uuid(
            c.session_id
                .as_deref()
                .ok_or(SecurityError::InvalidCredential)?,
        )?;
        let family_id = uuid(
            c.family_id
                .as_deref()
                .ok_or(SecurityError::InvalidCredential)?,
        )?;
        let issued_at = millis(c.iat)?;
        let token_expires_at = r
            .token_expires_at
            .map(|value| i64::try_from(value).map_err(|_| SecurityError::InvalidCredential))
            .transpose()?;
        if r.new_roots {
            self.run(
                grant::ActiveModel {
                    id: Set(grant_id),
                    issuer: Set(c.iss.clone()),
                    principal_kind: Set("user".into()),
                    subject: Set(c.sub.clone()),
                    application: Set(c.application.clone()),
                    grant_kind: Set("session".into()),
                    created_at: Set(issued_at),
                    revoked_at: Set(None),
                }
                .insert(&self.transaction),
            )
            .await?;
            self.run(
                session::ActiveModel {
                    id: Set(session_id),
                    issuer: Set(c.iss.clone()),
                    principal_kind: Set("user".into()),
                    subject: Set(c.sub.clone()),
                    created_at: Set(issued_at),
                    revoked_at: Set(None),
                    token_expires_at: Set(token_expires_at),
                    ..Default::default()
                }
                .insert(&self.transaction),
            )
            .await?;
            self.run(
                family::ActiveModel {
                    id: Set(family_id),
                    issuer: Set(c.iss.clone()),
                    principal_kind: Set("user".into()),
                    subject: Set(c.sub.clone()),
                    application: Set(c.application.clone()),
                    grant_id: Set(grant_id),
                    session_id: Set(session_id),
                    created_at: Set(issued_at),
                    revoked_at: Set(None),
                }
                .insert(&self.transaction),
            )
            .await?;
        }
        let access = credential::ActiveModel {
            issuer: Set(c.iss.clone()),
            jti: Set(c.jti.clone()),
            principal_kind: Set("user".into()),
            subject: Set(c.sub),
            credential_kind: Set("access".into()),
            token_use: Set("user_session".into()),
            audience: Set(c.aud),
            application: Set(c.application),
            bounds: Set(
                serde_json::to_value(c.bounds).map_err(|_| SecurityError::InvalidCredential)?
            ),
            binding: Set(
                serde_json::to_value(c.binding).map_err(|_| SecurityError::InvalidCredential)?
            ),
            grant_id: Set(grant_id),
            session_id: Set(Some(session_id)),
            family_id: Set(Some(family_id)),
            paired_access_jti: Set(None),
            oidc_client_id: Set(r.client_id),
            revocation_parent_jti: Set(None),
            minted_by: Set(r
                .minted_by
                .map(|v| serde_json::json!({"issuer":v.issuer(),"jti":v.jti()}))),
            signing_key_id: Set(Some(r.key_id)),
            secret_digest: Set(None),
            issued_at: Set(issued_at),
            not_before: Set(None),
            expires_at: Set(millis(c.exp)?),
            revoked_at: Set(None),
            consumed_at: Set(None),
            replacement_jti: Set(None),
        };
        self.run(access.clone().insert(&self.transaction)).await?;
        let mut refresh = access;
        refresh.jti = Set(r.refresh_jti);
        refresh.credential_kind = Set("refresh".into());
        refresh.paired_access_jti = Set(Some(c.jti));
        refresh.signing_key_id = Set(None);
        refresh.secret_digest = Set(Some(r.refresh_digest.to_vec()));
        refresh.expires_at =
            Set(i64::try_from(r.refresh_expires_at)
                .map_err(|_| SecurityError::InvalidCredential)?);
        self.run(refresh.insert(&self.transaction)).await?;
        Ok(())
    }
    async fn lock_refresh(
        &mut self,
        issuer: &str,
        secret: &SecretToken,
    ) -> Result<Option<CredentialSnapshot>, SecurityError> {
        let Some(row) = self
            .run(
                credential::Entity::find()
                    .filter(credential::Column::Issuer.eq(issuer))
                    .filter(credential::Column::CredentialKind.eq("refresh"))
                    .filter(credential::Column::SecretDigest.eq(refresh_digest(secret).to_vec()))
                    .one(&self.transaction),
            )
            .await?
        else {
            return Ok(None);
        };
        self.lock_identity_credential(&row).await?;
        let row = self
            .run(
                credential::Entity::find_by_id((issuer.to_owned(), row.jti.clone()))
                    .one(&self.transaction),
            )
            .await?
            .ok_or(SecurityError::InvalidCredential)?;
        self.snapshot(row).await.map(Some)
    }
    async fn consume_refresh_pair(
        &mut self,
        old: &CredentialRef,
        paired: &CredentialRef,
        at: u64,
    ) -> Result<(), SecurityError> {
        let at = i64::try_from(at).map_err(|_| SecurityError::InvalidCredential)?;
        let result = self.run(self.transaction.execute_raw(Statement::from_sql_and_values(DbBackend::Postgres,
            "UPDATE security_credential SET consumed_at=$3 WHERE issuer=$1 AND jti=$2 AND credential_kind='refresh' AND consumed_at IS NULL AND revoked_at IS NULL AND replacement_jti IS NULL",
            [old.issuer().into(),old.jti().into(),at.into()]))).await?;
        if result.rows_affected() != 1 {
            return Err(SecurityError::Conflict);
        }
        let result = self.run(self.transaction.execute_raw(Statement::from_sql_and_values(DbBackend::Postgres,
            "UPDATE security_credential SET revoked_at=$3 WHERE issuer=$1 AND jti=$2 AND credential_kind='access' AND revoked_at IS NULL",
            [paired.issuer().into(),paired.jti().into(),at.into()]))).await?;
        if result.rows_affected() != 1 {
            return Err(SecurityError::CredentialRevoked);
        }
        Ok(())
    }
    async fn link_refresh_replacement(
        &mut self,
        old: &CredentialRef,
        replacement: &str,
    ) -> Result<(), SecurityError> {
        let result = self.run(self.transaction.execute_raw(Statement::from_sql_and_values(DbBackend::Postgres,
            "UPDATE security_credential SET replacement_jti=$3 WHERE issuer=$1 AND jti=$2 AND consumed_at IS NOT NULL AND replacement_jti IS NULL",
            [old.issuer().into(),old.jti().into(),replacement.into()]))).await?;
        if result.rows_affected() != 1 {
            return Err(SecurityError::Conflict);
        }
        Ok(())
    }
    async fn revoke_refresh_family(
        &mut self,
        consumed: &CredentialRef,
        at: u64,
    ) -> Result<(), SecurityError> {
        let at = i64::try_from(at).map_err(|_| SecurityError::InvalidCredential)?;
        self.run(self.transaction.execute_raw(Statement::from_sql_and_values(DbBackend::Postgres,
            "UPDATE security_refresh_family f SET revoked_at=COALESCE(f.revoked_at,$3) FROM security_credential c WHERE c.issuer=$1 AND c.jti=$2 AND c.credential_kind='refresh' AND c.consumed_at IS NOT NULL AND f.id=c.family_id AND f.issuer=c.issuer",
            [consumed.issuer().into(),consumed.jti().into(),at.into()]))).await?;
        // Only the explicit delegation edge propagates revocation. minted_by
        // remains audit metadata and must never become a revocation parent.
        self.run(self.transaction.execute_raw(Statement::from_sql_and_values(DbBackend::Postgres,
            "WITH RECURSIVE descendants(jti) AS (SELECT c.jti FROM security_credential c JOIN security_credential old ON old.issuer=c.issuer AND old.family_id=c.family_id WHERE old.issuer=$1 AND old.jti=$2 UNION SELECT c.jti FROM security_credential c JOIN descendants d ON c.revocation_parent_jti=d.jti WHERE c.issuer=$1) UPDATE security_credential c SET revoked_at=COALESCE(c.revoked_at,$3) WHERE c.issuer=$1 AND c.jti IN (SELECT jti FROM descendants)",
            [consumed.issuer().into(),consumed.jti().into(),at.into()]))).await?;
        Ok(())
    }
    async fn revoke_session_pair(
        &mut self,
        refresh: &CredentialRef,
        at: u64,
    ) -> Result<(), SecurityError> {
        let at = i64::try_from(at).map_err(|_| SecurityError::InvalidCredential)?;
        self.run(self.transaction.execute_raw(Statement::from_sql_and_values(DbBackend::Postgres,
            "UPDATE security_credential SET revoked_at=COALESCE(revoked_at,$3) WHERE issuer=$1 AND (jti=$2 OR jti=(SELECT paired_access_jti FROM security_credential WHERE issuer=$1 AND jti=$2))",
            [refresh.issuer().into(), refresh.jti().into(), at.into()]))).await?;
        Ok(())
    }
    async fn application_policy(
        &mut self,
        claims: &SecurityAccessClaims,
        operation: &OperationContext,
    ) -> Result<PolicySnapshot, SecurityError> {
        use crate::service::permission::{registered_operation, resource_selector};
        let principal = PrincipalRef::new(&claims.iss, claims.principal_kind, &claims.sub)?;
        let mut snapshot = PolicySnapshot::new(
            principal.clone(),
            &claims.application,
            claims.bounds.clone(),
        )?;
        if operation.operation.as_str() == "task:read" {
            snapshot = snapshot.with_constraints(vec![ResourceConstraint::OwnerIsActor])?;
        }
        let Some(app) = self
            .run(
                application::Entity::find()
                    .filter(application::Column::AppKey.eq(&claims.application))
                    .one(&self.transaction),
            )
            .await?
        else {
            return Ok(snapshot);
        };
        let matching: Vec<_> = self
            .run(
                permission::Entity::find()
                    .filter(permission::Column::ApplicationId.eq(app.id))
                    .all(&self.transaction),
            )
            .await?
            .into_iter()
            .filter(|row| registered_operation(row).as_ref() == Some(&operation.operation))
            .collect();
        if matching.is_empty() {
            return Ok(snapshot);
        }
        snapshot = snapshot.with_registered_operations(vec![operation.operation.clone()]);
        if claims.principal_kind == PrincipalKind::Machine {
            let Some(binding) = self
                .service_binding(&ServiceBindingKey {
                    principal: principal.clone(),
                    token_use: claims.token_use,
                    application: claims.application.clone(),
                    audience: claims.aud.clone(),
                })
                .await?
            else {
                return Ok(snapshot);
            };
            let rules = binding
                .bounds()
                .grants()
                .iter()
                .map(|grant| {
                    PolicyRule::new(
                        PolicySubject::Principal(principal.clone()),
                        RuleEffect::Allow,
                        grant.clone(),
                        vec![],
                    )
                })
                .collect::<Result<Vec<_>, _>>()?;
            return Ok(snapshot.with_rules(rules));
        }
        let Some((user, role)) = self.policy_user(claims).await? else {
            return Ok(snapshot);
        };
        let ids: Vec<_> = matching.iter().map(|row| row.id).collect();
        let overrides = self
            .run(
                user_permission::Entity::find()
                    .filter(user_permission::Column::UserId.eq(user.id))
                    .filter(user_permission::Column::PermissionId.is_in(ids.clone()))
                    .all(&self.transaction),
            )
            .await?;
        let role_grants = self
            .run(
                role_permission::Entity::find()
                    .filter(role_permission::Column::RoleId.eq(user.role_id))
                    .filter(role_permission::Column::PermissionId.is_in(ids))
                    .all(&self.transaction),
            )
            .await?;
        let is_super = role
            .as_ref()
            .is_some_and(|role| role.name == role::RoleEnum::Superadmin.get_name());
        if let Some(role) = &role {
            snapshot = snapshot.with_roles(vec![role.id.to_string()])?;
        }
        let mut rules = Vec::new();
        for row in matching {
            let explicit: Vec<_> = overrides
                .iter()
                .filter(|entry| entry.permission_id == row.id)
                .collect();
            let role_allowed = role.is_some()
                && (is_super
                    || role_grants
                        .iter()
                        .any(|entry| entry.permission_id == row.id));
            if explicit.is_empty() && !role_allowed {
                continue;
            }
            let grant = ScopedOperation::new(
                operation.operation.clone(),
                vec![resource_selector(&row, &claims.application)?],
            )?;
            for entry in explicit {
                rules.push(PolicyRule::new(
                    PolicySubject::Principal(principal.clone()),
                    if entry.allow {
                        RuleEffect::Allow
                    } else {
                        RuleEffect::Deny
                    },
                    grant.clone(),
                    vec![],
                )?);
            }
            if role_allowed {
                rules.push(PolicyRule::new(
                    PolicySubject::Role(user.role_id.to_string()),
                    RuleEffect::Allow,
                    grant,
                    vec![],
                )?);
            }
        }
        Ok(snapshot.with_rules(rules))
    }
    async fn uri_policy(
        &mut self,
        claims: &SecurityAccessClaims,
        method: &str,
        route: &str,
    ) -> Result<(PolicySnapshot, OperationContext), SecurityError> {
        use crate::service::authority::{uri_operation, uri_resource};
        let principal = PrincipalRef::new(&claims.iss, claims.principal_kind, &claims.sub)?;
        let resource = uri_resource(&claims.application, method, route)?;
        let mut snapshot = PolicySnapshot::new(
            principal.clone(),
            &claims.application,
            claims.bounds.clone(),
        )?;
        let authority = self
            .run(
                authority::Entity::find()
                    .filter(authority::Column::Method.eq(method.to_ascii_uppercase()))
                    .filter(authority::Column::AuthorityUri.eq(route))
                    .one(&self.transaction),
            )
            .await?;
        let operation = match &authority {
            Some(authority) => uri_operation(authority.id)?,
            None => OperationId::new("idp.uri:unregistered")?,
        };
        let context = OperationContext {
            operation: operation.clone(),
            resource: resource.clone(),
            facts: ResourceFacts::default(),
        };
        let Some(authority) = authority else {
            return Ok((snapshot, context));
        };
        snapshot = snapshot.with_registered_operations(vec![operation.clone()]);
        let Some((user, role)) = self.policy_user(claims).await? else {
            return Ok((snapshot, context));
        };
        let grant = ScopedOperation::new(
            operation,
            vec![ResourceSelector::new(
                &claims.application,
                ResourceScope::Exact {
                    target: resource.target().clone(),
                },
            )?],
        )?;
        let overrides = self
            .run(
                user_authority::Entity::find()
                    .filter(user_authority::Column::UserId.eq(user.id))
                    .filter(user_authority::Column::AuthorityId.eq(authority.id))
                    .all(&self.transaction),
            )
            .await?;
        let mut rules = Vec::new();
        for entry in overrides {
            rules.push(PolicyRule::new(
                PolicySubject::Principal(principal.clone()),
                if entry.allow {
                    RuleEffect::Allow
                } else {
                    RuleEffect::Deny
                },
                grant.clone(),
                vec![],
            )?);
        }
        if let Some(role) = role {
            let role_id = role.id.to_string();
            snapshot = snapshot.with_roles(vec![role_id.clone()])?;
            let role_granted = role.name == role::RoleEnum::Superadmin.get_name()
                || self
                    .run(
                        authority_role::Entity::find()
                            .filter(authority_role::Column::RoleId.eq(role.id))
                            .filter(authority_role::Column::AuthorityId.eq(authority.id))
                            .one(&self.transaction),
                    )
                    .await?
                    .is_some();
            if role_granted {
                rules.push(PolicyRule::new(
                    PolicySubject::Role(role_id),
                    RuleEffect::Allow,
                    grant,
                    vec![],
                )?);
            }
        }
        Ok((snapshot.with_rules(rules), context))
    }
    async fn credential(
        &mut self,
        reference: &CredentialRef,
    ) -> Result<Option<CredentialSnapshot>, SecurityError> {
        match self
            .run(
                credential::Entity::find_by_id((
                    reference.issuer().to_owned(),
                    reference.jti().to_owned(),
                ))
                .one(&self.transaction),
            )
            .await?
        {
            Some(row) => self.snapshot(row).await.map(Some),
            None => Ok(None),
        }
    }
    async fn refresh(
        &mut self,
        issuer: &str,
        secret: &SecretToken,
    ) -> Result<Option<CredentialSnapshot>, SecurityError> {
        PrincipalRef::new(issuer, PrincipalKind::User, "refresh-lookup")?;
        if secret.expose_secret().len() > 65_536 {
            return Err(SecurityError::InvalidCredential);
        }
        let row = self
            .run(
                credential::Entity::find()
                    .filter(credential::Column::Issuer.eq(issuer))
                    .filter(credential::Column::CredentialKind.eq("refresh"))
                    .filter(credential::Column::SecretDigest.eq(refresh_digest(secret).to_vec()))
                    .one(&self.transaction),
            )
            .await?;
        match row {
            Some(row) => self.snapshot(row).await.map(Some),
            None => Ok(None),
        }
    }
    async fn service_binding(
        &mut self,
        key: &ServiceBindingKey,
    ) -> Result<Option<ServiceBinding>, SecurityError> {
        if key.principal.kind() != PrincipalKind::Machine
            || !matches!(
                key.token_use,
                TokenUse::SecurityService | TokenUse::PermissionSync
            )
        {
            return Ok(None);
        }
        validate_application(&key.application)?;
        let token_use = match key.token_use {
            TokenUse::SecurityService => "security_service",
            _ => "permission_sync",
        };
        let row = self
            .run(
                security_binding::Entity::find()
                    .filter(security_binding::Column::Issuer.eq(key.principal.issuer()))
                    .filter(security_binding::Column::ClientId.eq(key.principal.subject()))
                    .filter(security_binding::Column::TokenUse.eq(token_use))
                    .filter(security_binding::Column::Application.eq(&key.application))
                    .filter(security_binding::Column::Audience.eq(&key.audience))
                    .filter(security_binding::Column::Enabled.eq(true))
                    .one(&self.transaction),
            )
            .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let grants: Vec<ScopedOperation> = decode(row.allowed_operations)?;
        if grants
            .iter()
            .flat_map(|g| g.resources())
            .any(|s| s.application() != row.application)
        {
            return Err(SecurityError::DependencyUnavailable);
        }
        let identity: IdentityBinding = decode(row.identity_binding)?;
        validate_binding(&identity, &row.application)?;
        if matches!(identity, IdentityBinding::Device { .. }) {
            return Err(SecurityError::DependencyUnavailable);
        }
        Ok(Some(ServiceBinding {
            identity,
            bounds: CredentialBounds::new(grants),
        }))
    }
    async fn commit(self: Box<Self>) -> Result<(), SecurityError> {
        self.budget.remaining()?;
        self.budget
            .run(self.transaction.commit())
            .await
            .map_err(|_| SecurityError::CommitUncertain)?
            .map_err(commit_failure)
    }
    async fn rollback(self: Box<Self>) -> Result<(), SecurityError> {
        self.budget
            .run(self.transaction.rollback())
            .await?
            .map_err(unavailable)
    }
}

fn commit_failure(error: DbErr) -> SecurityError {
    if let DbErr::Exec(sea_orm::RuntimeErr::SqlxError(e))
    | DbErr::Query(sea_orm::RuntimeErr::SqlxError(e)) = &error
        && let Some(code) = e.as_database_error().and_then(|e| e.code())
    {
        if code == "40001" || code == "40P01" || code.starts_with("23") {
            return SecurityError::Conflict;
        }
        // A server rejection (including a deferred trigger) is an observed
        // abort. Transport failures and unknown completion cannot be replayed.
        if code != "40003" && !code.starts_with("08") {
            return SecurityError::DependencyUnavailable;
        }
    }
    SecurityError::CommitUncertain
}
