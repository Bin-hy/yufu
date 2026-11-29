# 原生客户端 Loopback 动态端口 Tasks

> 状态：已批准（2026-11-29）
> 依据：`spec.md`、`plan.md`

## 文件清单

| 操作 | 文件 | 职责 |
|------|------|------|
| 修改 | `yufu/src/domain/identity/application.rs` | Native 类型、回调解析、端口无关匹配、resolve_redirect |
| 修改 | `yufu/src/domain/identity/session.rs` | 授权响应改用 ResolvedRedirectUri |
| 修改 | `yufu/src/service/identity/authorization.rs` | 回跳请求 URI、PKCE 判断 |
| 修改 | `yufu/src/service/identity/protocol.rs` | 令牌兑换 PKCE 判断 |
| 修改 | `yufu/src/service/identity/logout.rs` | 登出回跳匹配 |
| 修改 | `yufu/src/service/identity/repository_workspace.rs` | 类型读模型 |
| 修改 | `tests/yufu/routes/identity_authorization.rs` | 原生动态端口流程与拒绝用例 |
| 修改 | `tests/yufu/routes/identity_logout.rs` | 登出动态端口 |
| 修改 | `tests/yufu/routes/identity_developer.rs` | 原生应用创建与校验 |
| 修改 | `web/src/pages/developer/api/type.ts` | ClientKind 联合类型 |
| 修改 | `web/src/pages/developer/api/validation.ts` | Native 回环校验 |
| 修改 | `web/src/pages/developer/components/config-editor.vue` | 类型选项、提示、origins 清理 |
| 修改 | `web/src/pages/developer/views/apps.vue` | 类型标签 |
| 修改 | `web/tests/unit/developer-validation.test.ts` | 前端校验用例 |

## T1: 增加 Native 客户端类型

**文件：** `yufu/src/domain/identity/application.rs`
**依赖：** 无
**步骤：**

1. `ClientKind` 增加 `Native` 变体，serde 输出 `native`。
2. 增加 `requires_pkce()`：`BrowserSpa | Native` 返回 true。
3. 确认 `permits_client_secret()` 仅 `ServerWeb`；`permits_introspection_reader()` 对 `Native` 返回 false（现有显式 match 已满足，补测试固定行为）。
4. 在文件底部测试模块补断言：Native 无 secret、不可内省、要求 PKCE。

**验证：** `cargo check -p yufu` 通过；`cargo test -p yufu --lib client_kind -- --test-threads=1` 通过。

## T2: 拆分回调地址解析，加入 Native 注册规则

**文件：** `yufu/src/domain/identity/application.rs`、`yufu/src/domain/identity/session.rs`（仅测试签名）
**依赖：** T1
**步骤：**

1. 从 `parse_http_uri` 抽出 `parse_uri_syntax(value) -> Url`，保留长度、空白、控制字符、`*`、`\`、`#`、userinfo、fragment、host 必填检查。
2. `parse_http_uri` 改为“语法检查 + 现有 https / 开发环境 loopback http 规则”，`LaunchUrl`、`ExactOrigin`、`ApprovedDeliveryUri` 行为不变。
3. 新增 `parse_redirect_uri(value, environment, kind)`：
   - `https` 允许；
   - `http` 仅回环主机，且 `environment == Development || kind == Native`；
   - `kind == Native && environment == Production` 时拒绝 `localhost`；
   - 其他 scheme 拒绝。
4. `ExactRedirectUri::parse` 增加 `client_kind` 参数并改调 `parse_redirect_uri`；`EnvironmentConfigInput::validate` 两处列表解析传 `self.client_kind`。
5. 更新 `session.rs` 测试中的 `ExactRedirectUri::parse` 调用，补 `ClientKind::ServerWeb`。
6. 新增单元测试：原生生产接受 `http://127.0.0.1/cb` 与 `http://[::1]/cb`；拒绝 `http://localhost/cb`、`http://10.0.0.1/cb`；非原生生产仍拒绝 http；原生开发接受 localhost。

**验证：** `cargo test -p yufu --lib application::tests -- --test-threads=1` 通过。

## T3: 端口无关匹配与配置入口

**文件：** `yufu/src/domain/identity/application.rs`
**依赖：** T2
**步骤：**

1. 新增 `ExactRedirectUri::matches_loopback(candidate)`：注册值必须是 `http` + 回环主机；候选解析后 scheme、host、path、query 相等，忽略端口；候选含 userinfo、fragment、空白、控制字符、`*`、`\` 时返回 false。
2. `EnvironmentConfig::accepts_redirect` / `accepts_logout_redirect` 改为：“精确匹配，或 `client_kind == Native && matches_loopback`”。
3. 新增 `ResolvedRedirectUri(String)`（`trusted` 构造、`as_str`）与 `EnvironmentConfig::resolve_redirect(value) -> Option<ResolvedRedirectUri>`。
4. 单元测试：同端口命中；不同端口命中；host/path/query/scheme 任一不同即拒绝；带 `@`、`#` 的候选拒绝；非 Native 客户端不享受端口放宽；Native 配置携带 `browser_origins` 被拒绝。

**验证：** `cargo test -p yufu --lib application::tests -- --test-threads=1` 通过。

## T4: 授权响应携带运行时回跳地址

**文件：** `yufu/src/domain/identity/session.rs`、`yufu/src/service/identity/authorization.rs`
**依赖：** T3
**步骤：**

1. `ValidatedAuthorizationResponse` 与 `ValidatedAuthorizationError` 的 `redirect_uri` 改为 `ResolvedRedirectUri`。
2. `authorization.rs::trusted_redirect` 命中注册值后返回 `ResolvedRedirectUri::trusted(parameters.redirect_uri()?)`，不再返回注册模板。
3. `protocol_error`、`AuthorizationUnit::issue` 的参数类型同步改为 `ResolvedRedirectUri`。
4. 两处 `client_kind == BrowserSpa` 的 PKCE 判断改为 `client_kind.requires_pkce()`。

**验证：** `cargo check -p yufu` 通过；`cargo test -p yufu --lib session -- --test-threads=1` 通过。

## T5: 令牌兑换与登出复用匹配规则

**文件：** `yufu/src/service/identity/protocol.rs`、`yufu/src/service/identity/logout.rs`
**依赖：** T4
**步骤：**

1. `protocol.rs` 中令牌兑换的 PKCE 强制条件改为 `requires_pkce()`。
2. `logout.rs::registered_redirect` 从字符串全等改为 `target.config.accepts_logout_redirect(uri)`。

**验证：** `cargo check -p yufu` 通过。

## T6: 修正工作区客户端类型读模型

**文件：** `yufu/src/service/identity/repository_workspace.rs`
**依赖：** T1
**步骤：**

1. `primary_client_kind` 改为 `config.client_kind`，删除由 `public_client` 布尔值的推导。
2. 确认语句中多余的 `public_client` 列可保留，不影响结果。

**验证：** `cargo check -p yufu` 通过。

## T7: 原生动态端口完整流程集成测试

**文件：** `tests/yufu/routes/identity_authorization.rs`
**依赖：** T4、T5、T6
**步骤：**

1. 用 `config_with` 构造开发与生产 Native 配置：`redirect_uris = ["http://127.0.0.1/cb"]`、`post_logout_redirect_uris = ["http://127.0.0.1/bye"]`；用 `app_with_configs` 注册。
2. 以 `http://127.0.0.1:53421/cb` 和已知 PKCE 对（verifier `dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk`，challenge `E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM`）发起授权。
3. 完成同意后断言回跳 URL 的 host 为 `127.0.0.1`、port 为 `53421`、包含 `code`。
4. 用 `super::identity_token::protocol(...).exchange` 兑换：`client_secret: None`、`redirect_uri` 为同一带端口地址、携带 verifier；断言成功且返回 access token。

**验证：** `cargo test --test mod native_loopback_dynamic_port -- --test-threads=1` 通过。

## T8: 原生 Loopback 拒绝用例

**文件：** `tests/yufu/routes/identity_authorization.rs`
**依赖：** T7
**步骤：**

1. 注册 `http://127.0.0.1/cb` 后，分别用 `http://127.0.0.1:53421/cb/extra`、`http://127.0.0.1:53421/cb?x=1`、`http://127.0.0.2:53421/cb` 发起授权，断言 `authorize` 返回错误（无可信回跳）。
2. 原生请求不带 `code_challenge`，断言返回 `invalid_request` 协议错误，且回跳仍携带实际端口。
3. 断言被拒绝的请求没有创建授权流记录。

**验证：** `cargo test --test mod native_loopback_rejects -- --test-threads=1` 通过。

## T9: 登出动态端口集成测试

**文件：** `tests/yufu/routes/identity_logout.rs`
**依赖：** T5、T7
**步骤：**

1. 复用现有登出用例结构，注册 Native 客户端并携带 `post_logout_redirect_uri=http://127.0.0.1:53421/bye`。
2. 断言登出成功且回跳该地址。
3. 用不同 path 的地址断言被拒绝。

**验证：** `cargo test --test mod native_loopback_logout -- --test-threads=1` 通过。

## T10: 原生应用创建与配置校验

**文件：** `tests/yufu/routes/identity_developer.rs`
**依赖：** T1、T3
**步骤：**

1. 通过注册接口创建 Native 应用，断言环境 `primary_client_kind == "native"`、无客户端密钥。
2. 提交带 `browser_origins` 的 Native 配置，断言被拒绝。
3. 断言响应中不含 secret 字段。

**验证：** `cargo test --test mod native_application_registration -- --test-threads=1` 通过。

## T11: 前端类型与校验

**文件：** `web/src/pages/developer/api/type.ts`、`web/src/pages/developer/api/validation.ts`
**依赖：** 无（可与后端并行）
**步骤：**

1. `ClientKind` 增加 `'native'`。
2. `uriIssue` 增加客户端类型参数：Native 在生产环境允许 `http` + 回环主机、拒绝 `localhost`；其他类型规则不变。
3. 回调与登出列表传类型；`launch_url`、backchannel 保持原规则。

**验证：** `cd web && npm run check` 通过。

## T12: 控制台类型选项与提示

**文件：** `web/src/pages/developer/components/config-editor.vue`、`web/src/pages/developer/views/apps.vue`
**依赖：** T11
**步骤：**

1. 类型下拉增加 `native` 选项，文案“桌面/CLI 原生（S256 PKCE，无客户端密钥）”。
2. 切换类型时对非 `browser_spa` 清空 `browser_origins`。
3. 回调提示按“类型 + 环境”区分：Native 生产环境提示可使用 `http://127.0.0.1` / `http://[::1]`，`localhost` 仅开发环境。
4. `apps.vue` 的类型标签与创建摘要增加 Native。

**验证：** `cd web && npm run check && npm run lint` 通过。

## T13: 前端校验单元测试

**文件：** `web/tests/unit/developer-validation.test.ts`
**依赖：** T11
**步骤：**

1. Native 生产配置 `http://127.0.0.1/cb`、`http://[::1]/cb` 校验通过。
2. Native 生产 `http://localhost/cb`、`http://10.0.0.1/cb` 返回错误。
3. 非 Native 生产 http 规则保持不变。

**验证：** `cd web && npx vitest run tests/unit/developer-validation.test.ts` 通过。

## T14: 全量验证

**文件：** 无
**依赖：** T1–T13
**步骤：**

1. `cargo fmt --check`。
2. `cargo clippy -p yufu --all-targets --all-features`。
3. `cargo test --workspace --all-targets --all-features -- --test-threads=1`。
4. `cd web && npm run check && npm run lint && npm test`。
5. 全量 Rust 测试可能改写已跟踪的品牌截图，跑后检查 `git status`，如被改写先恢复再继续。

**验证：** 上述命令全部通过，工作区仅包含本次预期改动。

## 执行顺序

```
T1 → T2 → T3 → T4 → T5 → T6 → T7 → T8 → T9 → T10
                              ↘ T11 → T12 → T13
T11–T13 可与 T4–T10 并行
所有任务 → T14
```
