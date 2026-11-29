# 账户中心与工作台内容化 Tasks

> 对应 Plan：`docs/specs/account-workbench-overview/plan.md`
> 状态：已完成（2026-11-29）

## 文件清单

| 操作 | 文件 | 职责 |
|---|---|---|
| 新建 | `yufu/src/domain/identity/account_overview.rs` | 个人/开发者概览 DTO、活动动作白名单 |
| 新建 | `yufu/src/service/identity/account_overview.rs` | 个人概览与开发者待办服务 |
| 新建 | `yufu/src/service/identity/repository_account_overview.rs` | 聚合计数与个人活动 SQL |
| 新建 | `yufu/src/route/account_overview.rs` | `/account/overview`、`/developer/overview` |
| 新建 | `tests/yufu/routes/identity_account_overview.rs` | 个人概览/活动测试 |
| 新建 | `tests/yufu/routes/identity_developer_overview.rs` | 开发者待办测试 |
| 新建 | `web/src/pages/account/views/overview.vue` | 账户概览页 |
| 新建 | `web/src/pages/account/api/overview.ts` | 个人/开发者概览 API |
| 新建 | `web/src/lib/activity-labels.ts` | 活动动作标签 |
| 新建 | `web/tests/unit/account-overview.test.ts` | 账户概览/路由测试 |
| 新建 | `web/tests/unit/dashboard-overview.test.ts` | 工作台区块测试 |
| 修改 | `yufu/src/domain/identity/mod.rs`、`service/identity/mod.rs`、`route/mod.rs` | 模块导出 |
| 修改 | `yufu/src/service/identity/repository.rs`、`repository_pg.rs` | 事务方法 |
| 修改 | `yufu/src/route/identity_browser.rs` | merge 新路由 |
| 修改 | `tests/yufu/routes/mod.rs` | 注册测试 |
| 修改 | `web/src/pages/account/api/type.ts`、`api/index.ts` | 概览类型、`getApplications` limit |
| 修改 | `web/src/pages/dashboard/views/dashboard-home.vue` | 工作台总览 |
| 修改 | `web/src/pages/account/views/profile.vue` | 标题/返回概览 |
| 修改 | `web/src/router/routes.ts`、`navigation.ts` | 账户概览、资料子页、重定向 |
| 修改 | `web/tests/unit/legacy-routes.test.ts` | `/profile` 重定向 |
| 修改 | 现有工作台/账户相关测试 | 路由/区块断言 |

## 阶段 A：后端

## T1：定义概览 DTO 与活动白名单

**文件：** `yufu/src/domain/identity/account_overview.rs`、`domain/identity/mod.rs`
**依赖：** 无
**步骤：**
1. 定义 `AccountAccessOverview`、`AccountSecurityOverview`、`AccountOverview`、`DeveloperOverview`。
2. 复用 `ConsoleAudit` 作为个人活动 DTO。
3. 定义 `PERSONAL_ACTIVITY_ACTIONS` 常量，包含登录、会话、同意、资料/密码、邀请、第三方身份动作。
4. 导出模块。

**验证：** `cargo check -p yufu-root` 通过。

## T2：实现个人概览与活动查询

**文件：** `yufu/src/service/identity/repository.rs`、`repository_pg.rs`、`repository_account_overview.rs`
**依赖：** T1
**步骤：**
1. `IdentityTransaction` 增加 `account_overview(user_id, now_millis, activity_limit)`。
2. 查询安全计数：有效中心会话、有效应用会话、同意、第三方身份、邮箱验证。
3. 查询访问计数：直配与组继承的去重应用，分别统计存在生效生产/开发配置的应用。
4. 查询个人活动：`actor_id=$1`，动作白名单，按时间倒序，limit 8；摘要用现有白名单校验。
5. 所有时间转 epoch 秒；不返回他人事件或秘密。

**验证：** `cargo check -p yufu-root` 通过。

## T3：实现开发者待办查询

**文件：** `yufu/src/service/identity/repository.rs`、`repository_pg.rs`、`repository_account_overview.rs`
**依赖：** T1
**步骤：**
1. `IdentityTransaction` 增加 `developer_overview(user_id)`。
2. 用“当前用户是维护者”的应用集合统计：应用总数、待审批、停用应用、缺生效配置环境。
3. 统计有生效配置但没有启用且 Audience 匹配的 reader 的环境数。
4. 不返回配置正文、密钥或非维护应用。

**验证：** `cargo check -p yufu-root` 通过。

## T4：实现 AccountOverviewService

**文件：** `yufu/src/service/identity/account_overview.rs`、`service/identity/mod.rs`
**依赖：** T2、T3
**步骤：**
1. `overview(secret, budget)`：校验 opaque secret，读取 actor，传 `user_id` 与当前毫秒，limit 8。
2. `developer_overview(secret, budget)`：读取 actor，要求 `developer_enabled || administrator`。
3. 使用 `finish_read` 提交；不接受客户端传入 user_id。
4. 在 `service/identity/mod.rs` 导出。

**验证：** `cargo check -p yufu-root` 通过。

## T5：接入概览路由

**文件：** `yufu/src/route/account_overview.rs`、`route/mod.rs`、`route/identity_browser.rs`
**依赖：** T4
**步骤：**
1. `GET /account/overview` 读取 SSO Cookie，调用 `overview`。
2. `GET /developer/overview` 读取 SSO Cookie，调用 `developer_overview`。
3. 使用 `ManagementResponse`/`response`，沿用请求 ID 与预算。
4. 在 `identity_browser.rs` merge。

**验证：** `cargo check -p yufu-root` 通过。

## T6：个人概览/活动测试

**文件：** `tests/yufu/routes/identity_account_overview.rs`、`mod.rs`
**依赖：** T5
**步骤：**
1. 造用户、直配/组继承应用、会话、同意。
2. 断言生产/开发访问计数、安全计数、邮箱验证。
3. 执行登录/资料修改/会话撤销等动作，断言最近活动只含本人、动作在允许集合、摘要无敏感字段。
4. 断言 token 刷新等动作不进入个人活动。
5. 无会话请求返回 401。

**验证：** `cargo test -p yufu-root --test mod identity_account_overview -- --test-threads=1` 通过。

## T7：开发者待办测试

**文件：** `tests/yufu/routes/identity_developer_overview.rs`、`mod.rs`
**依赖：** T5
**步骤：**
1. 造维护应用：待审批、停用、缺生效配置、有生效配置但无 reader。
2. 断言各项计数准确，且只统计当前用户的维护应用。
3. 普通成员调用返回 403；管理员可以读取自己的维护应用。

**验证：** `cargo test -p yufu-root --test mod identity_developer_overview -- --test-threads=1` 通过。

## 阶段 B：前端数据

## T8：概览 API 与类型

**文件：** `web/src/pages/account/api/overview.ts`、`api/type.ts`、`api/index.ts`
**依赖：** T5
**步骤：**
1. 定义 `AccountOverview`、`PersonalActivity`、`DeveloperOverview` 类型。
2. 实现 `getAccountOverview`、`getDeveloperOverview`，使用 `identityRequest` 与局部错误。
3. `getApplications` 增加 `limit` 参数，默认 25；工作台传 4。
4. 保持现有调用方兼容。

**验证：** `pnpm --filter @yufu/web check` 通过。

## T9：活动标签映射

**文件：** `web/src/lib/activity-labels.ts`
**依赖：** 无
**步骤：**
1. 为白名单动作提供中文标签。
2. 未知动作返回“安全操作”，不渲染原始 action。
3. 提供结果标签/徽章映射（成功/拒绝/失败）。

**验证：** `pnpm --filter @yufu/web check` 通过。

## 阶段 C：工作台

## T10：工作台数据编排

**文件：** `web/src/pages/dashboard/views/dashboard-home.vue`
**依赖：** T8
**步骤：**
1. 并行创建 account overview、quick apps、developer overview、admin overview 查询。
2. quick apps 并行读取生产/开发各 4 条，合并取 4 条，生产优先。
3. developer 查询仅在 `developer_enabled` 时启用；admin 查询仅在 `administrator` 时启用。
4. 每个查询独立错误/重试。

**验证：** `pnpm --filter @yufu/web check` 通过。

## T11：身份头部与我的访问

**文件：** `web/src/pages/dashboard/views/dashboard-home.vue`
**依赖：** T10
**步骤：**
1. 保留身份 hero，显示角色、人员类型、会话到期、验证状态。
2. 展示已分配生产/开发应用计数。
3. 展示最多 4 个快捷应用；有 launch 入口则打开 launch，否则跳转 `/account/apps`。
4. 空状态链接到可访问应用。

**验证：** `pnpm --filter @yufu/web check` 通过；T18 覆盖空状态。

## T12：安全状态与近期活动

**文件：** `web/src/pages/dashboard/views/dashboard-home.vue`
**依赖：** T10、T9
**步骤：**
1. 显示邮箱、第三方身份、有效会话、资料授权计数，并链接到账户子页。
2. 显示最近活动列表（最多 8 条），使用动作标签、结果徽章、`RelativeTime`。
3. 空活动显示说明；错误只影响该区块。

**验证：** `pnpm --filter @yufu/web check` 通过；T18 覆盖活动渲染。

## T13：角色待办

**文件：** `web/src/pages/dashboard/views/dashboard-home.vue`
**依赖：** T10
**步骤：**
1. 开发者待办：待审批、停用应用、缺生效配置、缺内省凭据；链接开发者控制台。
2. 管理员待办：待审批、失败/待重试投递、待纳管、近 24h 异常审计；链接管理页。
3. 普通成员不渲染；同时具备两种资格时分别显示。
4. 数量为 0 显示“暂无待办”。

**验证：** `pnpm --filter @yufu/web check` 通过；T18 覆盖角色显示。

## T14：快捷入口与布局

**文件：** `web/src/pages/dashboard/views/dashboard-home.vue`
**依赖：** T11、T12、T13
**步骤：**
1. 保留导航 shortcuts，放在总览之后。
2. 桌面多列、窄屏单列；不出现横向滚动。
3. 所有区块有空/错/加载状态。

**验证：** `pnpm --filter @yufu/web check` 通过；T21 浏览器验收。

## 阶段 D：账户中心

## T15：路由、导航与资料页迁移

**文件：** `web/src/router/routes.ts`、`navigation.ts`、`web/src/pages/account/views/profile.vue`
**依赖：** 无
**步骤：**
1. `/account` 改为 `account-overview`，组件 `overview.vue`。
2. `/account/profile` 使用现有资料页，name 保留 `account-profile`。
3. `/profile` 重定向 `/account/profile`；登录默认仍 `/account`。
4. 导航新增“账户概览”，位于“账户资料”之前。
5. 资料页标题改为“账户资料”。

**验证：** `pnpm --filter @yufu/web check` 通过；T19 覆盖重定向。

## T16：账户概览页

**文件：** `web/src/pages/account/views/overview.vue`
**依赖：** T8、T15
**步骤：**
1. 身份摘要：显示名称、用户名、邮箱验证、人员类型、资格、会话到期。
2. 安全状态：邮箱、第三方身份（平台名称+数量）、有效会话、资料授权；每项“去管理”。
3. 访问摘要：生产/开发已分配应用数，链接可访问应用。
4. 快捷操作：编辑资料、修改密码、管理会话/授权/第三方身份。
5. 各区块独立错误/空状态；身份头部不依赖概览接口。

**验证：** `pnpm --filter @yufu/web check` 通过；T19 覆盖概览渲染。

## T17：工作台描述与站内链接

**文件：** `web/src/pages/dashboard/views/dashboard-home.vue`、`web/src/router/navigation.ts`
**依赖：** T15
**步骤：**
1. 更新 `account-overview` / `account-profile` 的工作台描述。
2. 检查 `/account` 链接现在表示概览；资料入口使用 `/account/profile`。
3. 保留 `action.vue` 使用 `account-profile` 名称的链接。

**验证：** `pnpm --filter @yufu/web check` 通过。

## 阶段 E：测试与验收

## T18：工作台单元测试

**文件：** `web/tests/unit/dashboard-overview.test.ts`
**依赖：** T14
**步骤：**
1. Mock account overview、quick apps、developer/admin overview。
2. 断言普通成员看到访问/安全/活动，无角色待办。
3. 断言开发者/管理员待办显示。
4. 断言区块局部错误与空状态。
5. 断言活动标签与相对时间。

**验证：** `pnpm --filter @yufu/web test -- dashboard-overview` 通过。

## T19：账户概览/路由测试

**文件：** `web/tests/unit/account-overview.test.ts`、`legacy-routes.test.ts`
**依赖：** T16、T15
**步骤：**
1. 断言 `/account` 渲染账户概览，`/account/profile` 渲染资料页。
2. 断言 `/profile` 重定向 `/account/profile`。
3. 断言概览安全/访问摘要与快捷操作链接。
4. 更新现有导航/路由测试。

**验证：** `pnpm --filter @yufu/web test -- account-overview legacy-routes` 通过。

## T20：后端全量检查

**文件：** 无新增
**依赖：** T6、T7
**步骤：**
1. `cargo fmt --all --check`。
2. `cargo check -p yufu-root --all-targets`。
3. `cargo clippy -p yufu-root --all-targets --all-features -- -D warnings`。
4. 运行新增个人/开发者概览测试与既有控制台测试。

**验证：** 上述命令全部通过。

## T21：前端全量检查与浏览器验收

**文件：** 无新增
**依赖：** T18、T19
**步骤：**
1. `pnpm --filter @yufu/web check`、`lint`、`test`、`build`。
2. 浏览器：普通成员 → 工作台总览 → 账户概览 → 资料页。
3. 浏览器：开发者/管理员 → 对应待办可见。
4. 验证活动只显示本人事件、安全计数、快捷应用。
5. 记录截图/操作日志作为 checklist 证据。

**验证：** 命令全部通过，浏览器路径符合 spec。

## 执行顺序

```text
T1 → T2、T3 → T4 → T5
T6、T7 依赖 T5
T8 → T9 → T10 → T11、T12、T13 → T14
T15 → T16 → T17
T18、T19 依赖 T14/T16/T17
T20、T21 → 验收完成
```

关键路径：`T1 → T2/T3 → T4 → T5 → T8 → T10 → T14 → T16 → T19 → T21`。
