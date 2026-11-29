# OIDC 接入凭据体验重构 Tasks

> 对应 Plan：`docs/specs/oidc-credential-ux/plan.md`
> 状态：已完成（2026-11-29）

## 文件清单

| 操作 | 文件 | 职责 |
|---|---|---|
| 新建 | `web/src/pages/developer/components/credential-handoff-drawer.vue` | 一次性秘密交接抽屉 |
| 新建 | `web/src/pages/developer/components/client-secret-card.vue` | 客户端密钥卡片 |
| 新建 | `web/src/pages/developer/components/introspection-credential-card.vue` | 内省凭据卡片 |
| 新建 | `web/src/lib/credential-handoff.ts` | 交接项构造与 `.env` 内容生成 |
| 新建 | `web/tests/unit/credential-handoff.test.ts` | 交接抽屉/内容单测 |
| 新建 | `web/tests/unit/credential-cards.test.ts` | 两张凭据卡与默认选择单测 |
| 修改 | `yufu/src/service/identity/repository.rs` | `EnvironmentWorkspace` / `ReaderSummary` 字段 |
| 修改 | `yufu/src/service/identity/repository_workspace.rs` | 环境 secret 状态、reader 时间查询 |
| 修改 | `tests/yufu/routes/identity_developer.rs`、`identity_reader.rs` | 状态/时间字段断言 |
| 修改 | `web/src/pages/developer/api/type.ts` | `Environment` / `Reader` 新字段 |
| 修改 | `web/src/pages/developer/api/index.ts` | `getReaders` 支持 limit |
| 修改 | `web/src/pages/developer/views/app-detail.vue` | 接入凭据区、重置/创建/启停、交接 |
| 修改 | `web/src/pages/developer/views/apps.vue` | 注册回执交接与下一步 |
| 修改 | `web/tests/unit/approval-snapshot.test.ts` | Environment fixture 新字段 |
| 修改 | `web/tests/e2e/enterprise-sso-developer-onboarding.spec.ts` | 新的交接/reader 选择器 |
| 修改 | `web/tests/e2e/enterprise-sso-production-governance.ts` | 新的交接/reader 选择器 |
| 修改 | `docs/integration/enterprise-oidc.md` | 凭据获取路径与交接说明 |

## 阶段 A：后端状态字段

## T1：环境客户端密钥状态字段

**文件：** `yufu/src/service/identity/repository.rs`、`repository_workspace.rs`
**依赖：** 无
**步骤：**
1. `EnvironmentWorkspace` 增加 `secret_configured: bool`、`secret_updated_at: Option<u64>`。
2. 环境查询补充 `client_secret_hash` 是否非空，以及 `oauth_client.update_time` 的 epoch 毫秒。
3. 映射时把时间转换为 epoch 秒；解析失败返回 `DependencyUnavailable`。
4. 不返回 secret hash/明文。

**验证：** `cargo check -p yufu-root` 通过；T3 断言服务端 Web 为 `true`、SPA 为 `false`。

## T2：Reader 时间字段归一

**文件：** `yufu/src/service/identity/repository.rs`、`repository_workspace.rs`
**依赖：** 无
**步骤：**
1. `ReaderSummary` 增加 `updated_at`。
2. reader 查询补充 `updated_at`。
3. `created_at` 与 `updated_at` 均转换为 epoch 秒。
4. 保持 reader 列表排序与分页不变。

**验证：** `cargo check -p yufu-root` 通过；T3 断言创建/重置后 `updated_at` 增加。

## T3：后端状态字段测试

**文件：** `tests/yufu/routes/identity_developer.rs`、`identity_reader.rs`
**依赖：** T1、T2
**步骤：**
1. 读取服务端 Web 应用详情，断言 `secret_configured=true`、`secret_updated_at` 为秒级时间。
2. 读取 SPA 应用详情，断言 `secret_configured=false`。
3. 创建 reader 后断言 `created_at`/`updated_at` 为秒级；重置后 `updated_at` 增大、`revision` 增加。
4. 确认响应中仍无 secret/hash。

**验证：** `cargo test -p yufu-root --test mod identity_developer -- --test-threads=1` 与 `identity_reader` 通过。

## 阶段 B：前端数据与纯函数

## T4：更新前端类型与 reader 查询参数

**文件：** `web/src/pages/developer/api/type.ts`、`api/index.ts`
**依赖：** T1、T2
**步骤：**
1. `Environment` 增加 `secret_configured`、`secret_updated_at`。
2. `Reader` 增加 `updated_at`；标注 `created_at`/`updated_at` 为秒。
3. `getReaders` 支持 `limit` 参数，默认仍为 25；应用详情传 50。
4. 保持现有调用方兼容。

**验证：** `pnpm --filter @yufu/web check` 通过。

## T5：凭据交接纯函数

**文件：** `web/src/lib/credential-handoff.ts`
**依赖：** T4
**步骤：**
1. 定义 `HandoffItem` 与构造客户端密钥/reader 凭据的纯函数。
2. 根据 item 生成单个 `.env` 文本，包含 `ISSUER` 与对应变量；拒绝把 `CLIENT_*` 与 `READER_*` 混在同一文件。
3. 生成安全文件名（环境 + 类型）。
4. 不读写浏览器存储。

**验证：** `pnpm --filter @yufu/web check` 通过；T6 单测覆盖内容与变量名。

## 阶段 C：凭据组件

## T6：一次性交接抽屉

**文件：** `web/src/pages/developer/components/credential-handoff-drawer.vue`
**依赖：** T5
**步骤：**
1. 使用 `UiDialog` 侧边抽屉，展示多个交接项。
2. 每项展示类型、环境、ID、Audience、秘密、复制、下载 `.env`。
3. 增加“我已安全保存”复选框；未勾选时主关闭禁用。
4. “放弃并关闭”调用 `showModal` 二次确认。
5. `before-close` 阻止直接关闭；关闭时清空并 emit `closed`。
6. 为 E2E 提供稳定属性：`data-credential-kind`、`data-credential-environment`、`data-credential-secret`、`data-reader-id`。

**验证：** `pnpm --filter @yufu/web check` 通过；T14 覆盖关闭约束与下载内容。

## T7：客户端密钥卡片

**文件：** `web/src/pages/developer/components/client-secret-card.vue`
**依赖：** T4
**步骤：**
1. 服务端 Web 展示 Client ID、状态、最后重置、签发序号、复制、重置按钮。
2. SPA 展示“不适用”和无密钥说明，不显示重置按钮。
3. 说明用途、环境变量与“浏览器不可保存”。
4. 重置事件交给父组件，不在卡片内直接写接口。

**验证：** `pnpm --filter @yufu/web check` 通过；T15 覆盖两种客户端类型。

## T8：API 内省凭据卡片

**文件：** `web/src/pages/developer/components/introspection-credential-card.vue`
**依赖：** T4
**步骤：**
1. 计算默认凭据：启用、Audience 匹配、创建时间最早。
2. 展示默认与附加凭据；默认/附加徽章、凭据 ID、Audience、最后重置。
3. Audience 不匹配显示“需要重建”；无匹配显示“尚未创建”。
4. 无生效配置时禁用创建。
5. 提供创建、重置、启停、复制 ID 事件。

**验证：** `pnpm --filter @yufu/web check` 通过；T15 覆盖默认移动与 Audience 变更。

## 阶段 D：应用详情与注册回执

## T9：应用详情接入凭据区骨架

**文件：** `web/src/pages/developer/views/app-detail.vue`
**依赖：** T6、T7、T8
**步骤：**
1. 删除顶部一次性秘密面板。
2. 在章节导航增加“接入凭据”，新增 `id="credentials"` 区域。
3. 保留“标准接入配置”只读信息，移除其中的重置按钮。
4. 放入客户端密钥卡与内省凭据卡。
5. reader 查询使用 `limit=50`；切换环境时刷新凭据区。

**验证：** `pnpm --filter @yufu/web check` 通过；浏览器能看到两张卡片。

## T10：客户端密钥重置与交接

**文件：** `web/src/pages/developer/views/app-detail.vue`
**依赖：** T9
**步骤：**
1. 重置前确认旧密钥立即失效。
2. 调现有 secret reset，使用当前 revision 与幂等键。
3. 用返回的 `client_secret` 构造交接项，打开抽屉。
4. 成功后刷新应用详情；关闭抽屉后清空交接项。
5. 冲突/失败保留当前环境与用户上下文。

**验证：** `pnpm --filter @yufu/web check`；浏览器重置后出现交接抽屉与新的最后重置时间。

## T11：内省凭据创建/重置/启停

**文件：** `web/src/pages/developer/views/app-detail.vue`
**依赖：** T9
**步骤：**
1. 创建使用 `active_config.access_audience`，打开交接抽屉。
2. 重置使用 reader 的 `approved_audience` 与 revision，打开交接抽屉。
3. 启停使用现有 reader change，不进入交接。
4. 操作后刷新 readers；默认/附加标记与 Audience 状态重新计算。
5. 无生效配置时创建按钮禁用。

**验证：** `pnpm --filter @yufu/web check`；浏览器创建默认凭据后显示“默认”，停用后默认移动。

## T12：应用详情错误与滚动行为

**文件：** `web/src/pages/developer/views/app-detail.vue`
**依赖：** T10、T11
**步骤：**
1. 交接抽屉打开期间，刷新失败不清空秘密。
2. 重置/创建成功后保持当前环境选择。
3. 从注册回执带 `#credentials` 进入时滚动到凭据区。
4. 错误提示区分版本冲突、权限、Audience 变更、无生效配置。

**验证：** `pnpm --filter @yufu/web check`；T21 覆盖深链。

## T13：注册成功回执整合

**文件：** `web/src/pages/developer/views/apps.vue`
**依赖：** T6、T5
**步骤：**
1. 删除回执内联明文。
2. 根据 `receipt.secrets/newly_issued_secrets` 构造交接项，提供“保存接入凭据”按钮。
3. SPA 回执明确“无客户端密钥”。
4. 增加“去创建 API 内省凭据”链接到应用详情 `#credentials`。
5. 关闭抽屉后显示“密钥已隐藏；丢失可在应用详情重置”。

**验证：** `pnpm --filter @yufu/web check`；浏览器注册后回执出现交接按钮与内省凭据入口。

## 阶段 E：测试与文档

## T14：交接抽屉单元测试

**文件：** `web/tests/unit/credential-handoff.test.ts`
**依赖：** T6
**步骤：**
1. 未勾选“我已安全保存”时主关闭不可用。
2. “放弃并关闭”弹出二次确认。
3. `.env` 内容包含正确变量名，不混合 client/reader。
4. 关闭后 emit `closed`，父组件可清空秘密。

**验证：** `pnpm --filter @yufu/web test -- credential-handoff` 通过。

## T15：凭据卡片单元测试

**文件：** `web/tests/unit/credential-cards.test.ts`
**依赖：** T7、T8
**步骤：**
1. 服务端 Web 与 SPA 的客户端密钥卡片状态/按钮。
2. 默认凭据选择与附加列表。
3. 停用默认后默认标记移动。
4. Audience 不匹配显示“需要重建”。
5. 无生效配置时创建按钮禁用。

**验证：** `pnpm --filter @yufu/web test -- credential-cards` 通过。

## T16：更新现有前端 fixture

**文件：** `web/tests/unit/approval-snapshot.test.ts`、相关 app-detail fixture
**依赖：** T4、T9
**步骤：**
1. 给 `Environment` fixture 补 `secret_configured`/`secret_updated_at`。
2. 给 `Reader` fixture 补 `updated_at`。
3. 更新 app-detail 相关断言，确保只读摘要和凭据区不冲突。

**验证：** `pnpm --filter @yufu/web test -- approval-snapshot` 通过。

## T17：更新开发者 onboarding E2E

**文件：** `web/tests/e2e/enterprise-sso-developer-onboarding.spec.ts`
**依赖：** T13、T14
**步骤：**
1. `readReceipt` 改为从交接抽屉读取客户端密钥。
2. `createReader` 改为从交接抽屉读取 reader secret，并从凭据卡读取 reader ID。
3. 更新“密钥仅此次展示”相关断言为抽屉警告。
4. 关闭抽屉使用“我已安全保存”。

**验证：** 目标 E2E 或至少 `pnpm --filter @yufu/web check`；在可用环境执行后记录结果。

## T18：更新生产治理 E2E

**文件：** `web/tests/e2e/enterprise-sso-production-governance.ts`
**依赖：** T13、T14
**步骤：**
1. `createReader` 从新的交接抽屉读取 secret。
2. 应用详情的凭据区域定位改为 `#credentials`。
3. 保持生产审批/分配流程不变。

**验证：** 目标 E2E 或 `pnpm --filter @yufu/web check`；在可用环境执行后记录结果。

## T19：更新接入文档

**文件：** `docs/integration/enterprise-oidc.md`
**依赖：** T13
**步骤：**
1. 增加“在应用详情 → 接入凭据获取/重置”的路径说明。
2. 说明两种秘密的用途、环境变量与“只展示一次”。
3. 保持变量名与交接片段一致。

**验证：** 人工核对文档与界面变量名一致。

## 阶段 F：验证

## T20：后端格式化、编译与测试

**文件：** 无新增
**依赖：** T3
**步骤：**
1. `cargo fmt --all --check`。
2. `cargo check -p yufu-root --all-targets`。
3. 运行 `identity_developer`、`identity_reader` 及既有治理测试。
4. 运行 clippy。

**验证：** 上述命令全部通过。

## T21：前端检查、测试与构建

**文件：** 无新增
**依赖：** T14、T15、T16、T17、T18
**步骤：**
1. `pnpm --filter @yufu/web check`
2. `pnpm --filter @yufu/web lint`
3. `pnpm --filter @yufu/web test`
4. `pnpm --filter @yufu/web build`

**验证：** 四条命令全部通过。

## T22：浏览器端到端验收

**文件：** 无新增
**依赖：** T20、T21
**步骤：**
1. 注册服务端 Web 应用，确认回执只显示交接按钮。
2. 打开交接抽屉，复制/下载并勾选保存；确认关闭约束。
3. 进入应用详情 `#credentials`，创建默认内省凭据并交接。
4. 停用默认凭据，确认默认标记移动。
5. 重置客户端密钥，确认卡片最后重置时间变化、秘密不可再次查看。
6. 注册 SPA 应用，确认客户端密钥卡显示“不适用”。

**验证：** 所有路径可见且与 spec 一致；记录截图/操作日志作为 checklist 证据。

## 执行顺序

```text
T1、T2 → T3
T4 → T5 → T6 → T7、T8
T9 → T10、T11 → T12 → T13
T14、T15、T16、T17、T18、T19 依赖对应实现
T20、T21 → T22
```

关键路径：`T1/T2 → T4 → T5 → T6 → T9 → T10/T11 → T13 → T14/T15 → T21 → T22`。
