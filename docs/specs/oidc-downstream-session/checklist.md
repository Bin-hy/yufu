# 下游 OIDC 会话寿命解耦 Checklist

> 每项通过运行代码或观察行为验证，聚焦系统行为。

## 实现完整性

- [ ] 配置新增 `refresh_token_max_lifetime_seconds`，缺省为 90 天（验证：解析空配置后读取值为 `7776000`）
- [ ] 空闲/绝对/access 寿命越界时服务拒绝启动（验证：构造绝对 < 空闲或绝对 > 365 天的配置，启动返回错误）
- [ ] `security_session` 存在可空 `token_expires_at` 列（验证：迁移后查询表结构）
- [ ] 首次受管 OIDC 授权写入空闲 7 天、绝对 90 天（验证：登录后查询 refresh 行与会话行的到期时间）
- [ ] SSO 根会话过期后，受管 OIDC access token 仍可通过 userinfo（验证：推进 13 小时后调用 userinfo 返回 200）
- [ ] SSO 根会话过期后，refresh 仍可成功（验证：推进 13 小时后调用 token 刷新返回 200）
- [ ] 空闲超过 7 天后 refresh 返回 `invalid_grant`（验证：推进 7 天 + 1 秒后刷新）
- [ ] 持续刷新超过 90 天后 refresh 返回 `invalid_grant`（验证：推进 90 天 + 1 秒后刷新）
- [ ] 中心登出后下游 refresh 立即失败（验证：登出后调用刷新）
- [ ] 禁用用户后下游 refresh 立即失败（验证：禁用后调用刷新）
- [ ] 修改密码后下游 refresh 立即失败（验证：改密后调用刷新）
- [ ] 重放旧 refresh token 仍吊销令牌族（验证：同一 refresh token 连续使用两次，第二次失败且后续刷新失败）
- [ ] 变更前创建的会话 `token_expires_at` 为空，仍按 SSO 根 12 小时失效（验证：模拟旧会话后推进 13 小时刷新失败）
- [ ] token 响应的 `expires_in` 等于实际 access token 寿命（验证：受管响应为 300，旧版为配置值）
- [ ] 中英文配置文档包含新字段与空闲/绝对语义（验证：文档字段与代码默认值一致）

## 集成

- [ ] 受管 OIDC 与旧版 OIDC 两条路径都使用同一空闲/绝对语义（验证：两类客户端分别登录并刷新）
- [ ] 显式吊销路径仍能命中 refresh family（验证：数据库 `security_refresh_family.revoked_at` 被写入）
- [ ] 准入评估仍检查应用/环境/权限代/scope（验证：撤销访问后刷新失败）
- [ ] 中心控制台浏览器会话仍为 12 小时（验证：推进 13 小时后控制台 API 返回 401）
- [ ] 本地账号/管理令牌行为不变（验证：本地登录与刷新测试通过）

## 编译与测试

- [ ] `cargo fmt --check` 通过
- [ ] `cargo clippy --package yufu --all-targets` 无新增错误（如项目已配置）
- [ ] yufu 单元测试通过
- [ ] 相关路由集成测试通过
- [ ] 迁移在全新数据库与已有数据库上均可升级

## 端到端场景

- [ ] 场景 1（Outline 日常使用）：登录 Outline → 关闭一天后打开 → Outline 自动刷新，不出现 yufu 登录页
- [ ] 场景 2（闲置过期）：登录 Outline → 停止使用 7 天以上 → 打开 Outline 要求重新登录
- [ ] 场景 3（绝对过期）：持续活跃使用 90 天 → 下一次打开要求重新登录
- [ ] 场景 4（中心登出）：在 yufu 控制台登出 → Outline 下一次校验失败并要求重新登录
- [ ] 场景 5（中心控制台）：登录 yufu 控制台 → 12 小时后刷新页面要求重新登录

## 验证结果（2026-12-04）

- `cargo fmt --all -- --check`：通过
- `cargo clippy -p yufu --all-targets`：无新增警告（仅外部依赖 future-incompat 提示）
- `cargo test -p yufu --lib`：135 passed
- `identity_refresh` 集成测试：10 passed（覆盖 SSO 过期后刷新、7 天空闲、90 天绝对上限、显式吊销、旧会话回退、`expires_in`）
- `identity_token`：4 passed；`identity_session`：12 passed；`security`：60 passed
- `identity_adoption`：7 passed；`identity_migration`：11 passed
- 中心控制台 12 小时：1 passed；旧版 OIDC：4 passed
- `identity_browser_e2e`：未通过，原因是内嵌 console 未构建（需 `pnpm build:web`），与本次变更无关
- Outline 真实部署 E2E：待发布并部署后验证（登录一次后跨 12 小时打开应保持登录）
