use super::repository::pg::{get, signed, unsigned};
use crate::{
    domain::identity::{
        account_overview::{
            AccountAccessOverview, AccountOverview, AccountSecurityOverview, DeveloperOverview,
            PERSONAL_ACTIVITY_ACTIONS,
        },
        console::ConsoleAudit,
        error::IdentityError,
    },
    service::security::repository::PgSecurityTransaction,
};

impl PgSecurityTransaction {
    pub(crate) async fn identity_account_overview(
        &self,
        user_id: i32,
        now_millis: u64,
        activity_limit: u32,
    ) -> Result<AccountOverview, IdentityError> {
        let security = self
            .identity_one(
                "SELECT
                    (SELECT COUNT(*) FROM identity_sso_session WHERE user_id=$1 AND revoked_at IS NULL AND expires_at>$2) AS active_centers,
                    (SELECT COUNT(*) FROM identity_oidc_rp_session p JOIN identity_sso_session s ON s.id=p.sso_session_id WHERE s.user_id=$1 AND p.revoked_at IS NULL AND s.revoked_at IS NULL AND s.expires_at>$2) AS active_rp_sessions,
                    (SELECT COUNT(*) FROM oauth_consent WHERE user_id=$1) AS consents,
                    (SELECT COUNT(*) FROM identity_external_identity WHERE user_id=$1) AS external_identities,
                    (SELECT email_verified_at IS NOT NULL FROM \"user\" WHERE id=$1) AS email_verified",
                vec![user_id.into(), signed(now_millis)?.into()],
            )
            .await?;
        let access = self
            .identity_one(
                "WITH assigned AS (
                    SELECT application_id FROM identity_app_assignment WHERE user_id=$1 AND target_kind='user'
                    UNION
                    SELECT x.application_id FROM identity_group_member gm JOIN identity_app_assignment x ON x.group_id=gm.group_id WHERE gm.user_id=$1 AND x.target_kind='group'
                 )
                 SELECT
                    COUNT(DISTINCT a.id) FILTER (WHERE EXISTS (
                        SELECT 1 FROM identity_app_environment e
                        WHERE e.application_id=a.id AND e.kind='production' AND e.active_version_id IS NOT NULL
                    )) AS production,
                    COUNT(DISTINCT a.id) FILTER (WHERE EXISTS (
                        SELECT 1 FROM identity_app_environment e
                        WHERE e.application_id=a.id AND e.kind='development' AND e.active_version_id IS NOT NULL
                    )) AS development
                 FROM application a JOIN assigned x ON x.application_id=a.id
                 WHERE a.management_state='managed' AND a.lifecycle='active'",
                vec![user_id.into()],
            )
            .await?;
        let actions = PERSONAL_ACTIVITY_ACTIONS
            .iter()
            .map(|action| format!("'{action}'"))
            .collect::<Vec<_>>()
            .join(",");
        let rows = self
            .identity_rows(
                &format!(
                    "SELECT id,request_id,actor_id,action,object_kind,object_id,happened_at,result,reason_code,change_summary
                     FROM identity_audit_event
                     WHERE actor_id=$1 AND action IN ({actions})
                     ORDER BY happened_at DESC,id DESC LIMIT $2"
                ),
                vec![user_id.into(), i64::from(activity_limit.min(20)).into()],
            )
            .await?;
        let recent_events = rows
            .into_iter()
            .map(|row| {
                let change_summary = get(&row, "change_summary")?;
                super::repository_outbox::validate_summary(&change_summary)?;
                Ok(ConsoleAudit {
                    id: get(&row, "id")?,
                    request_id: get(&row, "request_id")?,
                    actor_id: get(&row, "actor_id")?,
                    action: get(&row, "action")?,
                    object_kind: get(&row, "object_kind")?,
                    object_id: get(&row, "object_id")?,
                    happened_at: unsigned(get::<i64>(&row, "happened_at")?)? / 1000,
                    result: get(&row, "result")?,
                    reason_code: get(&row, "reason_code")?,
                    change_summary,
                })
            })
            .collect::<Result<Vec<_>, IdentityError>>()?;
        Ok(AccountOverview {
            access: AccountAccessOverview {
                production: unsigned(get::<i64>(&access, "production")?)?,
                development: unsigned(get::<i64>(&access, "development")?)?,
            },
            security: AccountSecurityOverview {
                email_verified: get(&security, "email_verified")?,
                active_centers: unsigned(get::<i64>(&security, "active_centers")?)?,
                active_rp_sessions: unsigned(get::<i64>(&security, "active_rp_sessions")?)?,
                consents: unsigned(get::<i64>(&security, "consents")?)?,
                external_identities: unsigned(get::<i64>(&security, "external_identities")?)?,
            },
            recent_events,
        })
    }

    pub(crate) async fn identity_developer_overview(
        &self,
        user_id: i32,
    ) -> Result<DeveloperOverview, IdentityError> {
        let row = self
            .identity_one(
                "WITH apps AS (
                    SELECT a.id,a.lifecycle FROM application a
                    JOIN identity_app_member m ON m.application_id=a.id
                    WHERE m.user_id=$1 AND a.management_state='managed'
                 )
                 SELECT
                    (SELECT COUNT(*) FROM apps) AS apps,
                    (SELECT COUNT(*) FROM identity_app_approval p
                     JOIN identity_app_environment e ON e.id=p.environment_id
                     JOIN apps a ON a.id=e.application_id
                     WHERE p.status='pending') AS pending_approvals,
                    (SELECT COUNT(*) FROM apps WHERE lifecycle<>'active') AS inactive_apps,
                    (SELECT COUNT(*) FROM identity_app_environment e JOIN apps a ON a.id=e.application_id
                     WHERE e.active_version_id IS NULL) AS environments_without_active_config,
                    (SELECT COUNT(*) FROM identity_app_environment e
                     JOIN apps a ON a.id=e.application_id
                     JOIN identity_app_config_version v ON v.id=e.active_version_id
                     WHERE e.active_version_id IS NOT NULL
                       AND NOT EXISTS (
                           SELECT 1 FROM identity_introspection_reader r
                           WHERE r.environment_id=e.id AND r.enabled
                             AND r.approved_audience = v.payload->>'access_audience'
                       )) AS environments_without_reader",
                vec![user_id.into()],
            )
            .await?;
        Ok(DeveloperOverview {
            apps: unsigned(get::<i64>(&row, "apps")?)?,
            pending_approvals: unsigned(get::<i64>(&row, "pending_approvals")?)?,
            inactive_apps: unsigned(get::<i64>(&row, "inactive_apps")?)?,
            environments_without_active_config: unsigned(get::<i64>(
                &row,
                "environments_without_active_config",
            )?)?,
            environments_without_reader: unsigned(get::<i64>(
                &row,
                "environments_without_reader",
            )?)?,
        })
    }
}
