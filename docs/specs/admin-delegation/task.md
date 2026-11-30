# 企业管理员委派与维护者协作引导 Tasks

## 文件清单

| 操作 | 文件 | 职责 |
| --- | --- | --- |
| 新建 | `yufu/src/migration/m20261130_000001_enterprise_administrator.rs` | 委派表 |
| 修改 | `yufu/src/migration/mod.rs` | 注册迁移 |
| 新建 | `yufu/src/seed/m20261130_000002_administrator_operations.rs` | 新操作 authority + 超管授权 |
| 修改 | `yufu/src/seed/mod.rs` | 注册 seed |
| 修改 | `yufu/src/domain/identity/operation.rs` | 新操作、`delegable()`、测试 |
| 修改 | `yufu/src/domain/identity/account.rs` | 管理员列表 DTO |
| 修改 | `yufu/src/service/identity/repository.rs` | 读取 trait、写入枚举 |
| 修改 | `yufu/src/service/identity/repository_account.rs` | 谓词、列表 SQL、写入 |
| 修改 | `yufu/src/service/identity/repository_pg.rs` | 授权 SQL、读取/写入分派 |
| 修改 | `yufu/src/service/identity/account.rs` | 挂载新服务模块 |
| 新建 | `yufu/src/service/identity/administrator_governance.rs` | 列表/授予/撤销 |
| 修改 | `yufu/src/route/enterprise_admin.rs` | 两个 HTTP 端点 |
| 新建 | `tests/yufu/routes/identity_administrator.rs` | 后端集成测试 |
| 修改 | `tests/yufu/routes/mod.rs` | 注册测试模块 |
| 修改 | `tests/yufu/routes/identity_actions.rs` | 更新旧 authority 授权用例 |
| 修改 | `web/src/pages/admin/api/type.ts` | 管理员类型 |
| 修改 | `web/src/pages/admin/api/index.ts` | 管理员 API client |
| 修改 | `web/src/router/routes.ts` | 管理员路由 |
| 修改 | `web/src/router/navigation.ts` | 条目级超管过滤 |
| 新建 | `web/src/pages/admin/views/administrators.vue` | 管理员面板 |
| 修改 | `web/src/components/ui/entity-picker/entity-picker.vue` | empty 插槽 |
| 修改 | `web/src/pages/developer/views/app-detail.vue` | 候选过滤与空状态 |
| 修改 | `web/tests/unit/entity-picker.test.ts` | empty 插槽测试 |
| 修改 | `web/tests/unit/identity-ui.test.ts` | 导航权限测试 |
| 修改 | `web/tests/e2e/enterprise-sso-production-governance.ts` | 改用新委派接口 |
| 修改 | `web/tests/e2e/enterprise-sso-enterprise-onboarding.spec.ts` | 改用新委派接口 |
| 修改 | `web/tests/e2e/enterprise-sso-developer-onboarding.spec.ts` | 候选空状态断言 |
| 修改 | `web/tests/e2e/enterprise-sso-webkit.mjs` | 同步 E2E 辅助逻辑 |
| 修改 | `docs/operations/enterprise-identity-upgrade.md` | 升级后重新委派说明 |

## T1: 建立委派表

**文件：** `yufu/src/migration/m20261130_000001_enterprise_administrator.rs`、`yufu/src/migration/mod.rs`
**依赖：** 无
**步骤：**
1. 新建 migration，`up` 创建 `identity_enterprise_administrator`：
   - `user_id INTEGER PRIMARY KEY REFERENCES "user"(id) ON DELETE CASCADE`
   - `granted_by INTEGER REFERENCES "user"(id) ON DELETE SET NULL`
   - `created_at TIMESTAMP NOT NULL`
2. `down` 删除该表。
3. 在 `mod.rs` 声明模块并追加到 migrations 列表，位置在账户/应用迁移之后、新 seed 之前。

**验证：** `cargo check -p yufu`（或项目对应命令）通过；启动测试 fixture 时迁移执行成功。

## T2: 注册管理员面板操作

**文件：** `yufu/src/seed/m20261130_000002_administrator_operations.rs`、`yufu/src/seed/mod.rs`
**依赖：** T3（操作枚举已存在）
**步骤：**
1. 新建 seed migration，遍历 `AdministratorRead`、`AdministratorChange`：
   - 若 authority 已存在则跳过；
   - 插入 `identity.uri:<method>:<path>` authority；
   - 给 `role.name = superadmin` 的角色插入 `authority_role`。
2. 注册到 `seed/mod.rs` 和主 migration 列表。
3. 不迁移/复制任何旧用户权限。

**验证：** 测试 fixture 启动后，`SELECT COUNT(*) FROM authority WHERE authority_uri IN ('/admin/administrators')` 大于 0。

## T3: 扩展操作枚举

**文件：** `yufu/src/domain/identity/operation.rs`
**依赖：** 无
**步骤：**
1. 增加 `AdministratorRead`（GET `/admin/administrators`）和 `AdministratorChange`（PATCH `/admin/administrators/{id}`）。
2. 加入 `ALL`、`registration()`、`legacy_registration()`（新操作 legacy 返回自身注册）。
3. 增加 `pub const fn delegable(self) -> bool`，穷尽分类：
   - `false`：全部 `SiteSettings*`、`AdministratorRead`、`AdministratorChange`。
   - `true`：其余全部。
4. 扩展单元测试：新操作注册唯一；管理员操作与站点设置不可委派。

**验证：** `cargo test -p yufu identity_operations_are_explicit_and_unique` 通过；新增 delegable 测试通过。

## T4: 收紧管理员谓词与操作授权

**文件：** `yufu/src/service/identity/repository_account.rs`、`yufu/src/service/identity/repository_pg.rs`
**依赖：** T1
**步骤：**
1. 重写 `ENTERPRISE_ADMINISTRATOR`：
   - 超级管理员角色，或 `identity_enterprise_administrator` 中存在该用户。
2. 重写 `authorize_identity_operation` SQL：
   - 仍要求操作 authority 行存在；
   - `NOT EXISTS (... user_authority.allow = false ...)` 显式拒绝优先；
   - 允许条件：超级管理员角色，或 `delegable` 且存在委派行。
3. Rust 调用处传入 `operation.delegable()`。

**验证：** 现有 `identity_actions` 中“未注册操作拒绝”“显式拒绝优先”用例仍通过；旧 `authority_role` 不再放行身份管理操作。

## T5: 定义 DTO 与 repository 契约

**文件：** `yufu/src/domain/identity/account.rs`、`yufu/src/service/identity/repository.rs`
**依赖：** T4
**步骤：**
1. 增加 `EnterpriseAdministratorSummary`、`EnterpriseAdministratorPage`，派生 `Serialize`。
2. `IdentityTransaction` 增加：
   ```rust
   async fn enterprise_administrators(
       &mut self, after: i32, limit: u32, search: Option<&str>,
   ) -> Result<Vec<EnterpriseAdministratorSummary>, IdentityError>;
   ```
3. `IdentityWrite` 增加 `SetEnterpriseAdministrator { user_id, present, expected_revision, actor_id }`。

**验证：** `cargo check -p yufu` 通过（此时实现缺失，T6 补齐）。

## T6: 实现委派表读写

**文件：** `yufu/src/service/identity/repository_account.rs`、`yufu/src/service/identity/repository_pg.rs`
**依赖：** T5
**步骤：**
1. 在 `repository_account.rs` 实现 `identity_enterprise_administrators`：
   - 参数 `after`、`limit+1`、搜索（ID 精确或用户名/昵称包含）；
   - 只返回超级管理员角色或有委派行的用户；
   - 返回 `source`（super/delegated）和 `identity_revision`。
2. 实现 `IdentityWrite::SetEnterpriseAdministrator`：
   - `UPDATE "user" SET identity_revision=identity_revision+1 WHERE id=$1 AND identity_revision=$2`，用 `one_row` 保证并发冲突；
   - `present=true` 插入委派行（`ON CONFLICT DO NOTHING`），`false` 删除；
   - 返回重新读取的 `AccountSnapshot`。
3. 在 `repository_pg.rs` 的写入分派中把新变体加入 account 分支；实现读取 trait 方法。

**验证：** 编写/运行 repository 单元或集成测试前先 `cargo check -p yufu` 通过。

## T7: 实现管理员治理服务

**文件：** `yufu/src/service/identity/administrator_governance.rs`、`yufu/src/service/identity/account.rs`
**依赖：** T6、T3
**步骤：**
1. 在 `account.rs` 挂载 `#[path = "administrator_governance.rs"] mod administrator;`。
2. 实现 `AccountService::list_administrators`：
   - 校验 after/limit/search；
   - `read_current_actor`；
   - 要求 `super_administrator`；
   - 校验 `AdministratorRead`；
   - 调用 repository 读取并构造分页，事务回滚。
3. 实现 `AccountService::set_administrator` 与 `AdministratorMutation` 单元：
   - 预检 actor 超管 + `AdministratorChange`；
   - 加载目标治理锁集，锁定后重新认证；
   - 重新校验超管、操作、revision 与锁集；
   - 超管目标：授予幂等无变化，撤销 `Forbidden`；
   - 授予必须启用；已委派幂等无变化；撤销非委派 `NotFound`；
   - `proposed.administrator = present` 后调用 `validate_account_change`；
   - 写入并读取最新 revision；仅变化时写 `account.administrator.change` 审计；
   - 返回 `AdministratorChangeResult`。
4. 不撤销会话、不改开发者资格、不重算应用访问。

**验证：** `cargo test -p yufu identity_administrator` 前先 `cargo check -p yufu` 通过。

## T8: 暴露管理端点

**文件：** `yufu/src/route/enterprise_admin.rs`
**依赖：** T7
**步骤：**
1. 增加 `GET /admin/administrators`，解析 `after`、`limit`、`q`，读取 SSO Cookie，调用列表服务。
2. 增加 `PATCH /admin/administrators/{id}`，解析 `present`、`expected_revision`，`verify_write` 后调用服务。
3. 响应使用 `no-store` 保护头；错误走 `AppError::identity`。

**验证：** `cargo check -p yufu` 通过；HTTP 集成测试在 T9 覆盖。

## T9: 后端测试

**文件：** `tests/yufu/routes/identity_administrator.rs`、`tests/yufu/routes/mod.rs`、`tests/yufu/routes/identity_actions.rs`
**依赖：** T8
**步骤：**
1. 新建测试模块并注册。
2. 覆盖：
   - 非超管读取/授予/撤销返回 403；
   - 超管授予启用账户后，该账户可读取 `/admin/apps` 和批准另一开发者的生产申请；
   - 被委派账户不能读取管理员面板；
   - 授予停用账户失败；
   - 撤销后下一次管理请求 403，开发者资格/成员关系保持不变；
   - 重复授予/撤销 `changed=false`；
   - 撤销活跃管理员直接配置应用负责人返回 `owner_required`，交接后可撤销；
   - 审计记录存在；
   - 超管不可撤销。
3. 更新 `identity_actions.rs`：原来通过 `user_authority.allow=true` 获得邀请权限的普通成员改为先委派管理员；保留“显式拒绝优先”“未注册操作拒绝”断言。

**验证：** `cargo test -p yufu identity_administrator -- --test-threads=1` 通过；相关 `identity_actions` 测试通过。

## T10: 前端 API、路由与导航

**文件：** `web/src/pages/admin/api/type.ts`、`web/src/pages/admin/api/index.ts`、`web/src/router/routes.ts`、`web/src/router/navigation.ts`
**依赖：** T8
**步骤：**
1. 类型：`EnterpriseAdministrator`、`AdministratorChange`。
2. API：`listAdministrators(after, signal, q)`、`setAdministrator(id, present, revision)`。
3. 路由：`/admin/administrators`，`qualification: 'super_administrator'`。
4. 导航：`NavigationItem.qualification`；`navigationFor` 过滤条目并移除空分组；「企业管理」新增「管理员」。

**验证：** `npm run typecheck`（或项目对应命令）通过；T12 的导航单测通过。

## T11: 管理员面板页面

**文件：** `web/src/pages/admin/views/administrators.vue`
**依赖：** T10
**步骤：**
1. 使用 `useCursorList` 加载列表，`useRouteFilters` 保存 `q`，输入防抖。
2. 桌面表格与移动卡片展示账户、来源、状态；超级管理员显示“内置 · 不可撤销”。
3. 授予对话框：
   - `EntityPicker` 搜索账户，过滤停用；
   - 选择后显示影响说明；
   - 调用 `setAdministrator(id, true, revision)`；
   - 成功刷新列表，`changed=false` 提示已是管理员。
4. 撤销：
   - `mutation.confirmRow` 破坏性确认；
   - 调用 `setAdministrator(id, false, revision)`；
   - 刷新列表并提示。
5. 写入错误用 `useRowMutation` 展示，保留 `owner_required`/`last_administrator` 文案。

**验证：** `npm run build` 或 `npm run typecheck` 通过；手动/单测渲染页面无报错。

## T12: EntityPicker 空状态插槽与测试

**文件：** `web/src/components/ui/entity-picker/entity-picker.vue`、`web/tests/unit/entity-picker.test.ts`
**依赖：** 无
**步骤：**
1. 无选项时优先渲染 `<slot name="empty" :query="query">`，默认回退到现有 `emptyText`。
2. 新增单测：传入 `empty` 插槽，搜索空结果时插槽收到当前 query 并渲染。

**验证：** `npm run test:unit -- entity-picker` 通过。

## T13: 应用详情候选引导

**文件：** `web/src/pages/developer/views/app-detail.vue`、`web/tests/e2e/enterprise-sso-developer-onboarding.spec.ts`
**依赖：** T12
**步骤：**
1. `loadCandidateOptions` 过滤当前负责人（`data.owner_user_id`）。
2. 为候选 `EntityPicker` 增加 `#empty` 插槽：
   - 有 query：显示“没有匹配的账户。”+ 简短可见性提示；
   - 无 query：显示候选条件和管理员路径 `企业管理 → 账户与邀请 → 合作方候选可见性`。
3. 文案不涉及具体账户是否存在。
4. E2E：在管理员授予候选可见性前，打开候选搜索并输入开发者 B 的用户名，断言出现候选条件/管理员路径文案；授权后刷新可搜到并添加维护者。

**验证：** 对应 Playwright 用例通过。

## T14: 更新 E2E 管理员创建

**文件：** `web/tests/e2e/enterprise-sso-production-governance.ts`、`web/tests/e2e/enterprise-sso-enterprise-onboarding.spec.ts`、`web/tests/e2e/enterprise-sso-webkit.mjs`
**依赖：** T8
**步骤：**
1. 用新端点替换 `user_authority_override` 批量授权：
   - 从 `/admin/accounts?q=<id>` 读取目标 revision；
   - `PATCH /admin/administrators/{id}`，`{ present: true, expected_revision }`。
2. 保留“开发者兼管理员不能自批”的现有场景：给开发者和审核者都授予委派管理员。
3. 删除不再使用的 authority 查询/类型。

**验证：** 目标 Playwright 用例通过（先跑单场景，再跑完整相关项目）。

## T15: 升级说明

**文件：** `docs/operations/enterprise-identity-upgrade.md`
**依赖：** T4
**步骤：**
1. 增加说明：升级后管理员资格只认超级管理员和委派表；旧角色/权限不再视为管理员。
2. 指导超级管理员在「企业开发者 → 管理员」面板重新委派原有管理员。

**验证：** 文档渲染检查，路径与页面名称一致。

## T16: 全量验证

**文件：** 无
**依赖：** T1–T15
**步骤：**
1. 后端：`cargo check -p yufu`、相关 `cargo test`。
2. 前端：`npm run typecheck`、`npm run test:unit`、`npm run build`。
3. 目标 E2E：管理员委派、生产审批、维护者候选空状态。
4. 记录实际命令输出作为证据。

**验证：** 见 `checklist.md`。
