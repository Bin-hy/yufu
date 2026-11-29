# 原生客户端 Loopback 动态端口 Plan

> 状态：已批准（2026-11-29）
> 对应 spec：`docs/specs/native-loopback-redirect/spec.md`

## 架构概览

本次改动集中在身份领域层与授权服务，不涉及数据库结构：

1. **领域层**新增 `ClientKind::Native`，并让 `EnvironmentConfig` 成为“回调地址是否可信”的唯一判定入口。判定规则需要客户端类型，因此匹配逻辑从 `ExactRedirectUri` 自身上移到配置层。
2. **授权服务**在解析请求后返回一个“已解析的回跳地址”（携带请求里的实际端口），后续成功与错误响应都回跳该地址；不能再用注册模板，否则桌面应用会被重定向到错误端口。
3. **令牌与登出**复用同一套配置匹配，端口无关规则自动生效。
4. **读模型与控制台**补齐新类型：工作区类型改为从配置 payload 读取（`public_client` 布尔值无法区分 SPA 与 Native），前端增加类型选项、校验与提示。

## 核心数据结构

### ClientKind

```rust
pub enum ClientKind {
    ServerWeb,
    BrowserSpa,
    Native, // 序列化为 "native"
}

impl ClientKind {
    /// BrowserSpa 与 Native 都是公开客户端，必须 PKCE。
    pub fn requires_pkce(self) -> bool {
        matches!(self, Self::BrowserSpa | Self::Native)
    }
    pub fn permits_client_secret(self) -> bool;          // 保持：仅 ServerWeb
    pub fn permits_introspection_reader(self) -> bool;   // 保持：ServerWeb | BrowserSpa
}
```

### 回调地址

```rust
/// 注册值原样保存；匹配规则由配置层按客户端类型决定。
pub struct ExactRedirectUri(String);

impl ExactRedirectUri {
    pub fn parse(
        value: impl Into<String>,
        environment: AppEnvironmentKind,
        client_kind: ClientKind,
    ) -> Result<Self, IdentityError>;

    /// 逐字符相等。
    pub fn matches(&self, candidate: &str) -> bool;

    /// 端口无关匹配：仅当注册值是 http + 回环主机时成立。
    /// 解析候选地址后比较 scheme/host/path/query，忽略端口；
    /// 候选含 userinfo、fragment、空白、控制字符、* 或 \ 时拒绝。
    pub fn matches_loopback(&self, candidate: &str) -> bool;
}

/// 已通过注册校验的运行时回跳地址，构造后不可伪造。
pub struct ResolvedRedirectUri(String);
```

```rust
impl EnvironmentConfig {
    /// 精确匹配，或 Native 类型下的 loopback 端口无关匹配。
    pub fn accepts_redirect(&self, value: &str) -> bool;
    pub fn accepts_logout_redirect(&self, value: &str) -> bool;

    /// 返回请求中的实际 URI（含端口），仅当匹配成功。
    pub fn resolve_redirect(&self, value: &str) -> Option<ResolvedRedirectUri>;
}
```

### 授权响应

```rust
pub struct ValidatedAuthorizationResponse {
    pub(crate) redirect_uri: ResolvedRedirectUri, // 原 ExactRedirectUri
    pub(crate) code: IssuedSecret,
    pub(crate) state: String,
}
pub struct ValidatedAuthorizationError {
    pub(crate) redirect_uri: ResolvedRedirectUri, // 原 ExactRedirectUri
    ...
}
```

## 模块设计

### `yufu/src/domain/identity/application.rs`

**职责：** 类型定义、注册校验、匹配规则。

- `ClientKind` 增加 `Native` 与 `requires_pkce()`。
- 抽出 `parse_uri_syntax(value) -> Url`：保留现有长度、空白、控制字符、`*`、`\`、`#`、userinfo、fragment、host 必填检查。
- `parse_http_uri(value, environment)` 复用语法检查，保持 https / 开发环境 loopback http 规则不变（`LaunchUrl`、`ExactOrigin`、`ApprovedDeliveryUri` 继续使用）。
- 新增 `parse_redirect_uri(value, environment, kind)`：
  - `https` 一律允许；
  - `http` 要求回环主机，且满足 `environment == Development || kind == Native`；
  - `kind == Native && environment == Production` 时拒绝 `localhost`，只接受 IPv4 回环与 `[::1]`；
  - 其他 scheme 拒绝。
- `ExactRedirectUri::parse` 增加 `client_kind` 参数并调用上述函数；`matches_loopback` 按上节实现。
- `EnvironmentConfig::accepts_redirect` / `accepts_logout_redirect` 改为：精确匹配，或 `client_kind == Native && uri.matches_loopback(value)`。
- 新增 `EnvironmentConfig::resolve_redirect`。
- `EnvironmentConfigInput::validate` 把 `self.client_kind` 传入两个回调列表的解析；Native 的 `browser_origins` 仍由现有 `else if !browser_origins.is_empty()` 分支拒绝。

### `yufu/src/domain/identity/session.rs`

**职责：** 授权结果类型。

- 新增（或从 `application.rs` 引入）`ResolvedRedirectUri`，仅提供 `trusted(value)` 构造与 `as_str`。
- `ValidatedAuthorizationResponse`、`ValidatedAuthorizationError` 的 `redirect_uri` 字段改为 `ResolvedRedirectUri`；`into_redirect()` 逻辑不变。

### `yufu/src/service/identity/authorization.rs`

**职责：** 授权流程。

- `trusted_redirect` 改为：找到匹配的注册 URI 后，返回 `ResolvedRedirectUri::trusted(请求中的 redirect_uri)`，而不是注册值。
- `inspect` / `authorize` 的 PKCE 判断改用 `client_kind.requires_pkce()`。
- `AuthorizationUnit::issue` 与 `protocol_error` 的 `redirect` 参数改为 `ResolvedRedirectUri`。

### `yufu/src/service/identity/protocol.rs`

- 令牌兑换的 PKCE 强制条件改用 `requires_pkce()`（第 487 行附近），其余逻辑不变。
- `validate_protocol_origin` 保持只认 SPA origins，Native 自动不可用 CORS。

### `yufu/src/service/identity/logout.rs`

- `registered_redirect` 从字符串全等改为 `target.config.accepts_logout_redirect(uri)`，回跳目标仍使用请求值。

### `yufu/src/service/identity/repository_workspace.rs`

- `primary_client_kind` 改为读取已解析的 `config.client_kind`，不再由 `public_client` 布尔值推导（否则 Native 会被误报为 SPA）。

### 前端 `web/`

- `api/type.ts`：`ClientKind` 增加 `'native'`。
- `api/validation.ts`：`uriIssue` 增加客户端类型参数；Native 在生产环境允许 `http` + 回环主机、拒绝 `localhost`，其余类型规则不变；回调地址与登出地址传入类型，`launch_url` 与 backchannel 保持原规则。
- `components/config-editor.vue`：类型下拉增加“桌面/CLI 原生（S256 PKCE，无客户端密钥）”；切换类型时对非 SPA 清空 `browser_origins`；回调提示文案按类型与环境区分。
- `views/apps.vue`：类型标签增加 Native；创建页类型摘要同步。
- `views/app-detail.vue`：客户端类型字段展示无需改动（字段标签通用）。

## 模块交互

**授权（成功）：**

1. 控制台以 `native` 注册 `http://127.0.0.1/cb`，配置校验允许生产环境 http 回环。
2. 桌面应用启动后监听临时端口，带 `redirect_uri=http://127.0.0.1:53421/cb`、`code_challenge` 发起授权。
3. 授权服务用 `resolve_redirect` 找到注册模板并生成 `ResolvedRedirectUri`（实际端口 53421），PKCE 由 `requires_pkce()` 强制。
4. 授权码记录中保存请求的完整 URI（含端口）。
5. 成功响应 `302` 到 `http://127.0.0.1:53421/cb?code=...&state=...`。

**令牌兑换：** 客户端回传同一 URI 与 `code_verifier`，无 secret；`accepts_redirect` 的端口无关匹配通过，并与授权码记录逐字符比较。

**登出：** 请求携带 `post_logout_redirect_uri=http://127.0.0.1:53421/bye`，`accepts_logout_redirect` 端口无关匹配通过，回跳请求值。

## 文件组织

```
yufu/src/
├── domain/identity/
│   ├── application.rs        — ClientKind::Native、回调解析、匹配、resolve_redirect
│   └── session.rs            — ResolvedRedirectUri、授权响应字段
├── service/identity/
│   ├── authorization.rs      — trusted_redirect 返回运行时 URI、PKCE 判断
│   ├── protocol.rs           — 令牌兑换 PKCE 判断
│   ├── logout.rs             — 登出回跳匹配
│   └── repository_workspace.rs — primary_client_kind 读 payload
web/src/pages/developer/
├── api/type.ts               — ClientKind 联合类型
├── api/validation.ts         — Native 回环校验
├── components/config-editor.vue — 类型选项、提示、origins 清理
└── views/apps.vue            — 类型标签与摘要
tests/yufu/routes/
├── identity_authorization.rs — 动态端口完整流程
├── identity_logout.rs        — 登出动态端口
└── identity_developer.rs     — 创建 native 应用、拒绝 origins
web/tests/unit/
└── developer-validation.test.ts — 前端校验用例
```

## 技术决策

| 决策点 | 选择 | 理由 |
|--------|------|------|
| 客户端建模 | 新增 `ClientKind::Native`，而不是给 SPA 加开关 | SPA 安全模型（Origin/CORS）与原生客户端不同；复用会放行不该有的 Origin 配置 |
| 匹配实现 | 解析 URL 后逐组件比较，不用字符串前缀/端口剥离 | 避免 `127.0.0.1.evil` 之类前缀绕过；query、userinfo、fragment 都能严格拒绝 |
| 端口无关规则归属 | `EnvironmentConfig` 判定，`ExactRedirectUri` 只保存原值 | 规则依赖客户端类型；注册串序列化/读模型不引入新字段，避免持久化格式变化 |
| 成功回跳目标 | 请求中的实际 URI | 注册模板不带端口，回跳模板会打到 80 端口；这是动态端口能否可用的关键 |
| 生产环境 `localhost` | 拒绝，只接受 `127.0.0.0/8` 与 `::1` | RFC 8252 推荐 IP 字面量，避免 hosts 文件重绑定 |
| `https` loopback | 允许注册，但端口精确匹配 | 端口放宽只覆盖 RFC 8252 定义的 http loopback 场景 |
| 数据库 | 无迁移 | `client_kind` 存在配置 payload；`public_client` 列已能表达“公开客户端” |
| 旧客户端兼容 | 规则只对 `Native + http + loopback` 生效 | ServerWeb/SPA 的匹配与校验路径不变 |

## Spec 覆盖

| 需求 | 实现位置 |
|------|----------|
| F1 类型与控制台 | `ClientKind::Native`、`permits_*`、前端类型与下拉 |
| F2 注册规则 | `parse_redirect_uri`、`EnvironmentConfigInput::validate`、前端 `uriIssue` |
| F3 授权匹配 | `accepts_redirect`、`resolve_redirect`、`trusted_redirect` |
| F4 令牌兑换 | `requires_pkce`、现有 `accepts_redirect` 与 redirect/verifier 校验 |
| F5 登出 | `accepts_logout_redirect`、`logout::registered_redirect` |
| F6 控制台一致性 | `validation.ts`、`config-editor.vue`、`apps.vue` |
