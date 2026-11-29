//! Closed read models for the administrator access directory.
use super::access::AccessSource;
use super::application::AssignmentTarget;
use serde::Serialize;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize)]
pub struct AccessPage<T, C> {
    pub items: Vec<T>,
    pub next: Option<C>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccessAppCounts {
    pub direct_users: u64,
    pub direct_groups: u64,
    pub effective_users: u64,
    pub test_users: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccessDirectTarget {
    pub target: AssignmentTarget,
    pub label: String,
    pub secondary: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccessTestUser {
    pub user_id: i32,
    pub environment_id: Uuid,
    pub username: String,
    pub nickname: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccessAppSummary {
    pub application_id: i32,
    pub name: String,
    pub description: Option<String>,
    pub active: bool,
    pub pending_approval: bool,
    pub revision: u64,
    pub counts: AccessAppCounts,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccessAppDetail {
    pub application_id: i32,
    pub name: String,
    pub active: bool,
    pub revision: u64,
    pub development_environment_id: Uuid,
    pub direct_assignments: Vec<AccessDirectTarget>,
    pub test_users: Vec<AccessTestUser>,
    pub counts: AccessAppCounts,
}

#[derive(Debug, Clone, Serialize)]
pub struct EffectiveMember {
    pub user_id: i32,
    pub username: String,
    pub nickname: String,
    pub enabled: bool,
    pub sources: Vec<AccessSource>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccessGroupSummary {
    pub group_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub revision: u64,
    pub member_count: u64,
    pub app_count: u64,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccessGroupDetail {
    pub group_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub revision: u64,
    pub member_count: u64,
    pub app_count: u64,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccessGroupMember {
    pub user_id: i32,
    pub username: String,
    pub nickname: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccessGroupApp {
    pub application_id: i32,
    pub name: String,
    pub active: bool,
    pub revision: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccessAccountSummary {
    pub user_id: i32,
    pub username: String,
    pub nickname: String,
    pub enabled: bool,
    pub developer_enabled: bool,
    pub direct_apps: u64,
    pub inherited_apps: u64,
    pub effective_apps: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccountGroupMembership {
    pub group_id: Uuid,
    pub name: String,
    pub app_count: u64,
    pub revision: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccessDirectApp {
    pub application_id: i32,
    pub name: String,
    pub active: bool,
    pub revision: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccessAccountDetail {
    pub user_id: i32,
    pub username: String,
    pub nickname: String,
    pub enabled: bool,
    pub developer_enabled: bool,
    pub direct_apps: u64,
    pub inherited_apps: u64,
    pub effective_apps: u64,
    pub direct_applications: Vec<AccessDirectApp>,
    pub groups: Vec<AccountGroupMembership>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EffectiveApp {
    pub application_id: i32,
    pub name: String,
    pub active: bool,
    pub revision: u64,
    pub sources: Vec<AccessSource>,
}

pub enum AccessQuery {
    Apps {
        after: i32,
        limit: u32,
        search: Option<String>,
    },
    AppDetail {
        application_id: i32,
    },
    AppMembers {
        application_id: i32,
        after: i32,
        limit: u32,
        search: Option<String>,
    },
    Groups {
        after: Option<Uuid>,
        limit: u32,
        search: Option<String>,
    },
    GroupDetail {
        group_id: Uuid,
    },
    GroupMembers {
        group_id: Uuid,
        after: i32,
        limit: u32,
        search: Option<String>,
    },
    GroupApps {
        group_id: Uuid,
        after: i32,
        limit: u32,
        search: Option<String>,
    },
    Accounts {
        after: i32,
        limit: u32,
        search: Option<String>,
        enabled: Option<bool>,
    },
    AccountDetail {
        user_id: i32,
    },
    AccountApps {
        user_id: i32,
        after: i32,
        limit: u32,
        search: Option<String>,
    },
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum AccessResult {
    Apps(AccessPage<AccessAppSummary, i32>),
    AppDetail(AccessAppDetail),
    AppMembers(AccessPage<EffectiveMember, i32>),
    Groups(AccessPage<AccessGroupSummary, Uuid>),
    GroupDetail(AccessGroupDetail),
    GroupMembers(AccessPage<AccessGroupMember, i32>),
    GroupApps(AccessPage<AccessGroupApp, i32>),
    Accounts(AccessPage<AccessAccountSummary, i32>),
    AccountDetail(AccessAccountDetail),
    AccountApps(AccessPage<EffectiveApp, i32>),
}
