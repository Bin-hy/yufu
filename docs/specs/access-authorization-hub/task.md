# 访问授权中心与用户组管理重构 Tasks

> 对应 Plan：`docs/specs/access-authorization-hub/plan.md`
> 状态：已完成（2026-11-29）

## 文件清单

| 操作 | 文件 | 职责 |
|---|---|---|
| 新建 | `yufu/src/domain/identity/access_directory.rs` | 读模型 DTO、`AccessQuery`、`AccessResult` |
| 新建 | `yufu/src/service/identity/access_directory.rs` | `AccessDirectoryService` 读服务与授权 |
| 新建 | `yufu/src/service/identity/repository_access_directory.rs` | 应用/组/账户读 SQL |
| 新建 | `yufu/src/service/identity/access_batch.rs` | `AccessBatchService`、批量计划、事务单元 |
| 新建 | `yufu/src/route/access_directory.rs` | 读接口 + 批量写接口 |
| 新建 | `yufu/src/migration/m20261129_000001_access_assignment_user_index.rs` | 用户直配部分索引 |
| 新建 | `yufu/src/seed/m20261129_000002_access_batch_operations.rs` | 批量操作权限种子 |
| 新建 | `tests/yufu/routes/identity_access_directory.rs` | 读模型集成测试 |
| 新建 | `tests/yufu/routes/identity_access_batch.rs` | 批量写集成测试 |
| 新建 | `web/src/pages/admin/views/access.vue` | 访问授权外壳与三视角切换 |
| 新建 | `web/src/pages/admin/components/access/access-apps-view.vue` | 按应用视角 |
| 新建 | `web/src/pages/admin/components/access/access-groups-view.vue` | 按用户组视角（组管理） |
| 新建 | `web/src/pages/admin/components/access/access-accounts-view.vue` | 按账户视角 |
| 新建 | `web/src/pages/admin/components/access/access-target-picker.vue` | 多选搜索选择器 |
| 新建 | `web/src/pages/admin/components/access/access-source-badges.vue` | 直配/组继承来源徽章 |
| 新建 | `web/src/pages/admin/api/access.ts` | 访问目录 API |
| 新建 | `web/src/pages/admin/api/access-type.ts` | 访问目录类型 |
| 新建 | `web/tests/unit/access-directory.test.ts` | 新页面单元测试 |
| 修改 | `yufu/src/domain/identity/mod.rs` | 导出读模型模块 |
| 修改 | `yufu/src/domain/identity/operation.rs` | 三项批量操作 |
| 修改 | `yufu/src/service/identity/mod.rs` | 导出读/写服务 |
| 修改 | `yufu/src/service/identity/repository.rs` | `access_read`、辅助查询、`IdentityWrite` 变体 |
| 修改 | `yufu/src/service/identity/repository_pg.rs` | 转发读方法、写入分派 |
| 修改 | `yufu/src/service/identity/repository_admission.rs` | `SetAssignments`、`SetTestUsers` |
| 修改 | `yufu/src/service/identity/repository_account.rs` | `SetGroupMembers` |
| 修改 | `yufu/src/route/mod.rs`、`yufu/src/route/identity_browser.rs` | 挂载访问目录路由 |
| 修改 | `yufu/src/migration/mod.rs`、`yufu/src/seed/mod.rs` | 注册迁移与种子 |
| 修改 | `tests/yufu/routes/mod.rs` | 注册新测试模块 |
| 修改 | `web/src/router/routes.ts`、`web/src/router/navigation.ts` | 新路由、导航、旧重定向 |
| 修改 | `web/src/pages/dashboard/views/dashboard-home.vue` | 工作台入口描述 |
| 修改 | `web/src/pages/developer/views/app-detail.vue` | 授权区改只读摘要 + 跳转 |
| 修改 | `web/tests/unit/admin-console.test.ts`、`web/tests/unit/legacy-routes.test.ts` | 更新旧组页/重定向用例 |
| 修改 | `web/tests/e2e/enterprise-sso-production-governance.ts` | 更新分配组 E2E 选择器 |
| 删除 | `web/src/pages/admin/views/groups.vue` | 旧用户组页被访问授权中心替代 |

## 阶段 A：后端读模型

## T1：定义访问目录 DTO 与查询枚举

**文件：** `yufu/src/domain/identity/access_directory.rs`、`yufu/src/domain/identity/mod.rs`
**依赖：** 无
**步骤：**
1. 新建模块，定义 `AccessPage<T,C>`、`AccessAppCounts`、`AccessAppSummary`、`AccessAppDetail`、`EffectiveMember`、`AccessGroupSummary`、`AccessGroupDetail`、`AccessGroupMember`、`AccessGroupApp`、`AccessAccountSummary`、`AccountGroupMembership`、`AccessAccountDetail`、`EffectiveApp`。
2. 复用 `AssignmentTargetSummary`、`TestUserSummary`、`AccessSource`，全部加 `Serialize`；需要请求侧使用的结构再加 `Deserialize`。
3. 定义 `AccessQuery` 与 `AccessResult` 闭集合枚举，字段与 Plan 一致。
4. 在 `domain/identity/mod.rs` 导出新模块。

**验证：** `cargo check -p yufu-root` 编译通过，无未使用导入。

## T2：为身份事务增加访问目录读入口

**文件：** `yufu/src/service/identity/repository.rs`、`yufu/src/service/identity/repository_pg.rs`
**依赖：** T1
**步骤：**
1. 在 `IdentityTransaction` 增加 `async fn access_read(&mut self, query: AccessQuery) -> Result<AccessResult, IdentityError>`。
2. 在 `repository_pg.rs` 的 `IdentityTransaction` 实现中转发到 `self.identity_access_read(query)`。
3. 保持方法命名与现有 `console_read` 一致，避免路由层直接依赖 Pg 类型。

**验证：** `cargo check -p yufu-root` 编译通过。

## T3：实现应用维度读 SQL

**文件：** `yufu/src/service/identity/repository_access_directory.rs`、`yufu/src/service/identity/repository_pg.rs`
**依赖：** T2
**步骤：**
1. 新建 `impl PgSecurityTransaction { pub(crate) async fn identity_access_read(...) }`，match `AccessQuery`。
2. `Apps`：按 `application.id` 游标分页，搜索名称/标识；用聚合子查询返回直配账户数、直配组数、生效账户数、开发测试账户数、待审批标记、`identity_revision`。
3. `AppDetail`：读取应用元数据与版本；复用 `identity_assignment_target_summaries`、`identity_test_user_summaries` 获取直配和测试账户；补充开发环境 ID 与计数。
4. `AppMembers`：用 CTE 合并直配用户与组内用户，按用户聚合来源（`direct` / `group` + 组名），按用户 ID 游标分页并支持搜索。
5. 所有查询只选择公开管理元数据，不返回任何密钥或散列。

**验证：** `cargo check -p yufu-root` 编译通过。

## T4：实现用户组维度读 SQL

**文件：** `yufu/src/service/identity/repository_access_directory.rs`
**依赖：** T3
**步骤：**
1. `Groups`：按组 ID 游标分页，搜索名称/组 ID；返回成员数、授权应用数、`revision`、`updated_at`。
2. `GroupDetail`：返回组元数据与上述计数，不加载全量成员。
3. `GroupMembers`：按用户 ID 游标分页，搜索用户名/昵称/ID，返回启用状态。
4. `GroupApps`：按应用 ID 游标分页，搜索应用名，返回应用状态与 `identity_revision`。

**验证：** `cargo check -p yufu-root` 编译通过。

## T5：实现账户维度读 SQL

**文件：** `yufu/src/service/identity/repository_access_directory.rs`
**依赖：** T3
**步骤：**
1. `Accounts`：按用户 ID 游标分页，搜索用户名/昵称/ID，支持启用状态筛选；返回直配应用数、组继承应用数、生效应用数。
2. `AccountDetail`：返回账户元数据、三项计数，以及所属用户组（组名、授权应用数、组版本）。
3. `AccountApps`：用 CTE 合并直配应用与组继承应用，按应用聚合来源，按应用 ID 游标分页并支持搜索。
4. 直配查询依赖新索引 `identity_assignment_user`；先按现有表结构编写，索引任务在 T9 补上。

**验证：** `cargo check -p yufu-root` 编译通过。

## T6：实现 AccessDirectoryService 与授权

**文件：** `yufu/src/service/identity/access_directory.rs`、`yufu/src/service/identity/mod.rs`
**依赖：** T3、T4、T5
**步骤：**
1. 新建服务，持有 `Arc<dyn IdentityRepository>` 与 `Arc<dyn Clock>`。
2. 为每个读方法校验 `limit`（1..=50）与搜索词，读取中心会话，调用 `read_current_actor`。
3. 按维度授权：应用读取用 `ApplicationRead`，组读取用 `GroupRead`，账户读取用 `AccountRead`。
4. 调用 `tx.access_read(...)` 并 `finish_read` 提交。
5. 在 `service/identity/mod.rs` 导出。

**验证：** `cargo check -p yufu-root` 编译通过。

## T7：接入访问目录读路由

**文件：** `yufu/src/route/access_directory.rs`、`yufu/src/route/mod.rs`、`yufu/src/route/identity_browser.rs`
**依赖：** T6
**步骤：**
1. 新建路由模块，定义 10 个 GET 接口对应的查询结构（`after`、`limit`、`q`、`enabled`）。
2. 每个处理器读取 SSO Cookie，调用 `AccessDirectoryService`，使用 `ManagementResponse`/`response` 返回 JSON。
3. 在 `route/mod.rs` 声明模块，在 `identity_browser.rs` merge。
4. 路径与 Plan 一致，避免与 `/admin/groups` CRUD 冲突。

**验证：** `cargo check -p yufu-root` 编译通过；启动测试夹具时 `/api/v1/admin/access/apps` 可被路由匹配（后续 T18 断言）。

## 阶段 B：后端批量写

## T8：增加批量操作与权限种子

**文件：** `yufu/src/domain/identity/operation.rs`、`yufu/src/seed/m20261129_000002_access_batch_operations.rs`、`yufu/src/seed/mod.rs`、`yufu/src/migration/mod.rs`
**依赖：** 无
**步骤：**
1. 新增 `AccessAssignmentBatch`、`GroupMemberBatch`、`ApplicationTestUserBatch` 三个操作。
2. `registration()` 分别返回 `PATCH /admin/access/assignments`、`PATCH /admin/groups/{id}/members`、`PATCH /admin/apps/{id}/environments/{env}/test-users`。
3. `legacy_registration()` 分别映射到现有单目标授权/组成员/测试账户路由，确保已有管理员授权自动继承。
4. 把新操作加入 `IdentityOperation::ALL`。
5. 新建种子迁移，调用基础操作迁移；在 `seed/mod.rs` 与 `migration/mod.rs` 注册。

**验证：** `cargo test -p yufu-root identity_operations_are_explicit_and_unique` 通过；新路由三元组唯一。

## T9：增加用户直配索引迁移

**文件：** `yufu/src/migration/m20261129_000001_access_assignment_user_index.rs`、`yufu/src/migration/mod.rs`
**依赖：** 无
**步骤：**
1. 实现 `up`：`CREATE INDEX identity_assignment_user ON identity_app_assignment(user_id, application_id) WHERE target_kind = 'user'`。
2. 实现 `down`：`DROP INDEX IF EXISTS identity_assignment_user`。
3. 在迁移列表末尾注册，保证在身份表创建之后执行。

**验证：** `cargo check -p yufu-root` 通过；T18 查询 `pg_indexes` 断言索引存在。

## T10：实现 SetAssignments 与 SetTestUsers 写入

**文件：** `yufu/src/service/identity/repository.rs`、`yufu/src/service/identity/repository_admission.rs`、`yufu/src/service/identity/repository_pg.rs`
**依赖：** T8、T9
**步骤：**
1. 在 `IdentityWrite` 增加 `SetAssignments`、`SetTestUsers` 变体，字段与 Plan 一致。
2. `SetAssignments`：以 `identity_revision=$expected` 更新应用版本一次（`access_revision+1`），批量插入/删除目标，最后 obsolete 待审批记录；影响行数为 0 时返回冲突。
3. `SetTestUsers`：读取环境所属应用并校验开发环境；以 `identity_revision=$expected` 更新应用版本一次；批量插入/删除测试账户；obsolete 待审批记录。
4. 在 `repository_pg.rs` 的写入分派中路由到 `write_identity_admission`。

**验证：** `cargo check -p yufu-root` 编译通过。

## T11：实现 SetGroupMembers 写入

**文件：** `yufu/src/service/identity/repository.rs`、`yufu/src/service/identity/repository_account.rs`、`yufu/src/service/identity/repository_pg.rs`
**依赖：** T8
**步骤：**
1. 在 `IdentityWrite` 增加 `SetGroupMembers` 变体。
2. 以 `revision=$expected` 更新组版本一次；批量插入/删除成员；一次性递增该组已授权应用的 `identity_revision/access_revision`；obsolete 相关待审批记录。
3. 影响行数为 0 时返回冲突。
4. 在写入分派中路由到 `write_identity_account`。

**验证：** `cargo check -p yufu-root` 编译通过。

## T12：定义批量请求结构与校验

**文件：** `yufu/src/service/identity/access_batch.rs`、`yufu/src/service/identity/mod.rs`
**依赖：** T10、T11
**步骤：**
1. 定义 `AccessBatchMutation`、`AssignmentChange`，字段与 Plan 一致，使用 `deny_unknown_fields`。
2. 实现 `kind()`、`operation()`、`normalize()`：
   - 批量项非空且不超过 50；
   - 同一应用的所有变更版本一致；
   - `(application_id, target)` 去重；
   - 用户 ID 去重、排序、必须为正；
   - `present=true` 的账户由计划阶段校验启用状态。
3. 在 `service/identity/mod.rs` 导出。

**验证：** `cargo check -p yufu-root` 编译通过；在模块内补 2 个纯函数单测覆盖空批次/重复项/版本不一致。

## T13：增加轻量辅助查询

**文件：** `yufu/src/service/identity/repository.rs`、`yufu/src/service/identity/repository_access_directory.rs`
**依赖：** T2
**步骤：**
1. 在 `IdentityTransaction` 增加：
   - `group_access_meta(group_id) -> Option<(u64, Vec<i32>)>`（组版本 + 已授权应用 ID，不加载成员）；
   - `group_member_subset(group_id, user_ids) -> Vec<i32>`；
   - `test_user_subset(environment_id, user_ids) -> Vec<i32>`。
2. 在 `repository_access_directory.rs` 实现，分别用主键/唯一索引查询。
3. 在 `repository_pg.rs` 转发。

**验证：** `cargo check -p yufu-root` 编译通过。

## T14：实现多目标授权批量计划

**文件：** `yufu/src/service/identity/access_batch.rs`
**依赖：** T12、T13
**步骤：**
1. 定义 `AccessBatchPlan`、`GroupMeta`。
2. `SetAssignments` 分支：收集应用 ID、用户/组目标；加载应用工作区；组目标加载组工作区与成员；加载受影响账户；按应用环境生成 `(environment_id, user_id)` 对；生成撤销计划；汇总锁定键与每个应用的期望版本。
3. 若任一应用不存在、目标账户停用、组为空或影响对超过 10,000，返回 `InvalidInput`/`Forbidden`，不产生写入。
4. 加载完成后获取锁定，重新读取并校验应用版本、组工作区与撤销计划。

**验证：** `cargo check -p yufu-root` 编译通过。

## T15：实现组成员/测试账户批量计划

**文件：** `yufu/src/service/identity/access_batch.rs`
**依赖：** T12、T13
**步骤：**
1. `SetGroupMembers` 分支：用 `group_access_meta` 读取组版本和应用列表；用 `group_member_subset` 读取当前成员；加载受影响应用工作区；只对请求用户生成环境对与撤销计划。
2. `SetTestUsers` 分支：加载应用工作区，校验环境属于该应用且为开发环境；用 `test_user_subset` 读取当前测试账户；只对请求用户生成环境对。
3. 汇总锁定键；组分支锁定组 + 请求用户 + 受影响应用；测试账户分支锁定应用 + 请求用户。

**验证：** `cargo check -p yufu-root` 编译通过。

## T16：实现批量事务单元

**文件：** `yufu/src/service/identity/access_batch.rs`
**依赖：** T14、T15
**步骤：**
1. 实现 `AccessBatchService::mutate`：校验幂等键、规范化、计算请求哈希、启动事务。
2. 授权、回执查找、计划加载、锁定、重检按现有 `AssignmentUnit` 模式实现。
3. `SetAssignments`：按应用比较当前直配，仅对变化目标写一次；每个应用版本只递增一次；汇总变化数量与最终版本。
4. `SetGroupMembers`：比较成员子集，仅对变化用户写一次；组版本只递增一次。
5. `SetTestUsers`：比较测试账户子集，仅对变化用户写一次；应用版本只递增一次。
6. 对受影响对执行 `RecomputeGeneration`；比较前后 live RP 会话并生成撤销列表。
7. 保存操作回执，追加一条批次审计，按应用关联审计，按撤销列表入队登出。
8. 审计摘要包含 `changed_count`、`skipped_count`、目标范围与最终版本；不包含秘密。

**验证：** `cargo check -p yufu-root` 编译通过；T19 覆盖原子性/幂等/冲突。

## T17：接入批量写路由

**文件：** `yufu/src/route/access_directory.rs`、`yufu/src/route/identity_browser.rs`
**依赖：** T7、T16
**步骤：**
1. 实现 `PATCH /admin/access/assignments`：解析 `present` + `changes`，读取 `Idempotency-Key`，调用 `browser::verify_write` 与 `single_key`。
2. 实现 `PATCH /admin/groups/{id}/members`：解析 `present` + `user_ids` + `expected_revision`。
3. 实现 `PATCH /admin/apps/{id}/environments/{env}/test-users`：解析 `present` + `user_ids` + `expected_revision`。
4. 统一返回 `{operation_id, summary}`，与现有管理写接口一致。

**验证：** `cargo check -p yufu-root` 编译通过。

## 阶段 C：后端测试

## T18：读模型集成测试

**文件：** `tests/yufu/routes/identity_access_directory.rs`、`tests/yufu/routes/mod.rs`
**依赖：** T7、T9、T17
**步骤：**
1. 注册测试模块；复用 `IdentityFixture`、`app()`、`center_secret()`、`write_evidence()` 等现有辅助。
2. 造数：两个应用、两个账户、两个组；账户同时拥有直配和组继承；一个停用账户；一个无授权应用。
3. 断言应用列表计数、应用详情直配/测试账户、生效成员来源、组列表/详情、成员分页与搜索、账户列表计数、账户详情来源。
4. 断言非管理员访问被拒绝；断言 `pg_indexes` 中存在 `identity_assignment_user`。
5. 用批量 SQL 生成 1001 个测试账户与组成员，断言组详情和成员分页可读，不返回容量错误。

**验证：** `cargo test -p yufu-root --test mod identity_access_directory -- --test-threads=1` 全部通过。

## T19：批量写集成测试

**文件：** `tests/yufu/routes/identity_access_batch.rs`、`tests/yufu/routes/mod.rs`
**依赖：** T17
**步骤：**
1. 覆盖多目标授权：一次给应用添加 2 个账户 + 1 个组，断言三行授权、应用版本只加 1、审计一条。
2. 覆盖批量移除与组继承：移除直配后，组继承仍生效；来源只剩组。
3. 覆盖原子性：混入一个不存在/停用目标，整批失败且授权行数不变。
4. 覆盖幂等：同键重复提交返回同一回执，行数不重复增加；不同请求同键返回冲突。
5. 覆盖版本冲突：使用旧应用/组版本提交，返回冲突且无写入。
6. 覆盖组成员批量：一次添加/移除多人，组版本只加 1；在 1001 成员组上只影响请求用户。
7. 覆盖测试账户批量：一次添加/移除多人，非开发环境拒绝。
8. 覆盖上限：51 项返回 `invalid_input`；影响对超过 10,000 的上限用批量计划校验单测覆盖，避免集成测试造数过重。

**验证：** `cargo test -p yufu-root --test mod identity_access_batch -- --test-threads=1` 全部通过。

## T20：既有授权与用户组回归

**文件：** 无新增
**依赖：** T19
**步骤：**
1. 运行现有授权事务与 HTTP 测试，确认单目标接口语义未变。
2. 运行现有用户组相关邀请/迁移测试，确认 `group_workspace` 行为未变。
3. 运行操作注册唯一性测试。

**验证：**
```text
cargo test -p yufu-root --test mod identity_assignment -- --test-threads=1
cargo test -p yufu-root --test mod identity_assignment_service -- --test-threads=1
cargo test -p yufu-root --test mod identity_invitations -- --test-threads=1
cargo test -p yufu-root identity_operations_are_explicit_and_unique
```

## 阶段 D：前端数据层

## T21：定义访问目录类型

**文件：** `web/src/pages/admin/api/access-type.ts`
**依赖：** T7、T17
**步骤：**
1. 按后端 DTO 定义 `AccessSource`、`AccessAppSummary`、`AccessAppDetail`、`EffectiveMember`、组/账户 DTO、`EffectiveApp`。
2. 复用 `Page`、`Assignment`、`AssignmentSummary`、`TestUserSummary`、`ChangeReceipt`。
3. 定义 `AssignmentChange`、`AccessBatchRequest`、`GroupMembersBatchRequest`、`TestUsersBatchRequest`。
4. 字段名保持后端 snake_case，避免转换层。

**验证：** `pnpm --filter @yufu/web check` 通过。

## T22：实现访问目录 API

**文件：** `web/src/pages/admin/api/access.ts`
**依赖：** T21
**步骤：**
1. 实现 10 个读函数，使用 `identityRequest` 与 `errorPresentation: 'local'`。
2. 实现 3 个批量写函数，自动带 `Idempotency-Key` 请求头。
3. 查询参数与服务端字段一致；分页游标类型分别为 number（应用/账户/成员）和 string（组）。
4. 导出供页面使用。

**验证：** `pnpm --filter @yufu/web check` 通过。

## 阶段 E：前端组件与三视角

## T23：实现来源徽章组件

**文件：** `web/src/pages/admin/components/access/access-source-badges.vue`
**依赖：** T21
**步骤：**
1. 接收 `sources: AccessSource[]`，按 `kind` 渲染“直配”“组：名称”徽章。
2. 对 `maintainer`/`test_user` 做兜底显示，避免未知来源被吞掉。
3. 使用现有 `status-badge` 样式；为每个徽章提供 `title` 说明。

**验证：** `pnpm --filter @yufu/web check` 通过。

## T24：实现多选搜索选择器

**文件：** `web/src/pages/admin/components/access/access-target-picker.vue`
**依赖：** T21、T22
**步骤：**
1. 支持 `kind: 'account' | 'group' | 'app'`，按类型调用对应搜索 API。
2. 使用 `EntityPicker` 做单次搜索选择，外层累积已选项；已选项展示为可移除标签。
3. 菜单项保留 `value`、`label`、`secondary`；应用类型额外保留 `revision`。
4. 提供 `confirm` 事件，返回已选列表；支持 `excludeValues` 排除已存在的关系。
5. 空结果、加载、错误状态复用现有交互。

**验证：** `pnpm --filter @yufu/web check` 通过；T35 覆盖多选累积与提交内容。

## T25：应用视角：列表与详情骨架

**文件：** `web/src/pages/admin/components/access/access-apps-view.vue`
**依赖：** T22、T23、T24
**步骤：**
1. 左侧应用列表：服务端搜索、分页、刷新、空状态；每项显示名称、状态、直配/生效/测试账户计数。
2. 选中项来自路由 `id`；点击列表项导航到 `admin-access-apps` 对应 id；无选中时显示占位提示。
3. 右侧详情：应用名称、状态、计数卡、跳转应用配置页。
4. 读取详情与生效成员分页；错误按局部反馈展示。

**验证：** `pnpm --filter @yufu/web check` 通过。

## T26：应用视角：生产访问与批量操作

**文件：** `web/src/pages/admin/components/access/access-apps-view.vue`
**依赖：** T25
**步骤：**
1. 展示直配账户、直配用户组（含成员数）、生效账户（含来源徽章）。
2. 生效账户支持服务端搜索与分页；直配列表支持多选移除。
3. “添加账户或用户组”打开多选选择器；提交时按应用版本构造 `changes`，同一应用所有项使用同一 `expected_revision`。
4. 移除组授权时确认文案显示成员数；移除直配但仍有组继承时提示“仍可通过组访问”。
5. 成功后刷新详情/列表；冲突时保留选择并提示重新加载。

**验证：** `pnpm --filter @yufu/web check` 通过；T35 断言批量请求体。

## T27：应用视角：开发测试账户

**文件：** `web/src/pages/admin/components/access/access-apps-view.vue`
**依赖：** T26
**步骤：**
1. 使用详情返回的 `development_environment_id` 展示开发测试账户列表。
2. 支持多选添加/移除；提交 `batchTestUsers`，使用应用当前版本。
3. 空状态说明“仅开发环境可添加测试账户”。

**验证：** `pnpm --filter @yufu/web check` 通过；T35 覆盖测试账户批量调用。

## T28：用户组视角：列表、CRUD 与详情

**文件：** `web/src/pages/admin/components/access/access-groups-view.vue`
**依赖：** T22、T23、T24
**步骤：**
1. 左侧组列表：搜索、分页、刷新、空状态；展示成员数与应用数。
2. 新建/编辑/删除复用现有 `groupChange` 接口与 `UiDialog`/confirm。
3. 选中项来自路由 `id`；无选中显示占位。
4. 右侧详情展示基本信息、成员数、应用数、更新时间；提供编辑/删除入口。

**验证：** `pnpm --filter @yufu/web check` 通过。

## T29：用户组视角：成员管理

**文件：** `web/src/pages/admin/components/access/access-groups-view.vue`
**依赖：** T28
**步骤：**
1. 读取分页成员列表，支持搜索、启用状态展示、多选移除。
2. “添加成员”打开账户多选选择器；提交 `batchGroupMembers`，使用组当前版本。
3. 移除确认说明“若该成员仅通过本组获得访问，会失去相应应用访问”。
4. 成功后刷新详情、成员列表和组列表计数。

**验证：** `pnpm --filter @yufu/web check` 通过；T35 断言批量成员请求体。

## T30：用户组视角：应用授权

**文件：** `web/src/pages/admin/components/access/access-groups-view.vue`
**依赖：** T29
**步骤：**
1. 读取分页已授权应用，支持搜索、多选移除。
2. “添加应用”打开应用多选选择器；提交 `batchAssignments`，target 为当前组，每个应用使用各自 `revision`。
3. 组人数超过 1000 时，在应用授权区显示容量提示；提交仍由服务端最终校验。
4. 移除确认说明影响的成员数。

**验证：** `pnpm --filter @yufu/web check` 通过；T35 断言多应用批量请求每项版本正确。

## T31：账户视角

**文件：** `web/src/pages/admin/components/access/access-accounts-view.vue`
**依赖：** T22、T23、T24
**步骤：**
1. 左侧账户列表：搜索、启用状态筛选、分页；展示直配/继承/生效应用数。
2. 详情展示直配应用、所属用户组、生效应用与来源徽章。
3. 直配应用支持多选移除；“添加应用”打开应用多选选择器，提交 `batchAssignments`，target 为当前账户。
4. 组继承只读；说明“移除直配不会移除组继承”，并提供跳转到组视角。
5. 停用账户禁止新增直配，已有直配可移除。

**验证：** `pnpm --filter @yufu/web check` 通过；T35 覆盖来源展示与直配移除。

## T32：访问授权外壳

**文件：** `web/src/pages/admin/views/access.vue`
**依赖：** T25、T28、T31
**步骤：**
1. `PageHeader` 标题“访问授权”，说明统一管理应用、用户组、账户之间的访问关系。
2. 三个视角切换使用 `RouterLink` 指向 `admin-access-apps/groups/accounts`，根据当前路由名高亮。
3. 渲染对应子视图；保持页面容器 `workspace-page` 与现有布局一致。
4. 窄屏下子视图使用堆叠布局（列表在上、详情在下），不引入新抽屉。

**验证：** `pnpm --filter @yufu/web check` 通过。

## T33：路由、导航与工作台入口

**文件：** `web/src/router/routes.ts`、`web/src/router/navigation.ts`、`web/src/pages/dashboard/views/dashboard-home.vue`
**依赖：** T32
**步骤：**
1. 新增 `/admin/access` 重定向 `/admin/access/apps`；新增三条 `:id?` 路由，meta 标题“访问授权”、`qualification: 'administrator'`。
2. `/admin/groups` 改为重定向 `/admin/access/groups`，保留 name `admin-groups`；移除旧 groups.vue 组件路由。
3. 导航删除 `admin-groups`，新增“访问授权”项，children 包含 groups/accounts 视角。
4. 工作台描述移除 `admin-groups`，新增 `admin-access-apps` 描述。
5. 确认 `/roles` 仍先重定向到 `/admin/groups`，再落到新地址。

**验证：** `pnpm --filter @yufu/web check` 通过；T36 覆盖重定向。

## T34：应用详情授权区改只读摘要

**文件：** `web/src/pages/developer/views/app-detail.vue`
**依赖：** T33
**步骤：**
1. 删除授权表单、测试账户表单、相关选择器状态与 `getAssignments`/`setAssignment`/`setTestUser` 调用。
2. 管理员视图改为只读摘要：通过 `getAccessApp(id)` 取得直配账户数、直配组数、生效账户数、开发测试账户数，以及前几条目标标签；开发者不请求该接口。
3. 增加“在访问授权中心管理”链接，指向 `admin-access-apps` 当前应用 id。
4. 清理不再使用的导入与 `assignments.invalidate()` 调用。
5. 开发者视图保持不显示授权写操作。

**验证：** `pnpm --filter @yufu/web check` 通过；T37 更新 E2E 后验证。

## 阶段 F：前端测试与迁移

## T35：访问授权前端单元测试

**文件：** `web/tests/unit/access-directory.test.ts`
**依赖：** T25、T28、T31、T32
**步骤：**
1. Mock `@/pages/admin/api/access` 与现有 `@/pages/admin/api`；建立带 access 路由的 memory router。
2. 应用视角：断言列表计数、选中应用后加载详情、批量授予请求体（同一应用版本）、直配移除、来源徽章。
3. 组视角：断言批量添加成员请求体（组版本）、多应用授权请求体（每个应用各自版本）、移除确认文案。
4. 账户视角：断言直配/继承来源、只移除直配的请求体、继承访问只读提示。
5. 覆盖空状态、加载失败和冲突保留选择。

**验证：** `pnpm --filter @yufu/web test -- access-directory` 全部通过。

## T36：更新旧控制台与路由测试

**文件：** `web/tests/unit/admin-console.test.ts`、`web/tests/unit/legacy-routes.test.ts`
**依赖：** T33、T35
**步骤：**
1. 删除对旧 `groups.vue` 的导入与用例，改为挂载组视角组件。
2. 更新 mock：新增 access API；旧组成员批量断言改为一次 `batchGroupMembers` 调用。
3. 在 legacy-routes 增加 `/admin/groups → /admin/access/groups` 断言，保留 `/roles → /admin/groups`。
4. 确认所有旧用例仍覆盖账户、审计、投递、总览。

**验证：** `pnpm --filter @yufu/web test -- admin-console legacy-routes` 全部通过。

## T37：更新生产治理 E2E 分配选择器

**文件：** `web/tests/e2e/enterprise-sso-production-governance.ts`
**依赖：** T33、T34
**步骤：**
1. 将 `assignGroup` 从应用详情改为访问授权中心：`/admin/access/apps/{appId}`。
2. 使用新选择器：打开“添加账户或用户组”、选择“用户组”、搜索并选中组、提交“授予访问”。
3. 等待 `PATCH /api/v1/admin/access/assignments`，校验响应并等待直配组出现。
4. 检查 E2E 中其他引用旧授权区的地方并同步更新。

**验证：** 本地测试环境启动后运行目标 E2E；至少执行 `pnpm --filter @yufu/web check`，E2E 结果记入 checklist 证据。

## T38：删除旧用户组页面并清理引用

**文件：** `web/src/pages/admin/views/groups.vue`
**依赖：** T33、T36
**步骤：**
1. 删除旧页面文件。
2. 全局搜索 `groups.vue`、`admin-groups` 的残留引用；保留重定向与 name 兼容。
3. 确认导航、工作台、测试不再引用旧页面组件。

**验证：** `pnpm --filter @yufu/web check` 通过；`grep -r "views/groups.vue" web/src web/tests` 无结果。

## 阶段 G：全量验证

## T39：后端格式化、编译与测试

**文件：** 无新增
**依赖：** T18、T19、T20
**步骤：**
1. 运行 `cargo fmt --check`；如失败先格式化再重跑。
2. 运行 `cargo check -p yufu-root --all-targets`。
3. 运行新增测试与相关回归测试（单线程）。
4. 如运行完整 Rust 测试：注意现有测试会重写受版本控制的品牌截图，结束后恢复工作区截图再继续。

**验证：** 上述命令全部通过；记录测试数量与耗时。

## T40：前端检查、测试与构建

**文件：** 无新增
**依赖：** T35、T36、T37
**步骤：**
1. `pnpm --filter @yufu/web check`
2. `pnpm --filter @yufu/web lint`
3. `pnpm --filter @yufu/web test`
4. `pnpm --filter @yufu/web build`

**验证：** 四条命令全部通过；构建产物不包含任何秘密。

## T41：浏览器手动验收

**文件：** 无新增
**依赖：** T39、T40
**步骤：**
1. 启动本地 yufu 服务与前端，使用管理员登录。
2. 依次验证：三视角切换与 URL、应用批量授予、组批量加成员/授权应用、账户直配与继承来源、旧 `/admin/groups` 重定向、应用详情只读摘要。
3. 验证非管理员访问被拒绝，开发者应用详情无写操作。
4. 记录截图或操作日志作为 checklist 证据。

**验证：** 所有关键路径可见且计数/来源与服务端一致；异常路径有明确错误反馈。

## 执行顺序

```text
阶段 A：T1 → T2 → T3 → T4 → T5 → T6 → T7
阶段 B：T8、T9 可并行；T10、T11；T12 → T13 → T14 → T15 → T16 → T17
阶段 C：T18、T19 依赖 T17；T20 依赖 T19
阶段 D：T21 → T22
阶段 E：T23、T24 → T25 → T26 → T27；T28 → T29 → T30；T31；T32 → T33 → T34
阶段 F：T35、T36、T37 依赖阶段 E；T38 依赖 T33/T36
阶段 G：T39、T40 → T41
```

关键路径：`T1 → T2 → T3 → T6 → T7 → T12 → T13 → T14 → T16 → T17 → T19 → T21 → T22 → T25 → T26 → T32 → T33 → T35 → T40 → T41`。
