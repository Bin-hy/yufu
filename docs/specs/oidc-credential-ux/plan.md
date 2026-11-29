# OIDC 接入凭据体验重构 Plan

> 对应 Spec：`docs/specs/oidc-credential-ux/spec.md`
> 状态：已批准并实施（2026-11-29）

## 架构概览

本次改动集中在“应用详情 + 注册成功页”，不新增后端秘密回看能力，也不改变 OIDC 协议。

- **后端**：沿用现有环境密钥重置、reader 创建/重置/启停接口；在应用详情与 reader 列表响应中补充 `secret_configured`、`secret_updated_at`、`updated_at` 等状态字段。没有新表、没有新秘密读取接口。
- **前端**：把应用详情里的两个分散入口合并为“接入凭据”区，拆成两个卡片：
  - `ClientSecretCard`：服务端 Web 客户端密钥；
  - `IntrospectionCredentialCard`：默认/附加 API 内省凭据。
- **交接**：新增 `CredentialHandoffDrawer`，同时服务应用详情重置/创建与应用注册成功回执；秘密只保存在组件内存，关闭即清除。
- **状态**：默认内省凭据由前端根据“最早创建、启用、Audience 与当前生效配置一致”计算，不新增数据库默认标记。

```text
应用详情 / 注册成功页
  ├─ ClientSecretCard ── 重置 ──┐
  ├─ IntrospectionCredentialCard ── 创建/重置 ──┤
  └─ 注册回执 secrets ─────────────────────────┤
                                                ▼
                                   CredentialHandoffDrawer
                                   ├─ 复制
                                   ├─ 下载 .env
                                   ├─ 我已安全保存
                                   └─ 放弃并关闭（二次确认）
```

## 核心数据结构

### 后端增量字段

```rust
pub struct EnvironmentWorkspace {
    // ...existing fields...
    pub secret_revision: u64,
    pub secret_configured: bool,
    /// Last client-secret rotation, epoch seconds.
    pub secret_updated_at: Option<u64>,
}

pub struct ReaderSummary {
    pub id: Uuid,
    pub reader_id: String,
    pub environment_id: Uuid,
    pub approved_audience: String,
    pub enabled: bool,
    pub revision: u64,
    /// Creation time, epoch seconds.
    pub created_at: u64,
    /// Last secret rotation or enable/disable change, epoch seconds.
    pub updated_at: u64,
}
```

- `secret_configured = client_secret_hash IS NOT NULL AND client_secret_hash <> ''`。
- `secret_updated_at` 来自 `oauth_client.update_time`，转换为 epoch 秒；SPA 仍返回该时间，但前端按“不适用”展示。
- `updated_at` 来自 `identity_introspection_reader.updated_at`，转换为 epoch 秒；现有 `created_at` 同步从毫秒归一为秒（当前前端只用于排序，未展示）。
- 所有新增字段都是向后兼容的增量字段，不改现有请求/响应语义。

### 前端类型

```ts
export interface Environment {
    // ...existing fields...
    secret_configured: boolean
    secret_updated_at: number | null
}

export interface Reader {
    // ...existing fields...
    updated_at: number
}
```

### 交接数据

```ts
export type HandoffKind = 'client_secret' | 'reader_secret'

export interface HandoffItem {
    id: string
    kind: HandoffKind
    environmentId: string
    environmentKind: 'development' | 'production'
    label: string
    secret: string
    clientId?: string
    readerId?: string
    audience?: string
    env: Record<string, string>
}
```

- `env` 直接保存该条秘密对应的变量名与值，例如：
  - 客户端密钥：`{ ISSUER, CLIENT_ID, CLIENT_SECRET }`
  - 内省凭据：`{ ISSUER, READER_CLIENT_ID, READER_CLIENT_SECRET }`
- `id` 只用于前端渲染 key，不写入 URL 或存储。

## 模块设计

### 后端：环境密钥状态

**改动文件：** `yufu/src/service/identity/repository.rs`、`repository_workspace.rs`、`repository_application.rs`、`repository_access_directory.rs`（若共享查询）

- 在 `identity_application_workspace` 的环境查询中补充：
  - `c.client_secret_hash IS NOT NULL AND c.client_secret_hash <> '' AS secret_configured`
  - `(EXTRACT(EPOCH FROM c.update_time) * 1000)::bigint AS secret_updated_at_ms`
- 映射时转换为秒：`secret_updated_at = secret_updated_at_ms / 1000`。
- 若时间解析失败，返回 `DependencyUnavailable`；不把失败静默成 `null`。
- 不返回 secret hash 或明文。

### 后端：Reader 时间字段

**改动文件：** `yufu/src/service/identity/repository.rs`、`repository_workspace.rs`

- `ReaderSummary` 增加 `updated_at`。
- `identity_reader_summaries` 查询增加 `updated_at`，映射为秒。
- 现有 `ReaderPage`/route 不需要改签名。

### 前端：ClientSecretCard

**新文件：** `web/src/pages/developer/components/client-secret-card.vue`

**职责：** 展示当前环境客户端密钥状态与操作。

**Props：**

```ts
{
  environment: Environment
  issuer: string
  pending: boolean
}
```

**Emits：**

```ts
{
  reset: []
  copyClientId: [value: string]
}
```

**展示与交互：**

- 服务端 Web：
  - Client ID + 复制；
  - 状态徽章：`已配置` / `未配置`；
  - 最后重置时间（`secret_updated_at`）与签发序号（`secret_revision`）；
  - “重置客户端密钥”按钮，点击由父组件执行确认与写入。
- 浏览器 SPA：
  - 显示“不适用”，说明使用 S256 PKCE，无客户端密钥；
  - 不显示重置按钮。
- 说明文案：谁使用、放 `CLIENT_SECRET`、浏览器不可保存。
- 文档链接指向接入文档。

### 前端：IntrospectionCredentialCard

**新文件：** `web/src/pages/developer/components/introspection-credential-card.vue`

**职责：** 展示默认与附加内省凭据，管理创建/重置/启停。

**Props：**

```ts
{
  readers: Reader[]
  activeAudience: string | null
  pending: boolean
}
```

**Emits：**

```ts
{
  create: []
  reset: [reader: Reader]
  toggle: [reader: Reader]
  copyReaderId: [reader: Reader]
}
```

**默认凭据计算（父组件或组件内）：**

```ts
const matching = readers
    .filter((reader) => reader.enabled && reader.approved_audience === activeAudience)
    .sort((a, b) => a.created_at - b.created_at)
const defaultReader = matching[0] ?? null
const additional = readers.filter((reader) => reader.id !== defaultReader?.id)
```

- 无生效配置：卡片显示“先完成生效配置后才能创建内省凭据”，创建按钮禁用。
- 无匹配凭据：显示“尚未创建”，提供“创建默认凭据”。
- 有默认：标记“默认”，展示凭据 ID、Audience、最后重置时间、复制 ID、重置、停用。
- 附加凭据：标记“附加”，同一行操作；按创建时间排序。
- Audience 不匹配：标记“Audience 已变更，需要重建”，不参与默认选择；提供“用当前 Audience 重建”。
- 说明文案：谁使用、放 `READER_CLIENT_ID` / `READER_CLIENT_SECRET`、浏览器不可保存。

### 前端：CredentialHandoffDrawer

**新文件：** `web/src/pages/developer/components/credential-handoff-drawer.vue`

**职责：** 一次性展示秘密，阻止误关，支持复制与下载。

**Props：**

```ts
{
  open: boolean
  items: HandoffItem[]
  issuer: string
}
```

**Emits：**

```ts
{
  'update:open': [value: boolean]
  closed: []
}
```

**行为：**

- 使用 `UiDialog` 的 `side` 抽屉模式，`hideFooter` 后自定义底部：
  - 主按钮“我已安全保存”：仅当 `acknowledged` 为 true 可用；点击关闭并 emit `closed`。
  - 次按钮“放弃并关闭”：先 `showModal` 二次确认“关闭后密钥永久丢失”，确认后关闭并 emit `closed`。
  - `before-close`：未确认时阻止直接关闭，提示勾选或放弃。
- 每个 item 展示：
  - 类型、环境、Client ID/Reader ID、Audience；
  - secret 明文 + 复制；
  - “下载 .env”按钮，文件名如 `yufu-development-client-secret.env`。
- 顶部统一警告：“仅此次展示；关闭后无法再次查看，丢失只能重置。”
- 下载内容按 item 生成，包含 `ISSUER` 与对应变量；不写 `READER_*` 到客户端密钥文件，也不写 `CLIENT_*` 到内省凭据文件。
- 关闭时清空父组件持有的 items；组件本身不持久化。
- 刷新页面后不会恢复秘密。

### 前端：应用详情整合

**改动文件：** `web/src/pages/developer/views/app-detail.vue`

- 删除顶部 `shownSecret` 面板。
- 保留“标准接入配置”作为只读信息（Issuer、Discovery、生效范围、Audience），移除其中的“重置本环境客户端密钥”按钮。
- 新增 `id="credentials"` 的“接入凭据”区，包含两个卡片。
- 继续通过 `getReaders(administrator, id, selected, signal, after)` 获取当前环境凭据；请求 `limit=50`，确保默认凭据在首页。
- 重置客户端密钥：
  - 先确认“旧密钥立即失效”；
  - 调现有环境 secret reset；
  - 把返回的 `client_secret` 转成 `HandoffItem(kind='client_secret')`；
  - 刷新应用详情，更新状态与最后重置时间。
- 创建内省凭据：
  - 使用 `env.active_config.access_audience` 作为 audience；
  - 调现有 reader create；
  - 把返回的 `secret` 转成 `HandoffItem(kind='reader_secret')`；
  - 刷新 readers。
- 重置内省凭据：
  - 调现有 reader change（`reset_secret: true`）；
  - 用 `reader.approved_audience` 构造交接项；
  - 刷新 readers。
- 启停内省凭据：
  - 调现有 reader change（`enabled: !reader.enabled`, `reset_secret: false`）；
  - 不进入交接；刷新 readers 后默认标记自动移动。
- 失败处理：
  - 冲突提示重新加载；保留当前环境与滚动位置；
  - 交接抽屉已打开时发生刷新失败，不清空秘密，先让用户保存。

### 前端：注册成功页整合

**改动文件：** `web/src/pages/developer/views/apps.vue`

- 注册回执不再内联明文，改为：
  - 显示“已生成 N 个客户端密钥，仅此一次展示”；
  - “保存接入凭据”按钮打开 `CredentialHandoffDrawer`；
  - 浏览器 SPA 显示“无客户端密钥”。
- 回执增加“API 内省凭据”提示：
  - “如后端需要校验访问令牌，请创建 API 内省凭据”；
  - 按钮跳转到对应应用详情 `#credentials`。
- 关闭交接抽屉后，回执显示“密钥已隐藏；丢失可在应用详情重置”。
- 不改变注册请求/回执协议。

### 前端：通用复制/下载

- 复用现有 `emitToast` 复制模式。
- 下载使用 Blob + 临时 `<a>`，下载后不保留 URL。
- 所有秘密字符串不做 `console.log`、不写入 `localStorage`/`sessionStorage`/URL。

## 模块交互

### 重置客户端密钥

1. 用户在 `ClientSecretCard` 点击重置。
2. 父组件确认旧密钥失效。
3. 调现有环境 secret reset，携带 `expected_revision` 与幂等键。
4. 成功：用返回的 `client_secret` 构造交接项，打开抽屉；刷新应用详情。
5. 关闭抽屉：清空交接项；卡片显示新的最后重置时间。

### 创建/重置内省凭据

1. 用户在 `IntrospectionCredentialCard` 点击创建/重置。
2. 父组件使用当前 `active_config.access_audience` 或目标 reader 的 audience。
3. 调现有 reader create/change，携带幂等键与 revision。
4. 成功：用返回的 `reader_id`/`secret` 构造交接项，打开抽屉；刷新 readers。
5. 关闭抽屉：清空交接项；默认凭据标记按最新列表重新计算。

### 注册成功

1. 注册回执返回开发/生产客户端密钥。
2. 页面构造 `HandoffItem[]`，打开抽屉。
3. 用户复制/下载并确认保存。
4. 页面提示创建内省凭据的下一步；链接到应用详情 `#credentials`。

## 文件组织

```text
yufu/src/
├── service/identity/
│   ├── repository.rs                  — EnvironmentWorkspace / ReaderSummary 字段
│   ├── repository_workspace.rs        — 环境 client 状态、reader updated_at 查询
│   └── repository_application.rs      — 如共享环境查询则同步
└── (无新路由/迁移)

web/src/
├── pages/developer/
│   ├── api/type.ts                    — Environment/Reader 新字段
│   ├── api/index.ts                   — getReaders 支持 limit=50
│   ├── components/
│   │   ├── client-secret-card.vue
│   │   ├── introspection-credential-card.vue
│   │   └── credential-handoff-drawer.vue
│   └── views/
│       ├── app-detail.vue             — 接入凭据区整合
│       └── apps.vue                   — 注册回执交接与下一步
└── lib/
    └── credential-handoff.ts          — HandoffItem 构造与 .env 内容生成（纯函数）

web/tests/unit/
├── credential-handoff.test.ts         — 抽屉关闭约束、复制/下载内容
├── credential-cards.test.ts           — SPA/服务端、默认/附加、Audience 变更
└── approval-snapshot.test.ts          — 更新 Environment fixture 新字段

tests/yufu/routes/
└── identity_developer.rs / identity_reader.rs — 断言新增状态/时间字段
```

## 技术决策

| 决策点 | 选择 | 理由 |
|---|---|---|
| 凭据入口 | 应用详情内统一区 | 用户已确认；保持应用上下文，避免新增导航 |
| 默认凭据 | 前端按“最早创建、启用、Audience 匹配”计算 | 不新增数据库字段；与现有 reader 模型兼容 |
| 多凭据 | 保留 reader 列表，默认/附加标识 | 不改后端模型，同时让普通用户只感知一个默认凭据 |
| 时间字段 | 后端统一返回 epoch 秒 | 与现有前端时间展示一致；避免毫秒/秒混用 |
| 秘密状态 | 只返回 `secret_configured` + 时间 + revision | 不返回 hash/明文，保持“只展示一次” |
| 交接组件 | 独立抽屉，应用详情与注册回执共用 | 统一关闭约束、复制/下载与警告文案 |
| 下载粒度 | 每个秘密单独 `.env` | 避免开发/生产、client/reader 变量混在同一文件 |
| 注册流程 | 不在注册时自动创建 reader | 避免为不需要内省的应用生成多余秘密；成功后显式引导 |
| 文档变量名 | `CLIENT_ID/CLIENT_SECRET`、`READER_CLIENT_ID/READER_CLIENT_SECRET`、`ISSUER` | 与现有接入文档一致 |

## Spec 覆盖

| Spec | 实现位置 |
|---|---|
| F1 统一接入凭据区 | `app-detail.vue` + 两个卡片组件 |
| F2 客户端密钥卡片 | `ClientSecretCard`、环境状态字段 |
| F3 内省凭据卡片 | `IntrospectionCredentialCard`、默认/附加计算、Audience 变更状态 |
| F4 一次性交接 | `CredentialHandoffDrawer`、关闭约束、复制/下载 |
| F5 状态与恢复路径 | 卡片状态、最后重置时间、重置入口 |
| F6 注册成功页 | `apps.vue` 回执交接与下一步链接 |
| F7 说明与文档映射 | 卡片说明、`.env` 变量名、文档链接 |
| F8 权限与审计 | 复用现有权限/审计；只新增只读状态字段 |

## 边界与风险

- **默认凭据跨页**：reader 列表默认按 id 排序，最早的凭据在首页；请求 `limit=50` 避免默认凭据落在第二页。若未来单环境超过 50 个凭据，再评估服务端默认标记。
- **Audience 变更**：旧 reader 仍保留但不可用于当前生效 Audience；界面标记“需要重建”，不自动删除旧凭据。
- **秘密丢失**：抽屉关闭后不可恢复；回执与卡片必须明确“只能重置”。
- **注册回执刷新**：注册响应中的秘密只存在当前页面内存；刷新后回执消失，用户需到应用详情重置。
- **时间字段**：`oauth_client.update_time` 与 reader `updated_at` 均为数据库时间；后端统一转秒，避免再次出现毫秒/秒混用。
- **测试数据**：现有前端 fixture 的 `Environment` 需要补 `secret_configured`/`secret_updated_at`，否则类型检查失败。

## 测试策略

- 后端：应用详情返回 `secret_configured`/`secret_updated_at`；reader 列表返回 `updated_at`；现有 reader 重置/启停测试继续通过。
- 前端单元：
  - 交接抽屉：未勾选不可关闭；放弃需二次确认；`.env` 内容变量名正确；关闭后清空。
  - 客户端卡片：服务端 Web 显示状态/重置；SPA 显示不适用。
  - 内省卡片：默认选择、附加列表、Audience 变更、停用默认后移动。
  - 注册回执：显示交接按钮与“创建内省凭据”入口。
- 浏览器：注册服务端 Web 应用 → 交接客户端密钥 → 创建默认内省凭据 → 交接 → 重置客户端密钥 → 关闭后卡片状态更新。
