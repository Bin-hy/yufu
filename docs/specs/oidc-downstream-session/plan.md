# 下游 OIDC 会话寿命解耦 Plan

## 架构概览

改动集中在 yufu 的 OIDC 令牌生命周期，不触碰 Outline、不改变中心浏览器 SSO 会话：

- **配置层**：新增下游令牌族的绝对寿命配置；空闲寿命复用现有 OIDC refresh 配置。
- **时间精度**：所有写入 `security_credential.expires_at` 的到期时间向下取整到秒，复用现有 `seconds()` 校验；`security_session.token_expires_at` 同样取整。
- **身份域**：把“SSO 根会话必须未过期”的校验拆成两种策略——浏览器授权仍要求实时 SSO，令牌校验/刷新只要求 SSO 根未吊销且账号仍有效。
- **安全生命周期**：首次授权时把令牌族的绝对到期时间写入 `security_session`；刷新时按空闲窗口滑动，并受绝对上限约束。
- **身份仓储**：加载令牌快照时使用令牌族绝对到期时间，而不是 SSO 根会话到期时间；新增“令牌校验用”的准入评估。
- **协议层**：受管/旧版 OIDC 两条签发与刷新路径都使用同一套空闲 + 绝对语义；token 响应返回实际签发的 access token 寿命。

## 核心数据结构

### `Oidc`（`yufu/src/config.rs`）

```rust
pub struct Oidc {
    // 已有字段...
    /// 下游 OIDC refresh token 族从首次授权起的绝对寿命（秒）。
    /// 默认 90 天；必须大于等于空闲寿命。
    #[serde(default)]
    pub refresh_token_max_lifetime_seconds: Option<i64>,
}
```

默认值常量：`DEFAULT_OIDC_REFRESH_MAX_LIFETIME_SECONDS = 90 * 86_400`。

### `security_session.token_expires_at`（新列）

- 类型：`BIGINT NULL`，毫秒时间戳。
- 含义：该 OIDC 令牌族从首次授权起的绝对到期时间。
- `NULL` 表示变更前创建的会话；读取时回退到 `identity_sso_session.expires_at`，保持旧行为（12 小时）。

### `SessionTokenConfig`（`yufu/src/service/security/lifecycle.rs`）

```rust
pub struct SessionTokenConfig {
    pub issuer: String,
    pub access_ttl_seconds: u64,
    pub refresh_ttl_seconds: u64,              // 空闲寿命（滑动）
    pub refresh_max_lifetime_seconds: Option<u64>, // 绝对寿命上限
}
```

- OIDC 路径设为 `Some(oidc_refresh_token_max_lifetime_seconds)`。
- 本地账号路径设为 `None`，保持现有行为。

### `SessionMint` / `SessionRegistration`（`yufu/src/service/security/lifecycle.rs`、`repository.rs`）

两者新增：

```rust
token_expires_at: Option<u64>, // 新令牌族的绝对到期时间（毫秒）
```

- `SessionMint` 用于 `mint_session_pair` 的旧版/本地路径。
- `SessionRegistration` 用于写入 `security_session.token_expires_at`；仅在 `new_roots = true` 时生效。
- 刷新（`new_roots = false`）不修改会话行，绝对到期时间保持不变。

### `IdentitySessionState` / `IdentityTokenContext`

`root_expires_at` 重命名为 `token_expires_at`，语义改为“OIDC 令牌族绝对到期时间”：

```rust
pub struct IdentitySessionState {
    pub token_expires_at: u64,
    pub managed: Option<IdentityTokenContext>,
}

pub struct IdentityTokenContext {
    pub admission: ManagedAdmission,
    pub client_id: String,
    pub protocol_sid: Uuid,
    pub nonce: Option<String>,
    pub token_expires_at: u64,
}
```

`IdentityTokenContext::expiry_seconds` 不再检查 SSO 根会话；只检查 `auth_time <= now`、`now < token_expires_at`，并把到期时间钳制到 `token_expires_at`。

### `BrowserSessionSnapshot`（`yufu/src/domain/identity/session.rs`）

新增：

```rust
pub fn validate_for_token_family(
    &self,
    account: &AccountSnapshot,
    now_millis: u64,
) -> Result<(), IdentityError>
```

与现有 `validate` 相同，但**不检查 `now >= expires_at`**；其余条件保留：

- 账号启用、`revoked_at` 为空
- `authenticated_at <= now`
- `expires_at > authenticated_at`
- `user_id`、principal、`auth_epoch` 匹配

### `RootFreshness` / `AdmissionInput`（`yufu/src/domain/identity/admission.rs`）

新增：

```rust
pub enum RootFreshness {
    Live,        // 浏览器授权：SSO 根必须未过期
    TokenFamily, // 令牌校验/刷新：只要求未吊销且账号有效
}
```

`AdmissionInput` 增加 `root_freshness: RootFreshness`；`evaluate_admission` 根据它选择 `root.validate` 或 `root.validate_for_token_family`。

## 模块设计

### 配置与校验（`config.rs`、`config_identity.rs`、`lib.rs`）

- 解析并默认 `refresh_token_max_lifetime_seconds = 90 天`。
- `Config`/`AppState` 提供：
  - `oidc_refresh_token_idle_ttl()`：现有 refresh 配置，缺省跟随 `auth.refresh_exp_seconds`。
  - `oidc_refresh_token_max_ttl()`：新配置，缺省 90 天。
- `validate_identity_policy` 增加：
  - 空闲寿命 > 0；
  - 绝对寿命 >= 空闲寿命，且 <= 365 天；
  - `oidc.access_token_expire_seconds` 与 `identity.access_token_ttl_seconds` 都 > 0 且 <= 绝对寿命（access token 可以长于空闲 refresh 窗口）。
- 越界配置拒绝启动，给出明确错误。

### 迁移与实体（`migration/`、`entity/security_session.rs`）

新增迁移 `m20261204_000001_oidc_downstream_lifetime.rs`：

```sql
ALTER TABLE security_session
    ADD COLUMN token_expires_at BIGINT
    CHECK (token_expires_at IS NULL OR token_expires_at > created_at);
```

回滚删除该列。`security_session::Model` 增加 `token_expires_at: Option<i64>`。

### 身份仓储（`repository_identity.rs`、`repository_pg.rs`、`repository_session.rs`）

`identity_session_state(session, credential)` 调整：

1. 保留 `identity_sso_session`、账号、RP 会话、admission 的加载和绑定校验。
2. 用 `root.validate_for_token_family(account, now)` 替换 `root.validate`。
3. 计算 `token_expires_at = session.token_expires_at.unwrap_or(root.expires_at)`。
4. 受管分支的 `IdentityTokenContext` 使用该值。
5. `IdentitySessionState` 返回该值。

`PgIdentityRepository` 新增：

```rust
pub(crate) async fn current_identity_admission_for_token(
    &self,
    query: &AdmissionQuery,
) -> Result<ManagedAdmission, IdentityError>;
```

内部调用 `current_identity_admission_with_initial(..., RootFreshness::TokenFamily)`；现有 `current_identity_admission` 保持 `Live`。`identity_session_state` 改用令牌版本。

`AttachIdentitySession` 的 SQL 把凭证上限从 SSO 根改为
`COALESCE(security_session.token_expires_at, root.expires_at)`。否则空闲 7 天的
refresh token 会超过 12 小时 SSO 根，首次登录绑定会返回冲突。

### 安全生命周期（`lifecycle.rs`、`lifecycle_identity.rs`）

#### 首次授权（受管）

`issue_identity_session_in_transaction`：

- `absolute = at + config.refresh_max_lifetime_seconds`
- `idle = at + config.refresh_ttl_seconds`，并钳制到 `absolute`
- `claims.exp = min(iat + config.access_ttl_seconds, absolute/1000)`
- `SessionRegistration { refresh_expires_at: idle, token_expires_at: Some(absolute), new_roots: true, ... }`
- 克隆 `IdentityTokenContext`，把 `token_expires_at` 设为 `absolute` 后再签 id_token。

#### 刷新（受管）

`rotate_identity_refresh_in_transaction`：

- `absolute = session.token_expires_at.unwrap_or(context.token_expires_at)`
- `idle = min(at + config.refresh_ttl_seconds * 1000, absolute)`
- `claims.exp = min(iat + config.access_ttl_seconds, absolute/1000)`
- `refresh_expires_at = idle`
- 新 `SessionRegistration` 的 `token_expires_at = None`（会话不变）
- 若 `at >= absolute`，返回 `invalid_grant`。

#### 旧版 OIDC 路径

`consume_authorization_code`：

- `absolute = at + config.refresh_max_lifetime_seconds.unwrap_or(config.refresh_ttl_seconds)`
- 传 `SessionMint { root_expires_at: Some(absolute), token_expires_at: Some(absolute), new_roots: true }`。

`rotate_refresh_once`：

- `absolute = snapshot.current.session.token_expires_at`（旧会话为 `None`）
- `claims.exp = min(iat + access_ttl, absolute/1000)`（无 absolute 时不钳制，保持旧行为）
- `SessionMint.root_expires_at = absolute`，由 `mint_session_pair` 计算 `min(iat + refresh_ttl, absolute)`，实现滑动 + 绝对上限。

#### 校验函数

- `active_claims`：`identity.root_expires_at` → `identity.token_expires_at`。
- `status_for_snapshot`：父级到期时间使用 `identity.token_expires_at`。
- `identity_protocol_token_in_transaction`：validity 父级使用 `identity.token_expires_at`。
- `validate_refresh_roots` 不变，仍校验 grant/session/family/principal 绑定。

### 协议服务（`service/identity/protocol.rs`、`service/oidc.rs`、`service/user.rs`）

- `ProtocolService` 构造 `SessionTokenConfig`：
  - `access_ttl_seconds = identity.access_token_ttl_seconds`（受管路径保持现状，默认 300 秒）
  - `refresh_ttl_seconds = oidc_refresh_token_idle_ttl()`
  - `refresh_max_lifetime_seconds = Some(oidc_refresh_token_max_ttl())`
- `OidcService::session_lifecycle` 同样填充空闲/绝对寿命。
- `Service::local_lifecycle` 的绝对寿命为 `None`，本地令牌行为不变。
- `session_token_response` 的 `expires_in` 改为 `claims.exp - claims.iat`，返回实际签发的 access token 寿命，避免 Outline 记录错误的过期时间。
  - 受管 OIDC 默认仍为 300 秒；如果想用 1 小时，把 `[identity].access_token_ttl_seconds` 设为 3600 即可，无需改代码。

### 文档

- `conf/yufu.example.toml`、`deploy/docker/yufu.toml.example`、`.agents/skills/yufu-onboarding/assets/yufu.toml.tmpl`：新增 `refresh_token_max_lifetime_seconds = 7776000` 及注释。
- `website/src/content/docs/reference/configuration.mdx` 与英文版：
  - 说明 `refresh_token_expire_seconds` 是下游 refresh token 的**空闲滑动**寿命；
  - 新增 `refresh_token_max_lifetime_seconds`（默认 90 天）；
  - 说明它独立于 `[identity].sso_session_ttl_seconds`（12 小时）；
  - 说明登出/禁用/改密仍立即吊销下游令牌。

## 模块交互

### 首次登录

```text
浏览器 SSO（要求 live root）
  → 授权码
  → exchange：absolute = now + 90d，idle = now + 7d
  → security_session.token_expires_at = absolute
  → security_credential(refresh).expires_at = idle
  → access token exp = now + access_ttl（≤ absolute）
```

### 刷新（SSO 已过期也可以）

```text
refresh_token
  → 加载 security_session/credential/identity state
  → root.validate_for_token_family（跳过 expires_at）
  → current_identity_admission_for_token（仍检查应用/权限/账号/纪元）
  → absolute = session.token_expires_at（旧会话回退 SSO 根）
  → idle = min(now + 7d, absolute)
  → 新 refresh 行 expires_at = idle；access exp = min(now + access_ttl, absolute)
  → 旋转 refresh token，保留重放检测
```

### 访问令牌 / UserInfo

```text
access token
  → status_for_snapshot：exp ≤ identity.token_expires_at
  → 不再要求 SSO 根未过期
  → UserInfo 正常返回
```

### 显式吊销

现有 `revoke_identity_scope` 不变：

- 中心登出：按 `sso_session_id` 吊销 family、session、credential、RP 会话；
- 禁用/删除用户、改密：吊销用户全部会话并推进 auth epoch；
- 撤销应用/环境/同意、撤销 RP 会话：吊销对应 family/credential。
- 由于 `validate_for_token_family` 仍检查 `revoked_at`、账号启用和 auth epoch，解耦后这些路径仍然立即生效。

## 文件组织

```text
yufu/src/
├── config.rs                                  # Oidc 新配置字段与默认值
├── config_identity.rs                         # 寿命范围校验
├── lib.rs                                     # 配置读取辅助方法
├── domain/identity/
│   ├── session.rs                             # IdentityTokenContext.token_expires_at；validate_for_token_family
│   └── admission.rs                           # RootFreshness；evaluate_admission
├── entity/security_session.rs                 # token_expires_at 字段
├── migration/
│   ├── m20261204_000001_oidc_downstream_lifetime.rs
│   └── mod.rs                                 # 注册迁移
├── service/security/
│   ├── lifecycle.rs                           # SessionTokenConfig、SessionMint/Registration、旧版路径、active_claims/status
│   ├── lifecycle_identity.rs                  # 受管首次签发与刷新
│   ├── repository.rs                          # register_session_pair 写入 token_expires_at
│   └── repository_identity.rs                 # 令牌校验用根会话策略、token_expires_at
├── service/identity/
│   ├── protocol.rs                            # 传入空闲/绝对寿命
│   ├── repository_pg.rs                       # current_identity_admission_for_token
│   └── repository_authorization.rs            # IdentityTokenContext 构造（字段改名）
├── service/oidc.rs                            # SessionTokenConfig 绝对寿命
├── service/user.rs                            # 本地会话绝对寿命 None
└── route/oidc.rs                              # expires_in 返回实际签发寿命

conf/yufu.example.toml
deploy/docker/yufu.toml.example
.agents/skills/yufu-onboarding/assets/yufu.toml.tmpl
website/src/content/docs/reference/configuration.mdx
website/src/content/docs/en/reference/configuration.mdx

tests/yufu/routes/                          # 新增/调整 OIDC 生命周期集成测试
```

## 技术决策

| 决策点 | 选择 | 理由 |
| --- | --- | --- |
| 绝对到期时间存放位置 | 新增 `security_session.token_expires_at` | 会话行在刷新时不变；避免用 `created_at + 当前配置` 重算导致配置漂移；旧会话 `NULL` 可回退到 12 小时 |
| 旧令牌兼容 | `NULL` 回退 SSO 根到期时间 | 部署后旧受管令牌仍按 12 小时失效，重新登录一次获得新规则 |
| SSO 根过期后的校验 | 新增 `validate_for_token_family`，只跳过 `expires_at` | 保留吊销、禁用、auth epoch、principal 绑定等安全检查 |
| 准入评估 | 新增 `RootFreshness::TokenFamily` | 刷新仍检查应用/环境/权限/生成代，只放宽 SSO 根是否过期 |
| 空闲与绝对配置 | 复用 `oidc.refresh_token_expire_seconds` 作为空闲；新增 `refresh_token_max_lifetime_seconds` | 现有配置继续有效；绝对上限显式可控 |
| 受管 access token 时长 | 保持 `identity.access_token_ttl_seconds`（默认 300 秒），只修正 `expires_in` 上报 | 不扩大既有令牌寿命；修正 Outline 记录错误过期时间的问题 |
| 旧版 OIDC 路径 | 新会话写入绝对上限；旧会话无绝对上限 | 与旧版既有的 7 天滑动行为兼容；`refresh_max_lifetime_seconds = None` 表示维持旧行为 |
| Outline | 不改 | 通过标准 OIDC 刷新语义修复，客户端零改动 |

## 需求映射

| Spec | 实现位置 |
| --- | --- |
| F1 初始 7 天 / 90 天 | `issue_identity_session_in_transaction`、`consume_authorization_code`、迁移列 |
| F2 刷新滑动 7 天 | `rotate_identity_refresh_in_transaction`、`rotate_refresh_once` |
| F3 访问令牌不被 SSO 根截断 | `IdentityTokenContext::expiry_seconds`、`active_claims`、`status_for_snapshot` |
| F4 空闲/绝对过期返回 `invalid_grant` | refresh 行 `expires_at`、`active_claims`、`SecurityError::InvalidCredential` 映射 |
| F5 SSO 自然过期不杀下游令牌 | `validate_for_token_family`、`RootFreshness::TokenFamily` |
| F6 显式吊销仍立即生效 | 现有 `revoke_identity_scope` + 放宽后的根校验仍检查 `revoked_at`/enabled/epoch |
| F7 轮换与重放检测 | 现有 `consume_refresh_pair` / `revoke_refresh_family` 不变 |
| F8 旧令牌不迁移 | `token_expires_at` 可空 + 回退逻辑 |
| F9 可配置与范围校验 | `Oidc` 新字段 + `validate_identity_policy` |
| F10 文档 | 配置示例与中英文参考文档 |

## 兼容与迁移

- 迁移只加可空列，不重写存量数据；旧受管令牌按 12 小时失效。
- 部署后，Outline 用户需要重新登录一次，以取得新规则令牌；之后在 7 天空闲窗口内保持登录，最长 90 天。
- 中心控制台浏览器会话仍为 12 小时；`sso_session_ttl_seconds` 不变。
- 旧版 OIDC 客户端和本地账号令牌行为不变（本地路径 `refresh_max_lifetime_seconds = None`）。
- 不改变 OIDC 端点、scope、授权码、userinfo 的协议形态。

## 测试策略

### 单元测试

- `IdentityTokenContext::expiry_seconds`：超过 SSO 根但未超过令牌族绝对到期时仍签发；超过绝对到期时拒绝。
- `BrowserSessionSnapshot::validate_for_token_family`：过期 SSO 根通过；吊销、禁用、auth epoch 变化仍拒绝。
- `active_claims` / `status_for_snapshot`：`token_expires_at` 取代 SSO 根；旧会话回退逻辑。
- `evaluate_admission`：`Live` 与 `TokenFamily` 两种策略的差异。
- 配置校验：空闲 > 绝对、绝对超过 365 天、access > idle 均拒绝。

### 集成测试（`tests/yufu/routes/`）

- 受管 OIDC 登录后推进 13 小时：refresh 成功，userinfo 成功（覆盖 F5）。
- 推进超过 7 天空闲：refresh 返回 `invalid_grant`（覆盖 F4）。
- 通过周期刷新推进超过 90 天：下一次 refresh 返回 `invalid_grant`（覆盖 F1/F2/F4）。
- 中心登出、禁用用户、改密后 refresh 失败（覆盖 F6）。
- 重放旧 refresh token 触发 family 吊销（覆盖 F7）。
- 旧会话（`token_expires_at = NULL`）在 12 小时后仍按旧行为失效（覆盖 F8）。
- 中心控制台 12 小时会话测试保持通过（覆盖 N1）。
- token 响应 `expires_in` 等于实际 access token 寿命。

## 风险与边界

- **SSO 会话自然过期不再吊销下游令牌**：这是本次有意改变；显式登出/禁用/改密仍立即吊销，需在文档中写清。
- **旧会话一次性重登**：迁移后 Outline 用户需重新登录一次，无法避免。
- **时钟与溢出**：所有时间加法使用 checked 运算；安全时钟故障仍拒绝请求，不降级。
- **多实例并发刷新**：现有 refresh 旋转与重放检测不变；Outline 的并发校验仍可能触发重放吊销，但本次不扩大该风险。
- **访问令牌时长差异**：受管 OIDC 默认 300 秒，`[oidc].access_token_expire_seconds` 只影响旧版路径；本次修正响应上报，不改变实际时长。
