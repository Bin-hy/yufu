//! Personal overview reads; never accept a caller-supplied user id.
use super::console::ConsoleAudit;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct AccountAccessOverview {
    pub production: u64,
    pub development: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccountSecurityOverview {
    pub email_verified: bool,
    pub active_centers: u64,
    pub active_rp_sessions: u64,
    pub consents: u64,
    pub external_identities: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccountOverview {
    pub access: AccountAccessOverview,
    pub security: AccountSecurityOverview,
    pub recent_events: Vec<ConsoleAudit>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DeveloperOverview {
    pub apps: u64,
    pub pending_approvals: u64,
    pub inactive_apps: u64,
    pub environments_without_active_config: u64,
    pub environments_without_reader: u64,
}

/// Security-relevant actions shown on the personal workbench.
pub const PERSONAL_ACTIVITY_ACTIONS: &[&str] = &[
    "session.login",
    "session.reauthenticate",
    "session.revoke",
    "session.rp_logout",
    "consent.grant",
    "consent.withdraw",
    "account.profile.update",
    "account.password.change",
    "account.password.reset",
    "account.invitation.accept",
    "external.bind",
    "external.unbind",
    "external.login",
    "external.account_create",
];
