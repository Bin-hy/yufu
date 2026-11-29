# 账户中心与工作台内容化 Plan

> 对应 Spec：`docs/specs/account-workbench-overview/spec.md`
> 状态：已批准并实施（2026-11-29）

## 架构概览

本次改动分为三部分：

- **个人概览读取**：新增 `AccountOverviewService`，返回访问计数、安全计数和最近 8 条个人安全活动。只使用当前中心会话，不接受任意 `user_id`。
- **开发者待办读取**：新增 `DeveloperOverviewService`，只统计当前用户作为维护者的应用，返回待审批、未激活、缺少生效配置、缺少内省凭据的计数；管理员工作台继续使用现有管理总览。
- **前端信息架构**：工作台重写为个人总览；账户中心新增默认“账户概览”，资料/密码页迁移到 `/account/profile`。各区块使用独立请求，互不阻塞。

```text
工作台 /dashboard
  ├─ GET /account/overview        → 访问计数、安全计数、最近活动
  ├─ GET /account/apps?limit=4    → 可访问应用快捷入口（复用现有访问判定）
  ├─ GET /developer/overview      → 开发者待办（仅开发者/管理员）
  └─ GET /admin/overview          → 管理员待办（仅管理员，复用现有）

账户中心 /account
  ├─ GET /account/overview
  └─ GET /account/identities      → 第三方身份平台名称（复用现有）
```

## 核心数据结构

### 后端 DTO

新增 `yufu/src/domain/identity/account_overview.rs`。

```rust
use crate::domain::identity::console::ConsoleAudit;

#[derive(Serialize)]
pub struct AccountAccessOverview {
    pub production: u64,
    pub development: u64,
}

#[derive(Serialize)]
pub struct AccountSecurityOverview {
    pub email_verified: bool,
    pub active_centers: u64,
    pub active_rp_sessions: u64,
    pub consents: u64,
    pub external_identities: u64,
}

#[derive(Serialize)]
pub struct AccountOverview {
    pub access: AccountAccessOverview,
    pub security: AccountSecurityOverview,
    pub recent_events: Vec<ConsoleAudit>,
}

#[derive(Serialize)]
pub struct DeveloperOverview {
    pub apps: u64,
    pub pending_approvals: u64,
    pub inactive_apps: u64,
    pub environments_without_active_config: u64,
    pub environments_without_reader: u64,
}
```

- `ConsoleAudit` 复用现有 DTO；字段和摘要白名单已存在。
- 个人活动动作白名单定义为常量：

```rust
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
```

### 前端类型

新增到 `web/src/pages/account/api/type.ts`：

```ts
export interface AccountAccessOverview {
    production: number
    development: number
}

export interface AccountSecurityOverview {
    email_verified: boolean
    active_centers: number
    active_rp_sessions: number
    consents: number
    external_identities: number
}

export interface PersonalActivity {
    id: string
    request_id: string
    action: string
    object_kind: string
    object_id: string
    happened_at: number
    result: 'success' | 'denied' | 'failure'
    reason_code: string | null
    change_summary: Record<string, unknown>
}

export interface AccountOverview {
    access: AccountAccessOverview
    security: AccountSecurityOverview
    recent_events: PersonalActivity[]
}

export interface DeveloperOverview {
    apps: number
    pending_approvals: number
    inactive_apps: number
    environments_without_active_config: number
    environments_without_reader: number
}
```

## 模块设计

### 后端：AccountOverviewService

**文件：** `yufu/src/service/identity/account_overview.rs`

**职责：** 读取当前账户的个人总览和开发者待办。

**接口：**

```rust
pub struct AccountOverviewService {
    repository: Arc<dyn IdentityRepository>,
    clock: Arc<dyn Clock>,
}

impl AccountOverviewService {
    pub async fn overview(
        &self,
        secret: &str,
        budget: &SecurityBudget,
    ) -> Result<AccountOverview, IdentityError>;

    pub async fn developer_overview(
        &self,
        secret: &str,
        budget: &SecurityBudget,
    ) -> Result<DeveloperOverview, IdentityError>;
}
```

**流程：**

1. `overview`：校验 opaque secret，读取当前 actor，调用 `tx.account_overview(actor.user_id, now_millis, 8)`，`finish_read`。
2. `developer_overview`：读取 actor；要求 `developer_enabled || administrator`，否则 Forbidden；调用 `tx.developer_overview(actor.user_id)`。
3. 不接受客户端传入的 `user_id`。

### 后端：Repository 查询

**文件：** `yufu/src/service/identity/repository_account_overview.rs`、`repository.rs`、`repository_pg.rs`

新增事务方法：

```rust
async fn account_overview(
    &mut self,
    user_id: i32,
    now_millis: u64,
    activity_limit: u32,
) -> Result<AccountOverview, IdentityError>;

async fn developer_overview(
    &mut self,
    user_id: i32,
) -> Result<DeveloperOverview, IdentityError>;
```

**安全计数 SQL：**

```sql
SELECT
  (SELECT COUNT(*) FROM identity_sso_session
   WHERE user_id=$1 AND revoked_at IS NULL AND expires_at>$2) AS active_centers,
  (SELECT COUNT(*) FROM identity_oidc_rp_session p
   JOIN identity_sso_session s ON s.id=p.sso_session_id
   WHERE s.user_id=$1 AND p.revoked_at IS NULL
     AND s.revoked_at IS NULL AND s.expires_at>$2) AS active_rp_sessions,
  (SELECT COUNT(*) FROM oauth_consent WHERE user_id=$1) AS consents,
  (SELECT COUNT(*) FROM identity_external_identity WHERE user_id=$1) AS external_identities,
  (SELECT email_verified_at IS NOT NULL FROM "user" WHERE id=$1) AS email_verified
```

**访问计数 SQL：**

```sql
WITH assigned AS (
  SELECT application_id FROM identity_app_assignment
  WHERE user_id=$1 AND target_kind='user'
  UNION
  SELECT x.application_id FROM identity_group_member gm
  JOIN identity_app_assignment x ON x.group_id=gm.group_id
  WHERE gm.user_id=$1 AND x.target_kind='group'
)
SELECT
  COUNT(DISTINCT a.id) FILTER (
    WHERE EXISTS (SELECT 1 FROM identity_app_environment e
      WHERE e.application_id=a.id AND e.kind='production'
        AND e.active_version_id IS NOT NULL)
  ) AS production,
  COUNT(DISTINCT a.id) FILTER (
    WHERE EXISTS (SELECT 1 FROM identity_app_environment e
      WHERE e.application_id=a.id AND e.kind='development'
        AND e.active_version_id IS NOT NULL)
  ) AS development
FROM application a
JOIN assigned x ON x.application_id=a.id
WHERE a.management_state='managed' AND a.lifecycle='active'
```

- 这是“已分配且存在生效配置”的计数，不重新实现准入判定。
- 快捷入口使用现有 `/account/apps` 读取能力。

**个人活动 SQL：**

```sql
SELECT id,request_id,actor_id,action,object_kind,object_id,
       happened_at,result,reason_code,change_summary
FROM identity_audit_event
WHERE actor_id=$1
  AND action IN (<PERSONAL_ACTIVITY_ACTIONS>)
ORDER BY happened_at DESC,id DESC
LIMIT $2
```

- 动作列表来自静态常量，不拼接用户输入。
- `happened_at` 转换为秒；`change_summary` 用现有 `validate_summary` 校验。
- 只返回当前 actor 的事件。

**开发者待办 SQL：**

```sql
WITH apps AS (
  SELECT a.id,a.lifecycle
  FROM application a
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
  (SELECT COUNT(*) FROM identity_app_environment e
   JOIN apps a ON a.id=e.application_id
   WHERE e.active_version_id IS NULL) AS environments_without_active_config,
  (SELECT COUNT(*) FROM identity_app_environment e
   JOIN apps a ON a.id=e.application_id
   JOIN identity_app_config_version v ON v.id=e.active_version_id
   WHERE e.active_version_id IS NOT NULL
     AND NOT EXISTS (
       SELECT 1 FROM identity_introspection_reader r
       WHERE r.environment_id=e.id AND r.enabled
         AND r.approved_audience = v.payload->>'access_audience'
     )) AS environments_without_reader
```

- 只统计当前用户作为维护者的应用。
- 管理员读取自己的维护应用，不默认统计全企业应用。
- 不返回应用配置正文或密钥。

### 后端：路由

**新文件：** `yufu/src/route/account_overview.rs`，由 `identity_browser.rs` merge。

```text
GET /account/overview
GET /developer/overview
```

- 使用 `IdentityRequest`、`browser::read_sso_cookie`、`ManagementResponse`/`response`。
- 复用令牌预算、请求 ID、错误响应。
- 不新增写接口。

### 前端：工作台重写

**文件：** `web/src/pages/dashboard/views/dashboard-home.vue`

**数据：**

```ts
const overview = useAsyncQuery({ key: 'account-overview', active, loader: getAccountOverview })
const quickApps = useAsyncQuery({ key: 'dashboard-apps', active, loader: loadQuickApps })
const developer = useAsyncQuery({
  key: 'developer-overview',
  active: () => context.active.value && !!user.centerSession?.developer_enabled,
  loader: getDeveloperOverview,
})
const admin = useAsyncQuery({
  key: 'admin-overview',
  active: () => context.active.value && !!user.centerSession?.administrator,
  loader: getOverview,
})
```

- `loadQuickApps` 并行读取生产/开发可访问应用各 4 条，合并后取 4 条，生产优先。
- 需要给 `getApplications` 增加 `limit` 参数。
- 每个 `useAsyncQuery` 独立渲染；区块错误只影响自己。

**区域：**

1. 身份头部：保留现有 hero 视觉，补充角色/人员类型/会话到期/验证状态。
2. 我的访问：`overview.access` 计数 + `quickApps` 卡片；空状态链接 `/account/apps`。
3. 安全状态：`overview.security` 计数；每项链接到 `/account/profile`、`/account/sessions`、`/account/consents`、`/account/identities`。
4. 近期活动：`overview.recent_events`，最多 8 条；动作标签映射 + `RelativeTime`；结果徽章；空状态。
5. 角色待办：
   - 开发者计数卡来自 `developer`；
   - 管理员计数卡来自 `admin`；
   - 普通成员不渲染。
6. 快捷入口：保留现有导航 shortcuts，放在总览之后。

**动作标签：**

新增 `web/src/lib/activity-labels.ts`：

```ts
export const activityLabels: Record<string, string> = {
  'session.login': '登录账户',
  'session.reauthenticate': '重新认证',
  'session.revoke': '退出中心会话',
  'session.rp_logout': '退出应用',
  'consent.grant': '同意资料授权',
  'consent.withdraw': '撤回资料授权',
  'account.profile.update': '更新账户资料',
  'account.password.change': '修改密码',
  'account.password.reset': '重置密码',
  'account.invitation.accept': '接受邀请',
  'external.bind': '绑定第三方身份',
  'external.unbind': '解绑第三方身份',
  'external.login': '第三方登录',
  'external.account_create': '创建第三方账户',
}
```

- 未知动作显示“安全操作”，不渲染原始 action。

### 前端：账户中心信息架构

**路由：**

- `/account` → name `account-overview`，组件 `account/views/overview.vue`。
- `/account/profile` → name `account-profile`，组件 `account/views/profile.vue`。
- `/profile` 重定向 `/account/profile`。
- 登录默认 `/account` 仍有效，现在落到账户概览。

**导航：**

- 账户中心分组新增“账户概览”，位于“账户资料”之前。
- “账户资料”仍指向 `account-profile`，路径变为 `/account/profile`。
- 工作台描述增加 `account-overview`，更新 `account-profile`。

### 前端：账户概览页

**新文件：** `web/src/pages/account/views/overview.vue`

**数据：**

- `getAccountOverview`；
- `getExternalIdentities`（已有 API）用于显示已绑定平台名称；
- 当前会话来自 `useUserStore`。

**区域：**

1. 身份摘要：显示名称、用户名、邮箱验证、人员类型、开发者/管理员资格、会话到期。
2. 安全状态：邮箱、第三方身份（平台名称+数量）、有效会话、资料授权；每项“去管理”。
3. 访问摘要：生产/开发已分配应用数；“查看可访问应用”。
4. 快捷操作：编辑资料、修改密码、管理会话、管理资料授权、管理第三方身份。
5. 区块独立错误/空状态；身份头部不依赖概览接口。

### 前端：资料页调整

**文件：** `web/src/pages/account/views/profile.vue`

- 页面标题改为“账户资料”，hint 说明资料与密码。
- 增加“返回账户概览”或面包屑链接（导航已提供账户概览）。
- 保留现有资料/密码功能与安全侧栏。

## 模块交互

### 工作台加载

1. 页面并行发起 account overview、quick apps；开发者/管理员额外发起对应待办。
2. `AccountOverviewService` 读取当前 actor，查询访问/安全计数与最近活动。
3. 各区块独立展示 loading/error/empty。
4. 用户点击快捷应用：有 launch 入口则打开 `/api/v1/account/apps/{environment_id}/launch`，否则跳到 `/account/apps`。
5. 用户点击待办：跳到开发者控制台或管理页。

### 账户概览加载

1. 读取 account overview 与第三方身份列表。
2. 身份头部使用当前会话。
3. 各摘要卡链接到账户子页；资料/密码仍由现有页面处理。

## 文件组织

```text
yufu/src/
├── domain/identity/
│   ├── account_overview.rs            — DTO、动作白名单
│   └── mod.rs                         — 导出
├── service/identity/
│   ├── account_overview.rs            — 个人/开发者概览服务
│   ├── repository_account_overview.rs — 聚合与活动 SQL
│   ├── repository.rs                  — 事务方法
│   ├── repository_pg.rs               — 转发
│   └── mod.rs                         — 导出
└── route/
    ├── account_overview.rs            — 两个 GET 路由
    ├── identity_browser.rs            — merge
    └── mod.rs                         — 模块声明

tests/yufu/routes/
├── identity_account_overview.rs       — 个人概览/活动
├── identity_developer_overview.rs     — 开发者待办
└── mod.rs

web/src/
├── pages/dashboard/views/dashboard-home.vue
├── pages/account/
│   ├── api/overview.ts
│   ├── api/type.ts
│   └── views/overview.vue
├── pages/account/views/profile.vue
├── lib/activity-labels.ts
├── router/routes.ts
├── router/navigation.ts
└── utils/time.ts（复用）

web/tests/unit/
├── account-overview.test.ts
├── dashboard-overview.test.ts
└── legacy-routes.test.ts
```

## 技术决策

| 决策点 | 选择 | 理由 |
|---|---|---|
| 个人概览服务 | 新增 `AccountOverviewService` | 个人读取不能依赖管理员 ConsoleService；DTO 与权限不同 |
| 活动查询 | 服务端固定动作白名单 | 避免把 token 刷新等高频协议事件塞进个人活动，也防止敏感摘要外泄 |
| 活动范围 | 只按 `actor_id=当前用户` | 不暴露他人事件；无需复杂对象关联 |
| 访问计数 | 只统计“已分配 + 存在生效配置” | 与“可访问应用”页面的准入判定分离，避免在总览重写复杂规则 |
| 快捷应用 | 复用 `/account/apps` | 现有访问判定、来源与 launch 入口已经完整 |
| 开发者待办 | 新增 `/developer/overview`，只统计维护应用 | 前端无法高效遍历所有 reader；服务端聚合更可靠 |
| 管理员待办 | 复用 `/admin/overview` | 现有计数和权限已完整 |
| 账户中心 IA | `/account` 概览 + `/account/profile` 资料 | 直接回应“账户中心太简单”，同时保留资料编辑 |
| 区块加载 | 每区块独立 `useAsyncQuery` | 单块失败不影响其他内容 |
| 时间展示 | 复用 `RelativeTime`/`formatRelative` | 现有组件已处理相对时间与完整时间提示 |

## Spec 覆盖

| Spec | 实现位置 |
|---|---|
| F1 工作台结构 | `dashboard-home.vue` 六个区块 |
| F2 账户中心 IA | 路由、导航、`account/views/overview.vue`、`profile.vue` |
| F3 账户概览 | `overview.vue` 身份/安全/访问/快捷操作 |
| F4 个人活动 | `AccountOverviewService`、动作白名单、`activity-labels.ts` |
| F5 角色待办 | `DeveloperOverviewService` + 现有 `/admin/overview` |
| F6 个人概览数据 | `/account/overview`、`/account/apps?limit=4` |
| F7 开发者待办 | `/developer/overview` |
| F8 区块独立加载 | 每个区块独立查询与局部错误 |
| F9 权限与隐私 | 当前会话、开发者/管理员门槛、摘要白名单 |

## 边界与风险

- **访问计数口径**：总览计数是“已分配且存在生效配置”，不包含审批中的生产配置；文案必须写“已分配”，不要写“可访问”，快捷入口才代表实际可访问。
- **缺少内省凭据判定**：只检查启用且 Audience 与当前生效配置一致的 reader；已停用或 Audience 不匹配的 reader 不计为可用。
- **活动缺失**：失败登录等没有 actor 的事件不会出现在个人活动；这是隐私与数据归属的自然结果。
- **管理员待办**：管理员工作台只显示管理总览；不会把全企业应用混入开发者待办。
- **路由迁移**：`/profile` 和旧账户资料链接需要重定向；现有 `account-profile` 名称保留，避免站内链接失效。
- **数据量**：活动限 8 条、快捷应用限 4 条；不要在总览加载全部历史或全部应用。

## 测试策略

- 后端：
  - 个人概览：访问/安全计数、邮箱验证、最近活动只含本人、动作白名单过滤、摘要安全。
  - 开发者待办：只统计维护应用、待审批/未激活/缺配置/缺 reader 计数。
  - 权限：无会话拒绝；普通成员调用开发者待办拒绝。
- 前端单元：
  - 工作台区块渲染、普通成员无待办、开发者/管理员待办显示。
  - 活动标签与相对时间、空状态/局部错误。
  - 账户概览与资料页路由重定向。
- 浏览器：
  - 普通成员登录 → 工作台总览 → 账户概览 → 资料页。
  - 开发者/管理员登录 → 对应待办可见。
