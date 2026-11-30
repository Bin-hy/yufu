# 企业管理员委派与维护者协作引导 Plan

## 架构概览

### 权限模型（clean cutover）

`administrator` 改为两条明确来源：

1. **内置超级管理员**：`role.name = superadmin`（部署初始化账户），不可撤销。
2. **委派管理员**：新表 `identity_enterprise_administrator` 中的记录，由超级管理员通过新面板授予/撤销。

旧 `authority_role` / `user_authority.allow` 不再授予身份管理操作；既有 `user_authority.allow = false` 显式拒绝继续优先，且未注册的操作仍然拒绝。原有非超管的“企业管理员”升级后需要由超管重新委派。

### 后端

- **Schema + Seed**：新增委派表；把“管理员面板”的两个操作注册成 authority，并只授予超级管理员角色。
- **Domain**：`IdentityOperation` 增加 `AdministratorRead` / `AdministratorChange`，并新增 `delegable()` 分类。
- **Service**：新增 `administrator_governance` 模块，负责管理员列表、授予、撤销；写入复用现有“锁 + 重读 + expected_revision”模式，并复用 `validate_account_change` 的最后管理员/负责人约束。
- **Repository**：把 `ENTERPRISE_ADMINISTRATOR` 改为“超级管理员或委派表”；操作授权改为“超管角色或委派管理员（仅可委派操作）”，保留显式拒绝优先；新增委派表读写与管理员列表查询。
- **Route**：`GET /admin/administrators`、`PATCH /admin/administrators/{id}`，沿用现有浏览器证据和审计模式；服务层再次强制超级管理员。

### 前端

- 新增 `/admin/administrators` 页面，侧栏「企业管理 → 管理员」仅超级管理员可见；路由守卫使用 `super_administrator`。
- 页面提供管理员列表、按名称/用户名/ID 搜索已有账户、授予、撤销；超级管理员行只读标记“内置”，委派管理员可撤销。
- 维护者协作引导不新增页面：给 `EntityPicker` 增加空状态插槽，应用详情根据“空候选”与“关键词无匹配”显示不同文案。

## 核心数据结构

### `identity_enterprise_administrator`（新表）

| 字段 | 类型 | 说明 |
| --- | --- | --- |
| `user_id` | `INTEGER PRIMARY KEY REFERENCES "user"(id) ON DELETE CASCADE` | 被委派账户；一行表示一个委派管理员 |
| `granted_by` | `INTEGER REFERENCES "user"(id) ON DELETE SET NULL` | 授予操作的超级管理员 |
| `created_at` | `TIMESTAMP NOT NULL` | 授予时间 |

不使用权限行复制，避免撤销时误删用户的其他角色/权限；委派表是委派管理员的唯一来源。

### `EnterpriseAdministratorSummary`

```rust
pub struct EnterpriseAdministratorSummary {
    pub user_id: i32,
    pub username: String,
    pub nickname: String,
    pub enabled: bool,
    pub source: String,   // "super" | "delegated"
    pub revision: u64,
}
```

### `EnterpriseAdministratorPage`

```rust
pub struct EnterpriseAdministratorPage {
    pub items: Vec<EnterpriseAdministratorSummary>,
    pub next: Option<i32>,
}
```

### `AdministratorChangeResult`

```rust
pub struct AdministratorChangeResult {
    pub user_id: i32,
    pub administrator: bool,
    pub super_administrator: bool,
    pub revision: u64,
    pub changed: bool,
}
```

### `IdentityOperation` 新增

```rust
AdministratorRead,    // GET  /admin/administrators
AdministratorChange,  // PATCH /admin/administrators/{id}
```

新增分类方法：

```rust
pub const fn delegable(self) -> bool
```

- `false`：全部 `SiteSettings*`、`AdministratorRead`、`AdministratorChange`。
- `true`：其余全部企业管理操作（账户、邀请、应用、审批、访问、组、审计、通知、迁移、第三方登录等）。

### `IdentityWrite` 新增

```rust
SetEnterpriseAdministrator {
    user_id: i32,
    present: bool,
    expected_revision: u64,
    actor_id: i32,
}
```

写入时先按 `expected_revision` 更新 `user.identity_revision`，再插入/删除委派行；返回更新后的 `AccountSnapshot`。

### HTTP

`GET /api/v1/admin/administrators?after=<user_id>&limit=<1..50>&q=<text>`

```json
{
  "items": [
    {"user_id": 1, "username": "admin", "nickname": "Admin", "enabled": true, "source": "super", "revision": 0},
    {"user_id": 7, "username": "ops", "nickname": "Ops", "enabled": true, "source": "delegated", "revision": 3}
  ],
  "next": null
}
```

`PATCH /api/v1/admin/administrators/{id}`

```json
{ "present": true, "expected_revision": 3 }
```

响应：

```json
{ "user_id": 7, "administrator": true, "super_administrator": false, "revision": 4, "changed": true }
```

## 模块设计

### Migration / Seed

**职责：** 建立委派表并注册新操作。

- 新 schema migration：创建 `identity_enterprise_administrator`。
- 新 seed migration：为 `AdministratorRead`、`AdministratorChange` 插入 authority，并授予超级管理员角色。
- 不修改历史 migration。

### Domain：`operation.rs`

**职责：** 声明新操作、路由注册和委派分类。

- 新操作加入 `IdentityOperation::ALL`、`registration()`、`legacy_registration()`。
- `delegable()` 使用穷尽 `match`，新增操作必须显式分类，避免默认放行。
- 单元测试：注册唯一、所有操作有分类、管理员操作与站点设置不可委派。

### Repository：权限谓词与操作授权

**职责：** 让委派管理员真正通过管理检查，同时保留显式拒绝。

- `ENTERPRISE_ADMINISTRATOR` 改为：
  - `EXISTS (role superadmin)` 或 `EXISTS (identity_enterprise_administrator WHERE user_id=u.id)`。
- `authorize_identity_operation` 改为：
  - 操作 authority 行必须存在；
  - `user_authority.allow = false` 显式拒绝优先；
  - 放行条件为超级管理员角色，或“操作可委派且存在委派行”。
- 新增 `enterprise_administrators(after, limit, search)` 读取；查询按 `user.id` 排序，`source` 由超级管理员角色或委派行计算。
- 新增 `IdentityWrite::SetEnterpriseAdministrator` 写入。

### Service：`administrator_governance.rs`

**职责：** 管理员列表、授予、撤销。

- `list_administrators(secret, after, limit, search)`：
  - 校验分页和搜索；
  - 读取当前中心会话；
  - 要求 `super_administrator`；
  - 校验 `AdministratorRead`；
  - 返回分页结果，读事务回滚。
- `set_administrator(evidence, user_id, present, expected_revision, request_id)`：
  - 预检当前会话与超级管理员身份；
  - 加载目标 `account_governance` 锁集，锁定后重新认证；
  - 重新校验超级管理员、`AdministratorChange`、revision 与锁集；
  - 目标为超级管理员时：授予为幂等无变化，撤销返回 `Forbidden`；
  - 授予目标必须启用；已委派则幂等无变化；
  - 撤销非委派账户返回 `NotFound`；
  - 用 `proposed.administrator = present` 调用 `validate_account_change`；
  - 写入 `SetEnterpriseAdministrator`；
  - 仅实际变化时写审计 `account.administrator.change`。
- 结果返回最新的资格和 revision；不撤销账户会话、不删除开发者资格、不改变应用成员关系。

### Route：`enterprise_admin.rs`

**职责：** 暴露两个管理端点。

- `GET /admin/administrators`：从 Cookie 读取中心会话 secret，调用列表服务。
- `PATCH /admin/administrators/{id}`：走现有 `verify_write` 浏览器证据，调用授予/撤销服务。
- 与现有邀请/账户端点共用 `enterprise_admin` 路由，不新增顶层模块。

### Frontend：路由与导航

**职责：** 仅超级管理员可见入口。

- `routes.ts` 增加 `/admin/administrators`，`qualification: 'super_administrator'`。
- `navigation.ts` 的 `NavigationItem` 增加可选 `qualification`；`navigationFor` 在过滤分组后继续过滤条目，空分组移除。
- 「企业管理」新增「管理员」条目，条目级限定超级管理员。

### Frontend：`administrators.vue`

**职责：** 管理员列表与授予/撤销。

- 使用 `useCursorList` 加载管理员，`useRouteFilters` 保存搜索词。
- 表格/移动卡片展示账户、来源、启用状态；超级管理员行显示“内置 · 不可撤销”。
- 「授予管理员」对话框：
  - 用 `EntityPicker` 搜索现有账户，前端过滤停用账户；
  - 选择后显示“不会授予开发者资格或应用访问”；
  - 调用 `setAdministrator(id, true, revision)`；
  - 成功后刷新列表；`changed=false` 时提示已是管理员。
- 「撤销管理员」：
  - 使用 `mutation.confirmRow` 弹出破坏性确认；
  - 调用 `setAdministrator(id, false, revision)`；
  - 刷新列表并提示。
- 错误沿用现有 `useRowMutation` 和错误码映射（`owner_required`、`last_administrator`、`forbidden`）。
- API client/type 增加 `listAdministrators`、`setAdministrator`、`EnterpriseAdministrator`、`AdministratorChange`。

### Frontend：`EntityPicker` 空状态插槽

**职责：** 让应用详情解释候选为空的原因。

- `entity-picker.vue` 在无选项时优先渲染 `empty` 插槽，作用域暴露 `{ query }`；未提供插槽时保留现有 `emptyText`。
- 不改变搜索、键盘、选择行为。

### Frontend：`app-detail.vue` 候选引导

**职责：** 区分“没有可协作候选”和“关键词无匹配”。

- `loadCandidateOptions` 过滤掉当前负责人（无论开发者还是管理员入口），避免不可选的本人占据列表。
- 使用 `#empty` 插槽：
  - 输入非空且无结果：显示“没有匹配的账户。”并补充“候选需管理员授予可见性”。
  - 输入为空且无结果：显示“暂无可协作候选。对方需已启用并获开发者资格，且管理员已在 企业管理 → 账户与邀请 → 合作方候选可见性 中授权；授权后刷新本页再搜索。”
- 不根据输入判断某个账户是否存在。

## 模块交互

### 授予管理员

1. 超级管理员在 `/admin/administrators` 选择账户。
2. 前端 `PATCH /admin/administrators/{id}`，携带 `present=true` 与账户 revision。
3. 服务读取中心会话 → 要求超管 → 锁定目标治理锁集 → 重新认证 → 校验 revision。
4. 目标启用且不是超管/已委派 → 校验负责人约束 → 插入委派行并递增 revision → 审计。
5. 目标刷新页面：`/account/session` 重新计算 `administrator=true`，侧栏出现企业管理；下一次管理请求通过委派放行。

### 撤销管理员

1. 面板调用 `PATCH`，`present=false`。
2. 服务校验目标为委派管理员且不是超管；用 `validate_account_change` 检查最后管理员和活跃管理员直接配置应用负责人。
3. 删除委派行并递增 revision → 审计。
4. 目标已打开页面下一次请求被拒绝；刷新后管理入口消失。开发者资格、成员关系、账号状态不变。

### 维护者候选引导

1. 负责人打开应用详情，候选加载器过滤本人。
2. 输入关键词后没有可见候选：`EntityPicker` 渲染 `empty` 插槽文案。
3. 管理员在「账户与邀请 → 合作方候选可见性」授权后，负责人刷新页面再搜索即可选中。

## 文件组织

```
yufu/src/
├── migration/
│   ├── m20261130_000001_enterprise_administrator.rs   — 委派表
│   └── mod.rs                                          — 注册迁移
├── seed/
│   ├── m20261130_000002_administrator_operations.rs   — 新操作 authority + 超管授权
│   └── mod.rs
├── domain/identity/
│   ├── account.rs                                      — 管理员列表 DTO
│   └── operation.rs                                    — 新操作 + delegable
├── service/identity/
│   ├── account.rs                                      — 挂载 administrator_governance
│   ├── administrator_governance.rs                     — 列表/授予/撤销
│   ├── repository.rs                                   — trait/read/write 枚举
│   ├── repository_account.rs                           — 谓词、写入、列表 SQL
│   └── repository_pg.rs                                — 操作授权 SQL、写入分派、读取实现
└── route/
    └── enterprise_admin.rs                             — 两个 HTTP 端点

web/src/
├── router/routes.ts                                    — /admin/administrators
├── router/navigation.ts                                — 条目级超管过滤
├── pages/admin/views/administrators.vue                — 管理员面板
├── pages/admin/api/index.ts                            — API client
├── pages/admin/api/type.ts                             — 类型
├── components/ui/entity-picker/entity-picker.vue       — empty 插槽
└── pages/developer/views/app-detail.vue                — 候选过滤与空状态

tests/yufu/routes/
├── identity_administrator.rs                           — 权限、授予、撤销、负责人约束
├── identity_actions.rs                                 — 更新旧 authority 授权用例
└── mod.rs

web/tests/
├── e2e/enterprise-sso-production-governance.ts         — 改用新委派接口
├── e2e/enterprise-sso-developer-onboarding.spec.ts     — 候选空状态断言
├── e2e/enterprise-sso-enterprise-onboarding.spec.ts    — 改用新委派接口
├── e2e/enterprise-sso-webkit.mjs                       — 同步辅助逻辑
└── unit/entity-picker.test.ts                          — empty 插槽测试
```

## 技术决策

| 决策点 | 选择 | 理由 |
| --- | --- | --- |
| 旧管理员来源 | 清掉旧来源，只认超管 + 委派表 | 用户明确选择 clean cutover；避免只拥有部分权限的旧账户被误升级为完整管理员 |
| 委派存储 | 独立表，不复制权限行 | 撤销可精确删除，不破坏用户其他角色/权限；列表来源清晰 |
| 操作授权 | 超管角色或委派表，显式 deny 优先 | 保留“未注册操作拒绝”“显式拒绝优先”的现有安全不变量 |
| 超级管理员 | 角色内置，不可撤销 | 防止把系统锁死；面板只管理委派管理员 |
| 并发控制 | 复用 `expected_revision` + 锁后重读 | 与应用/账户现有写入一致，重复提交可解释 |
| 幂等 | 已授予/已撤销返回 `changed=false` | 重复点击不产生重复审计或错误 |
| 撤销约束 | 复用 `validate_account_change` | 自动覆盖最后管理员与管理员直接配置应用负责人 |
| 候选空状态 | `EntityPicker` 新增 `empty` 插槽 | 不复制选择器逻辑；应用详情可区分两种空状态 |
| 候选列表 | 过滤当前负责人 | 负责人本来就不能被选为维护者/新负责人，过滤后空状态才可达 |
| 旧 authority 测试 | 更新为委派管理员 | clean cutover 后旧 allow 授权不再生效，测试需验证新模型 |
