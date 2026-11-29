# 访问授权中心与用户组管理重构 Plan

> 对应 Spec：`docs/specs/access-authorization-hub/spec.md`
> 状态：已批准并实施（2026-11-29）

## 架构概览

本次改动分为四条主线：管理端读模型、批量写模型、前端三视角、迁移与测试。

- **管理端读模型**：新增 `AccessDirectoryService`，按应用、用户组、账户三个维度提供分页/搜索/聚合计数。读模型不加载全量组成员或全部授权关系，生效访问由服务端 SQL 聚合，来源使用现有 `AccessSource`（直接分配 / 用户组）。
- **批量写模型**：新增 `AccessBatchService`，承载“多目标授权”“批量组成员”“批量测试账户”三类变更。每次批量提交在同一个身份事务中完成锁定、版本重检、写入、访问代际重算、会话撤销、操作回执与审计；任一目标失败则整批回滚。
- **前端三视角**：新增 `/admin/access` 页面，路径分为 `/apps`、`/groups`、`/accounts` 三个视角；用户组管理并入 `/groups`，原 `/admin/groups` 重定向。应用详情中的授权区改为只读摘要 + 跳转。
- **迁移与兼容**：新增“按账户查直配”的部分索引、批量操作权限种子；保留现有单目标接口和用户组 CRUD 接口，避免破坏其他调用方与现有测试。

```text
浏览器
  ├─ /admin/access/apps        ── AccessAppsView
  ├─ /admin/access/groups      ── AccessGroupsView
  └─ /admin/access/accounts    ── AccessAccountsView
            │
            ▼
   web/src/pages/admin/api/access.ts
            │  identityRequest + Idempotency-Key
            ▼
   route/access_directory.rs
     ├─ GET  .../access/*      → AccessDirectoryService → AccessQuery → SQL
     └─ PATCH .../access/*     → AccessBatchService   → AccessBatchPlan → IdentityWrite
```

## 核心数据结构

### 后端读模型

新增 `yufu/src/domain/identity/access_directory.rs`。复用现有 `AssignmentTargetSummary`、`TestUserSummary`、`AccessSource`。

```rust
pub struct AccessPage<T, C> {
    pub items: Vec<T>,
    pub next: Option<C>,
}

pub struct AccessAppCounts {
    pub direct_users: u64,
    pub direct_groups: u64,
    pub effective_users: u64,
    pub test_users: u64,
}

pub struct AccessAppSummary {
    pub application_id: i32,
    pub name: String,
    pub description: Option<String>,
    pub active: bool,
    pub pending_approval: bool,
    pub revision: u64,
    pub counts: AccessAppCounts,
}

pub struct AccessAppDetail {
    pub application_id: i32,
    pub name: String,
    pub active: bool,
    pub revision: u64,
    pub development_environment_id: Uuid,
    pub direct_assignments: Vec<AssignmentTargetSummary>,
    pub test_users: Vec<TestUserSummary>,
    pub counts: AccessAppCounts,
}

pub struct EffectiveMember {
    pub user_id: i32,
    pub username: String,
    pub nickname: String,
    pub enabled: bool,
    pub sources: Vec<AccessSource>,
}

pub struct AccessGroupSummary {
    pub group_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub revision: u64,
    pub member_count: u64,
    pub app_count: u64,
    pub updated_at: u64,
}

pub struct AccessGroupDetail {
    pub group_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub revision: u64,
    pub member_count: u64,
    pub app_count: u64,
    pub updated_at: u64,
}

pub struct AccessGroupMember {
    pub user_id: i32,
    pub username: String,
    pub nickname: String,
    pub enabled: bool,
}

pub struct AccessGroupApp {
    pub application_id: i32,
    pub name: String,
    pub active: bool,
    pub revision: u64,
}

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

pub struct AccountGroupMembership {
    pub group_id: Uuid,
    pub name: String,
    pub app_count: u64,
    pub revision: u64,
}

pub struct AccessAccountDetail {
    pub user_id: i32,
    pub username: String,
    pub nickname: String,
    pub enabled: bool,
    pub developer_enabled: bool,
    pub direct_apps: u64,
    pub inherited_apps: u64,
    pub effective_apps: u64,
    pub groups: Vec<AccountGroupMembership>,
}

pub struct EffectiveApp {
    pub application_id: i32,
    pub name: String,
    pub active: bool,
    pub revision: u64,
    pub sources: Vec<AccessSource>,
}
```

读查询使用闭集合枚举，避免向 `IdentityRepository` 逐项添加方法：

```rust
pub enum AccessQuery {
    Apps { after: i32, limit: u32, search: Option<String> },
    AppDetail { application_id: i32 },
    AppMembers { application_id: i32, after: i32, limit: u32, search: Option<String> },
    Groups { after: Option<Uuid>, limit: u32, search: Option<String> },
    GroupDetail { group_id: Uuid },
    GroupMembers { group_id: Uuid, after: i32, limit: u32, search: Option<String> },
    GroupApps { group_id: Uuid, after: i32, limit: u32, search: Option<String> },
    Accounts { after: i32, limit: u32, search: Option<String>, enabled: Option<bool> },
    AccountDetail { user_id: i32 },
    AccountApps { user_id: i32, after: i32, limit: u32, search: Option<String> },
}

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
```

`IdentityTransaction` 增加一个方法：

```rust
async fn access_read(&mut self, query: AccessQuery) -> Result<AccessResult, IdentityError>;
```

实现放在 `repository_access_directory.rs`，由 `repository_pg.rs` 的 `IdentityTransaction` 实现转发。

### 后端批量写模型

新增 `yufu/src/service/identity/access_batch.rs`。批量请求体与幂等哈希使用同一个结构：

```rust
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
```

约束：

- `SetAssignments` 的 `changes` 非空且不超过 50 项；同一 `application_id` 的所有变更必须携带相同的 `expected_revision`；`(application_id, target)` 不得重复。
- `SetGroupMembers` / `SetTestUsers` 的 `user_ids` 非空且不超过 50 项，去重后排序；`present=false` 不要求账户启用，`present=true` 要求账户启用。
- 计划阶段统计受影响 `(environment_id, user_id)` 对；超过 10,000 对时以 `InvalidInput` 拒绝，前端提示分批或拆分用户组。
- 批量操作不改变单目标接口的语义；单目标接口继续供现有调用方使用。

新增写入命令（`IdentityWrite`）：

```rust
SetAssignments {
    application_id: i32,
    targets: Vec<AssignmentTarget>,
    present: bool,
    expected_revision: u64,
    actor_id: i32,
}
SetGroupMembers {
    group_id: Uuid,
    user_ids: Vec<i32>,
    present: bool,
    expected_revision: u64,
    actor_id: i32,
}
SetTestUsers {
    environment_id: Uuid,
    user_ids: Vec<i32>,
    present: bool,
    expected_revision: u64,
    actor_id: i32,
}
```

实现要点：

- `SetAssignments`：先以 `identity_revision=$expected` 更新一次应用版本（同时 `access_revision+1`），再批量插入/删除目标，最后 obsolete 待审批记录。每个应用每次批量只递增一次版本。
- `SetGroupMembers`：先以 `revision=$expected` 更新一次用户组版本，再批量插入/删除成员；随后一次性递增该组已授权应用的 `identity_revision/access_revision`，并 obsolete 相关待审批记录。
- `SetTestUsers`：先校验环境属于开发环境并取得应用 ID，以 `identity_revision=$expected` 更新应用版本一次，再批量插入/删除测试账户。

### 前端类型与请求

新增 `web/src/pages/admin/api/access-type.ts`，复用 `Page`、`AssignmentSummary`、`TestUserSummary`、`ChangeReceipt`。

```ts
export interface AccessSource {
    kind: 'direct' | 'group' | 'maintainer' | 'test_user'
    source_id: string
    label: string
}

export interface AccessAppSummary {
    application_id: number
    name: string
    description: string | null
    active: boolean
    pending_approval: boolean
    revision: number
    counts: AccessAppCounts
}

export interface AccessAppDetail {
    application_id: number
    name: string
    active: boolean
    revision: number
    development_environment_id: string
    direct_assignments: AssignmentSummary[]
    test_users: TestUserSummary[]
    counts: AccessAppCounts
}

export interface EffectiveMember {
    user_id: number
    username: string
    nickname: string
    enabled: boolean
    sources: AccessSource[]
}

export interface AccessGroupSummary { /* 与后端字段一致 */ }
export interface AccessGroupDetail { /* ... */ }
export interface AccessGroupMember { /* ... */ }
export interface AccessGroupApp { /* ... */ }
export interface AccessAccountSummary { /* ... */ }
export interface AccessAccountDetail { /* ... */ }
export interface EffectiveApp { /* ... */ }

export interface AssignmentChange {
    application_id: number
    expected_revision: number
    target: Assignment
}

export interface AccessBatchRequest {
    present: boolean
    changes: AssignmentChange[]
}

export interface GroupMembersBatchRequest {
    present: boolean
    user_ids: number[]
    expected_revision: number
}

export interface TestUsersBatchRequest {
    present: boolean
    user_ids: number[]
    expected_revision: number
}
```

## 模块设计

### 后端：AccessDirectoryService

**职责：** 管理端访问目录的只读查询；验证中心会话、管理员操作权限、分页参数。

**对外接口：**

```rust
pub struct AccessDirectoryService { repository: Arc<dyn IdentityRepository>, clock: Arc<dyn Clock> }

impl AccessDirectoryService {
    pub async fn apps(&self, secret: &str, after: i32, limit: u32, search: Option<&str>, budget: &SecurityBudget) -> Result<AccessPage<AccessAppSummary, i32>, IdentityError>;
    pub async fn app(&self, secret: &str, id: i32, budget: &SecurityBudget) -> Result<AccessAppDetail, IdentityError>;
    pub async fn app_members(&self, secret: &str, id: i32, after: i32, limit: u32, search: Option<&str>, budget: &SecurityBudget) -> Result<AccessPage<EffectiveMember, i32>, IdentityError>;
    pub async fn groups(&self, secret: &str, after: Option<Uuid>, limit: u32, search: Option<&str>, budget: &SecurityBudget) -> Result<AccessPage<AccessGroupSummary, Uuid>, IdentityError>;
    pub async fn group(&self, secret: &str, id: Uuid, budget: &SecurityBudget) -> Result<AccessGroupDetail, IdentityError>;
    pub async fn group_members(&self, secret: &str, id: Uuid, after: i32, limit: u32, search: Option<&str>, budget: &SecurityBudget) -> Result<AccessPage<AccessGroupMember, i32>, IdentityError>;
    pub async fn group_apps(&self, secret: &str, id: Uuid, after: i32, limit: u32, search: Option<&str>, budget: &SecurityBudget) -> Result<AccessPage<AccessGroupApp, i32>, IdentityError>;
    pub async fn accounts(&self, secret: &str, after: i32, limit: u32, search: Option<&str>, enabled: Option<bool>, budget: &SecurityBudget) -> Result<AccessPage<AccessAccountSummary, i32>, IdentityError>;
    pub async fn account(&self, secret: &str, id: i32, budget: &SecurityBudget) -> Result<AccessAccountDetail, IdentityError>;
    pub async fn account_apps(&self, secret: &str, id: i32, after: i32, limit: u32, search: Option<&str>, budget: &SecurityBudget) -> Result<AccessPage<EffectiveApp, i32>, IdentityError>;
}
```

**依赖：** `IdentityRepository`、`Clock`、`browser::read_sso_cookie`、`read_current_actor`、`authorize_identity_operation`、`finish_read`。

**授权映射：**

- 应用相关读取：`IdentityOperation::ApplicationRead`
- 用户组相关读取：`IdentityOperation::GroupRead`
- 账户相关读取：`IdentityOperation::AccountRead`
- 所有读取都使用当前中心会话（SSO Cookie），不使用 JWT。

### 后端：AccessBatchService

**职责：** 原子执行三类批量变更，复用现有身份事务、锁定、幂等回执和审计模型。

**对外接口：**

```rust
pub struct AccessBatchService { repository: Arc<dyn IdentityRepository>, clock: Arc<dyn Clock> }

impl AccessBatchService {
    pub async fn mutate(
        &self,
        evidence: &BrowserWriteEvidence,
        mutation: AccessBatchMutation,
        key: &str,
        request_id: Uuid,
        budget: &SecurityBudget,
    ) -> Result<SafeOperationReceipt, IdentityError>;
}
```

**内部结构：**

```rust
struct AccessBatchPlan {
    locks: IdentityLockScope,
    expected_apps: BTreeMap<i32, u64>,
    apps: Vec<ApplicationWorkspace>,
    group: Option<GroupMeta>,
    users: Vec<i32>,
    pairs: Vec<(Uuid, i32)>,
    revocations: Vec<(IdentityRevocationScope, IdentityRevocationPlan)>,
}

struct GroupMeta {
    group_id: Uuid,
    revision: u64,
    app_ids: Vec<i32>,
}
```

**流程：**

1. 校验幂等键、规范化请求、计算请求哈希。
2. 启动身份事务，读取当前操作者并授权对应批量操作。
3. 若同一操作者、操作类型、幂等键已有回执：哈希一致返回原回执，否则返回冲突。
4. 加载计划：应用工作区、必要时用户组元数据、受影响账户、受影响应用环境、撤销计划；汇总锁定键。
5. 获取锁定后重新读取全部依赖，校验应用/用户组版本与加载结果。
6. 按变更类型应用写入：
   - `SetAssignments`：按应用分组，比较当前直配，仅对实际变化的目标调用一次 `IdentityWrite::SetAssignments`；每个应用版本只递增一次。
   - `SetGroupMembers`：比较当前成员子集，仅对实际变化的用户调用一次 `IdentityWrite::SetGroupMembers`；组版本只递增一次。
   - `SetTestUsers`：比较当前测试账户，仅对实际变化的用户调用一次 `IdentityWrite::SetTestUsers`；应用版本只递增一次。
7. 对受影响 `(environment_id, user_id)` 对执行 `RecomputeGeneration`；比较写入前后的 live RP 会话，生成撤销列表。
8. 保存操作回执，追加一条批次审计（包含操作者、目标范围、变化数量、实际变化目标），按应用关联审计，按撤销列表入队登出。
9. 返回回执；前端刷新当前详情与列表。

**操作类型与审计对象：**

| 批量操作 | operation kind | 审计 object_kind |
|---|---|---|
| 多目标授权 | `access.assignments.batch` | `access` |
| 批量组成员 | `group.members.batch` | `group` |
| 批量测试账户 | `application.test_users.batch` | `application` |

### 后端：路由模块

新增 `yufu/src/route/access_directory.rs`，由 `identity_browser.rs` 合并。

```text
GET    /admin/access/apps
GET    /admin/access/apps/{id}
GET    /admin/access/apps/{id}/members
GET    /admin/access/groups
GET    /admin/access/groups/{id}
GET    /admin/access/groups/{id}/members
GET    /admin/access/groups/{id}/apps
GET    /admin/access/accounts
GET    /admin/access/accounts/{id}
GET    /admin/access/accounts/{id}/apps
PATCH  /admin/access/assignments
PATCH  /admin/groups/{id}/members
PATCH  /admin/apps/{id}/environments/{env}/test-users
```

- 所有写接口使用 `Idempotency-Key` 请求头、`browser::verify_write` 和 `single_key`。
- 读接口使用 `browser::read_sso_cookie`。
- 请求体使用 `deny_unknown_fields`；路径/查询参数解析失败按 `InvalidInput` 处理。
- 现有 `POST/PATCH/DELETE /admin/groups` 保留给组 CRUD；新的组详情/成员/应用读取使用上述分页接口。
- 现有单目标授权与测试账户接口保留，不删除。

### 后端：权限种子与索引

新增操作：

```rust
AccessAssignmentBatch  // PATCH /admin/access/assignments
GroupMemberBatch       // PATCH /admin/groups/{id}/members
ApplicationTestUserBatch // PATCH /admin/apps/{id}/environments/{env}/test-users
```

`legacy_registration` 分别映射到现有单目标操作的路由，让已有管理员授权自动继承；新增 `seed/m20261129_000002_access_batch_operations.rs` 调用基础操作迁移，并注册到 `seed/mod.rs` 与 `migration/mod.rs`。

新增索引迁移 `m20261129_000001_access_assignment_user_index.rs`：

```sql
CREATE INDEX identity_assignment_user
ON identity_app_assignment(user_id, application_id)
WHERE target_kind = 'user';
```

用于账户视角的“直配应用数 / 直配应用列表 / 生效应用”查询；用户组相关查询已有 `identity_group_member_user(user_id,group_id)` 与 `identity_assignment_group(group_id,application_id)`。

### 前端：页面与组件

新增页面：

- `web/src/pages/admin/views/access.vue`：访问授权外壳；根据路由 meta 渲染三个视角；顶部提供“按应用 / 按用户组 / 按账户”路由切换。
- `web/src/pages/admin/components/access/access-apps-view.vue`：左侧应用列表 + 右侧详情（直配账户、直配用户组、生效账户、开发测试账户）。
- `web/src/pages/admin/components/access/access-groups-view.vue`：左侧用户组列表 + 右侧详情（基本信息、成员、应用授权）。
- `web/src/pages/admin/components/access/access-accounts-view.vue`：左侧账户列表 + 右侧详情（直配应用、所属用户组、生效应用）。
- `web/src/pages/admin/components/access/access-target-picker.vue`：可复用的“搜索 + 多选 + 已选列表”选择器，用于添加账户/用户组/应用；复用现有 `EntityPicker` 的搜索交互与 `entity-picker-option` 选择项，在外层累积多选。
- `web/src/pages/admin/components/access/access-source-badges.vue`：统一渲染“直配 / 组：名称”来源徽章。

交互约定：

- 左侧列表支持搜索、分页、刷新、空状态；选中项写入路径参数。
- 右侧详情使用服务端返回的计数与分页列表，不在前端合并分页数据。
- 移除操作使用当前详情返回的版本号；添加操作使用当前应用/组版本或所选应用的最新版本。
- 批量提交期间禁用重复提交；成功后刷新详情与列表；失败保留已选内容。
- 移除确认文案：
  - 移除组对应用的授权：显示该组成员数，并说明会影响依赖该组获得访问的成员。
  - 移除组成员：说明若该成员仅通过本组获得某些应用访问，移除后会失去这些访问。
  - 移除直配账户/组：说明不会移除组继承的访问（如果存在）。

### 前端：API

新增 `web/src/pages/admin/api/access.ts`：

```ts
listAccessApps(after?: number, signal?: AbortSignal, q?: string)
getAccessApp(id: number, signal?: AbortSignal)
listAccessAppMembers(id: number, after?: number, signal?: AbortSignal, q?: string)
listAccessGroups(after?: string, signal?: AbortSignal, q?: string)
getAccessGroup(id: string, signal?: AbortSignal)
listAccessGroupMembers(id: string, after?: number, signal?: AbortSignal, q?: string)
listAccessGroupApps(id: string, after?: number, signal?: AbortSignal, q?: string)
listAccessAccounts(after?: number, signal?: AbortSignal, q?: string, enabled?: boolean)
getAccessAccount(id: number, signal?: AbortSignal)
listAccessAccountApps(id: number, after?: number, signal?: AbortSignal, q?: string)
batchAssignments(body: AccessBatchRequest, key: string)
batchGroupMembers(groupId: string, body: GroupMembersBatchRequest, key: string)
batchTestUsers(appId: number, environmentId: string, body: TestUsersBatchRequest, key: string)
```

所有写函数带 `Idempotency-Key` 请求头；错误使用 `errorPresentation: 'local'`。

### 前端：路由与导航

- 新增路由：
  - `/admin/access` → 重定向 `/admin/access/apps`
  - `/admin/access/apps/:id?`，name `admin-access-apps`
  - `/admin/access/groups/:id?`，name `admin-access-groups`
  - `/admin/access/accounts/:id?`，name `admin-access-accounts`
- 三个路由共用 `access.vue`，`meta.qualification = 'administrator'`，标题统一“访问授权”；不设置 `tabIdentity`，让三视角复用一个工作区标签。
- `/admin/groups` 改为重定向 `/admin/access/groups`，保留 name `admin-groups` 以兼容旧链接与 `/roles` 重定向。
- 导航 `navigation.ts` 删除 `admin-groups`，新增：
  ```ts
  { name: 'admin-access-apps', title: '访问授权', icon: Network, children: ['admin-access-groups', 'admin-access-accounts'] }
  ```
- 工作台 `dashboard-home.vue` 更新描述，移除 `admin-groups`，新增 `admin-access-apps`。
- 应用详情 `app-detail.vue`：
  - 管理员保留只读摘要卡片：直配账户数、直配组数、生效账户数、开发测试账户数，以及“在访问授权中心管理”链接。
  - 删除该页的授权表单、测试账户表单、`getAssignments`/`setAssignment`/`setTestUser` 调用，避免两套编辑界面。
  - 开发者视图保持现状（不显示授权写操作）。

## 模块交互

### 读取流程

1. 页面根据路由选择 `AccessDirectoryService` 方法，携带中心 Cookie。
2. 服务层校验分页参数，读取当前操作者并授权对应读取操作。
3. 调用 `tx.access_read(AccessQuery)`；SQL 直接返回计数、分页项和来源。
4. 页面渲染列表/详情；选中项来自路径参数，切换视角只改变路由。

### 批量写入流程

1. 前端从详情/列表取得应用或用户组的当前版本，构造批量请求。
2. `AccessBatchService::mutate` 规范化请求并计算哈希；同一幂等键重复提交直接返回原回执。
3. 事务内加载计划并加锁；重新读取依赖，比较版本；任一冲突整批拒绝。
4. 按实际变化写入；每个应用/用户组每次批量只递增一次版本。
5. 重算受影响用户的访问代际，撤销失效会话，保存回执与审计。
6. 前端刷新详情和列表；计数、来源、成员/应用列表以服务端结果为准。

## 文件组织

```text
yufu/src/
├── domain/identity/
│   ├── access_directory.rs          — 读模型 DTO、AccessQuery、AccessResult
│   ├── operation.rs                 — 新增三项批量操作
│   └── mod.rs                       — 导出新模块
├── service/identity/
│   ├── access_directory.rs          — AccessDirectoryService
│   ├── access_batch.rs              — AccessBatchService / Plan / Unit
│   ├── repository.rs                — IdentityTransaction::access_read
│   ├── repository_pg.rs             — 转发 access_read
│   ├── repository_access_directory.rs — 读 SQL
│   ├── repository_admission.rs      — SetAssignments / SetTestUsers 写入
│   ├── repository_account.rs        — SetGroupMembers 写入
│   └── mod.rs                       — 导出新服务
├── route/
│   ├── access_directory.rs          — 读接口 + 批量写接口
│   ├── identity_browser.rs          — merge 新路由
│   └── mod.rs                       — 模块声明
├── migration/
│   ├── m20261129_000001_access_assignment_user_index.rs
│   └── mod.rs                       — 注册新迁移
└── seed/
    ├── m20261129_000002_access_batch_operations.rs
    └── mod.rs                       — 注册新种子

tests/yufu/routes/
├── identity_access_directory.rs     — 读模型/分页/来源/授权
├── identity_access_batch.rs         — 批量原子性/幂等/冲突/上限
└── mod.rs                           — 注册测试模块

web/src/
├── pages/admin/views/access.vue
├── pages/admin/components/access/
│   ├── access-apps-view.vue
│   ├── access-groups-view.vue
│   ├── access-accounts-view.vue
│   ├── access-target-picker.vue
│   └── access-source-badges.vue
├── pages/admin/api/access.ts
├── pages/admin/api/access-type.ts
├── pages/developer/views/app-detail.vue
├── pages/dashboard/views/dashboard-home.vue
├── router/routes.ts
└── router/navigation.ts

web/tests/
├── unit/access-directory.test.ts    — 新页面/批量调用
├── unit/admin-console.test.ts       — 替换旧用户组用例
├── unit/legacy-routes.test.ts       — 新重定向
└── e2e/enterprise-sso-production-governance.ts — 更新 assignGroup 选择器
```

## 技术决策

| 决策点 | 选择 | 理由 |
|---|---|---|
| 读模型归属 | 新增 `AccessDirectoryService`，不复用 `ConsoleService` | 个人/管理控制台 DTO 与访问目录 DTO 语义不同；单独聚合读模型避免 console 结果枚举继续膨胀 |
| 写模型归属 | 新增 `AccessBatchService`，不扩展 `AssignmentService` 的单目标事务 | 批量事务需要多应用、多目标、每项版本；独立单元便于隔离回归风险，现有单目标接口保持不动 |
| 批量版本 | 每个 `AssignmentChange` 自带 `expected_revision` | 支持从组/账户视角一次操作多个应用，同时保留并发冲突检测 |
| 批量原子性 | 同一事务、同一操作回执、同一条批次审计 | 满足“全部生效或全部不生效”，避免部分成功 |
| 用户组管理位置 | 并入 `/admin/access/groups`，旧 `/admin/groups` 重定向 | 一个管理面，避免两套组 CRUD；组只用于访问汇总，语义一致 |
| 应用详情授权区 | 改为只读摘要 + 跳转 | 单一可编辑入口，减少“不知道去哪里改”的困惑 |
| 读查询组织 | 闭集合 `AccessQuery` + 单个 `access_read` | 避免 `IdentityRepository` 逐项膨胀；与现有 `ConsoleQuery` 模式一致 |
| 来源展示 | 复用 `AccessSource` | 与个人“可访问应用”来源一致，减少重复模型 |
| 大组读取 | 列表/详情/成员/应用全部分页，不再嵌入全量 | 解决 >1000 成员/应用时整页失败；搜索与分页作为默认 |
| 大组写入 | 组成员批量只加载受影响用户；组对应用授权仍受现有 1000 成员代际重算上限约束 | 成员增删可在大组上工作；组对应用授权涉及为全部成员重算代际，沿用现有容量保护并在界面明确提示 |
| 批量上限 | 50 项/次；影响对上限 10,000 | 控制 16KB 请求体与事务耗时；超出时前端提示分批 |
| 兼容策略 | 保留现有单目标接口与 `/admin/groups` CRUD | 不破坏现有调用方、测试与回滚路径；新 UI 只使用新读接口和批量写接口 |
| 迁移 | 新增部分索引与操作种子 | 账户视角需要按 `user_id` 查直配；新批量路由需要独立权限登记并继承旧授权 |

## Spec 覆盖

| Spec | 实现位置 |
|---|---|
| F1 统一入口与三视角 | `access.vue`、三条 `/admin/access/*` 路由、导航与旧路由重定向 |
| F2 按应用视角 | `AccessAppsView`、`AccessDirectoryService::{apps,app,app_members}`、`AccessBatchService::SetAssignments/SetTestUsers` |
| F3 按用户组视角 | `AccessGroupsView`、`AccessGroup*` DTO、组 CRUD（沿用现有接口）、`SetGroupMembers` |
| F4 按账户视角 | `AccessAccountsView`、`AccessAccount*` DTO、`AccountApps` 查询、`SetAssignments` |
| F5 批量变更语义 | `AccessBatchService` 的事务、锁定、版本重检、幂等回执、批次审计、上限校验 |
| F6 生效访问与来源 | `AccessSource`、生效成员/应用 SQL 聚合、服务端计数 |
| F7 规模与性能 | 全部分页、聚合计数、`identity_assignment_user` 索引、轻量组成员批量计划 |
| F8 权限与审计 | `ApplicationRead/GroupRead/AccountRead` + 三项批量操作、seed migration、批次审计 |
| F9 既有界面迁移 | 应用详情只读摘要、`/admin/groups` 重定向、导航与工作台入口更新 |
| N4 可访问性 | 复用现有 `Ui*` 表单/按钮/对话框；多选列表与来源徽章补充可读标签和键盘焦点 |

## 边界与风险

- **组对应用授权的 1000 成员上限**：现有访问代际重算按 `(environment,user)` 执行；组人数超过现有上限时，授予/移除该组对应用的访问会返回明确的容量错误。读、搜索、分页和组成员批量增删不受影响。若后续出现真实超大组授权场景，再评估集合式代际重算。
- **批量冲突**：前端在冲突时保留已选内容并提示重新加载；不自动重试，避免把用户意图套用到新版本。
- **批量负载**：50 项上限与 16KB body limit 兼容；如果后续调高上限，需要同步调整路由 body limit。
- **旧 E2E 选择器**：生产治理 E2E 目前从应用详情直接分配用户组，需要改为访问授权中心的新选择器；单元测试中的 `groups.vue` 用例迁移到新组视角。
- **权限种子**：新批量操作必须进入 `IdentityOperation::ALL` 与新的 seed migration，否则已有数据库不会产生 authority 行。测试需覆盖“已有管理员直接可用”和“无授权用户被拒绝”。
- **生效计数一致性**：计数与分页列表使用同一套 SQL 条件；测试必须覆盖直配 + 组继承重叠、停用账户、空组、无授权应用。

## 测试策略

- **后端读模型**：分页、搜索、计数、来源合并、直配+继承重叠、停用账户、管理员/非管理员。
- **后端批量写**：多目标授权、批量组成员、批量测试账户；原子回滚、幂等重放、版本冲突、无权限、批量上限、影响对上限。
- **前端单元**：三视角切换与路径、批量请求体（版本号正确）、组详情成员/应用分页、应用详情只读摘要。
- **前端 E2E**：更新 `assignGroup` 为访问授权中心路径；保留“建组 → 加成员 → 授权应用 → 账户中心可见 → 移除成员 → 直配兜底”的端到端场景。
- **迁移**：`upgrade_drill` 覆盖新迁移；新操作种子在已有数据库升级后可被管理员使用。
