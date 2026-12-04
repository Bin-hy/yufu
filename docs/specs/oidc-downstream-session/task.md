# 下游 OIDC 会话寿命解耦 Tasks

## 文件清单

| 操作 | 文件 | 职责 |
| --- | --- | --- |
| 修改 | `yufu/src/config.rs` | `Oidc.refresh_token_max_lifetime_seconds` 字段、默认值 |
| 修改 | `yufu/src/lib.rs` | 空闲/绝对寿命读取方法 |
| 修改 | `yufu/src/config_identity.rs` | 寿命范围校验 |
| 新建 | `yufu/src/migration/m20261204_000001_oidc_downstream_lifetime.rs` | `security_session.token_expires_at` |
| 修改 | `yufu/src/migration/mod.rs` | 注册迁移 |
| 修改 | `yufu/src/entity/security_session.rs` | `token_expires_at` 字段 |
| 修改 | `yufu/src/domain/identity/session.rs` | `validate_for_token_family`；`IdentityTokenContext.token_expires_at` |
| 修改 | `yufu/src/domain/identity/admission.rs` | `RootFreshness`；令牌策略准入 |
| 修改 | `yufu/src/service/identity/repository_pg.rs` | `current_identity_admission_for_token` |
| 修改 | `yufu/src/service/identity/repository_authorization.rs` | `IdentityTokenContext` 字段改名 |
| 修改 | `yufu/src/service/security/repository.rs` | `SessionRegistration.token_expires_at`；写入会话行 |
| 修改 | `yufu/src/service/security/repository_identity.rs` | 令牌校验用根会话策略；`token_expires_at` |
| 修改 | `yufu/src/service/identity/repository_session.rs` | 首次绑定凭证上限改用会话绝对寿命 |
| 修改 | `yufu/src/service/security/lifecycle.rs` | `SessionTokenConfig`、`SessionMint`、旧版路径、`active_claims`/`status_for_snapshot` |
| 修改 | `yufu/src/service/security/lifecycle_identity.rs` | 受管首次签发与刷新寿命计算 |
| 修改 | `yufu/src/service/identity/protocol.rs` | 传入空闲/绝对寿命 |
| 修改 | `yufu/src/service/oidc.rs` | 旧版 `SessionTokenConfig` 绝对寿命 |
| 修改 | `yufu/src/service/user.rs` | 本地会话绝对寿命 `None` |
| 修改 | `yufu/src/route/oidc.rs` | `expires_in` 返回实际签发寿命 |
| 修改 | `conf/yufu.example.toml` | 新配置示例 |
| 修改 | `deploy/docker/yufu.toml.example` | 新配置示例 |
| 修改 | `.agents/skills/yufu-onboarding/assets/yufu.toml.tmpl` | 新配置模板 |
| 修改 | `website/src/content/docs/reference/configuration.mdx` | 中文配置说明 |
| 修改 | `website/src/content/docs/en/reference/configuration.mdx` | 英文配置说明 |
| 修改 | `tests/yufu/routes/identity_support.rs` | 字段改名 |
| 修改 | `tests/yufu/routes/identity_browser.rs` | 寿命/刷新测试 |
| 修改 | `tests/yufu/routes/security.rs` | 结构体字段与新断言 |
| 修改 | `tests/yufu/routes/auth.rs` | 配置字段 |
| 修改 | `yufu/src/domain/identity/session.rs` / `admission.rs` 内测试 | 新语义单测 |

## T1: 配置字段与读取方法

**文件：** `yufu/src/config.rs`、`yufu/src/lib.rs`
**依赖：** 无

**步骤：**
1. `Oidc` 增加 `refresh_token_max_lifetime_seconds: Option<i64>`，注释说明默认 90 天。
2. 增加默认常量 `DEFAULT_OIDC_REFRESH_MAX_LIFETIME_SECONDS = 90 * 86_400`，并在 `Oidc::default` 中设为 `None`（读取时回退常量）。
3. `lib.rs` 增加 `oidc_refresh_token_idle_ttl()` 与 `oidc_refresh_token_max_ttl()`，返回 `u64`，缺失时分别回退 `auth.refresh_exp_seconds` 和 90 天。

**验证：** `cargo test --package yufu config` 编译并通过。

## T2: 寿命范围校验

**文件：** `yufu/src/config_identity.rs`
**依赖：** T1

**步骤：**
1. 在 `validate_identity_policy` 中读取空闲/绝对/access 时长。
2. 校验：空闲 > 0；绝对 ≥ 空闲且 ≤ 365 天；`oidc.access_token_expire_seconds`（或 `auth.exp_seconds`）≤ 空闲；`identity.access_token_ttl_seconds` ≤ 空闲。
3. 增加单测覆盖越界组合。

**验证：** `cargo test --package yufu config_identity` 通过。

## T3: 迁移与实体

**文件：** `yufu/src/migration/m20261204_000001_oidc_downstream_lifetime.rs`、`migration/mod.rs`、`entity/security_session.rs`
**依赖：** 无

**步骤：**
1. 新建迁移，`up` 执行 `ALTER TABLE security_session ADD COLUMN token_expires_at BIGINT CHECK (token_expires_at IS NULL OR token_expires_at > created_at);`，`down` 删除列。
2. 在 `mod.rs` 迁移列表末尾注册。
3. `security_session::Model` 增加 `pub token_expires_at: Option<i64>`。

**验证：** `cargo check --package yufu` 通过；迁移测试运行时能升级。

## T4: 域层令牌族校验

**文件：** `yufu/src/domain/identity/session.rs`
**依赖：** 无

**步骤：**
1. `IdentityTokenContext.root_expires_at` 重命名为 `token_expires_at`。
2. `expiry_seconds` 使用 `token_expires_at`，保留 `auth_time <= now` 与 `ttl > 0` 检查。
3. 新增 `BrowserSessionSnapshot::validate_for_token_family`：跳过 `now >= expires_at`，保留吊销、启用、principal、auth epoch 检查。
4. 更新单测：SSO 根过期但令牌族未过期时成功；超过令牌族到期失败。

**验证：** `cargo test --package yufu domain::identity::session` 通过。

## T5: 准入策略

**文件：** `yufu/src/domain/identity/admission.rs`、`yufu/src/service/identity/repository_pg.rs`
**依赖：** T4

**步骤：**
1. 新增 `RootFreshness::{Live, TokenFamily}`，`AdmissionInput` 增加字段。
2. `evaluate_admission` 按策略选择 `root.validate` 或 `root.validate_for_token_family`。
3. `current_identity_admission_with_initial` 接收策略；现有公开方法使用 `Live`，新增 `current_identity_admission_for_token` 使用 `TokenFamily`。
4. 更新测试中的 `AdmissionInput` 构造。

**验证：** `cargo test --package yufu admission` 通过。

## T6: 会话注册与快照

**文件：** `yufu/src/service/security/repository.rs`
**依赖：** T3

**步骤：**
1. `SessionRegistration` 增加 `token_expires_at: Option<u64>`。
2. `register_session_pair` 在 `new_roots = true` 时写入 `security_session.token_expires_at`（checked 转 `i64`）。
3. 确认 `snapshot(row)` 能加载新列。

**验证：** `cargo check --package yufu` 通过；`cargo test --package yufu service::security` 编译通过。

## T7: 令牌状态使用新上限

**文件：** `yufu/src/service/security/lifecycle.rs`
**依赖：** T4、T6

**步骤：**
1. `SessionMint` 增加 `token_expires_at: Option<u64>`；`mint_session_pair` 传给 `SessionRegistration`。
2. `IdentitySessionState.root_expires_at` 重命名为 `token_expires_at`。
3. `active_claims`、`status_for_snapshot`、`identity_protocol_token_in_transaction` 改用 `token_expires_at`。
4. `SessionTokenConfig` 增加 `refresh_max_lifetime_seconds: Option<u64>`。

**验证：** `cargo test --package yufu service::security` 通过。

## T8: 身份仓储放宽 SSO 根过期

**文件：** `yufu/src/service/security/repository_identity.rs`
**依赖：** T5、T7

**步骤：**
1. `identity_session_state` 用 `root.validate_for_token_family` 替换 `root.validate`。
2. 使用 `current_identity_admission_for_token`。
3. `token_expires_at = session.token_expires_at.unwrap_or(root.expires_at)`。
4. `IdentityTokenContext.token_expires_at` 与 `IdentitySessionState.token_expires_at` 使用该值。
5. 旧会话（`NULL`）回退到 SSO 根到期时间。

**验证：** `cargo test --package yufu service::security` 通过。

## T9: 受管签发与刷新

**文件：** `yufu/src/service/security/lifecycle.rs`、`lifecycle_identity.rs`
**依赖：** T7、T8

**步骤：**
1. `issue_identity_session_in_transaction`：计算 `absolute`/`idle`，设置 access `exp`、refresh `expires_at`、`SessionRegistration.token_expires_at`，克隆 context 后签 id_token。
2. `rotate_identity_refresh_in_transaction`：`absolute` 取会话列（旧会话回退 context），`idle = min(now + 空闲, absolute)`，access `exp = min(now + access_ttl, absolute)`。
3. 所有写入凭证/会话的到期时间向下取整到秒，满足现有 `seconds()` 校验。
4. `AttachIdentitySession` SQL 的凭证上限改为 `COALESCE(session.token_expires_at, root.expires_at)`。
5. 新增/调整单元测试覆盖 SSO 根过期后刷新、7 天空闲、90 天绝对上限。

**验证：** `cargo test --package yufu service::security::lifecycle` 通过。

## T10: 旧版 OIDC 路径

**文件：** `yufu/src/service/security/lifecycle.rs`
**依赖：** T7、T9

**步骤：**
1. `consume_authorization_code`：`refresh_max_lifetime_seconds = Some` 时写入绝对上限；`None` 时保持旧行为（无绝对上限）。
2. `rotate_refresh_once`：旧会话（无 `token_expires_at`）保持原行为；新会话用会话列作为绝对上限，`claims.exp` 钳制。
3. `mint_session_pair` 计算 `min(iat + refresh_ttl, absolute)`。

**验证：** `cargo test --package yufu service::security` 通过。

## T11: 配置接线与 token 响应

**文件：** `yufu/src/service/identity/protocol.rs`、`service/oidc.rs`、`service/user.rs`、`route/oidc.rs`
**依赖：** T1、T9、T10

**步骤：**
1. `ProtocolService` 构造 `SessionTokenConfig`：access 用 `identity.access_token_ttl_seconds`，refresh 用空闲配置，绝对用新配置。
2. `OidcService::session_lifecycle` 填充绝对寿命。
3. `Service::local_lifecycle` 绝对寿命为 `None`。
4. `session_token_response.expires_in = claims.exp - claims.iat`。

**验证：** `cargo check --package yufu` 通过；token 响应测试通过。

## T12: 文档与配置示例

**文件：** 见文件清单
**依赖：** T1

**步骤：**
1. 三个配置示例新增 `refresh_token_max_lifetime_seconds = 7776000` 与中文/英文注释。
2. 中英文参考文档新增字段行，改写 `refresh_token_expire_seconds` 为“空闲滑动寿命”，说明与 12 小时 SSO 会话的关系及吊销语义。

**验证：** 人工检查示例可被 TOML 解析；文档字段与代码默认值一致。

## T13: 测试更新与新增

**文件：** `tests/yufu/routes/*`、域层单测
**依赖：** T9、T10、T11

**步骤：**
1. 更新 `IdentityTokenContext` 构造（`identity_support.rs`）。
2. 更新 `SessionTokenConfig`/`SecurityAccessClaims` 相关测试构造。
3. 新增集成场景：
   - 推进 13 小时后 refresh + userinfo 成功；
   - 推进 7 天以上 refresh 返回 `invalid_grant`；
   - 周期刷新推进 90 天后 refresh 失败；
   - 登出/禁用/改密后 refresh 失败；
   - 旧会话 12 小时行为不变；
   - token 响应 `expires_in` 等于实际 access 寿命。
4. 保留中心控制台 12 小时测试。

**验证：** 相关测试文件通过。

## T14: 全量验证

**依赖：** T1–T13

**步骤：**
1. `cargo fmt --check`。
2. `cargo clippy --package yufu --all-targets`（如项目已有配置）。
3. 运行 yufu 单元测试与相关路由集成测试。
4. 检查 `git diff` 无临时文件、无遗漏字段。

**验证：** 命令输出无错误；测试通过。

## 执行顺序

```text
T1 → T2 → T3 → T6 → T7 → T8 → T9 → T10 → T11 → T13 → T14
                ↘ T4 → T5 ↗
T12（可在 T1 后并行）
```
