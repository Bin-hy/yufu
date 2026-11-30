# 企业管理员委派与维护者协作引导 Checklist

> 每一项通过运行代码或观察行为来验证。

## 实现完整性

- [x] 委派表 `identity_enterprise_administrator` 随迁移创建；新操作 authority 随 seed 注册。
- [x] `GET /api/v1/admin/administrators` 返回超级管理员与委派管理员，并区分 `source`。
- [x] `PATCH /api/v1/admin/administrators/{id}` 支持授予/撤销并返回 `changed` 与最新 `revision`。
- [x] 前端 `/admin/administrators` 页面可列出、搜索、授予、撤销管理员。
- [x] 「企业管理 → 管理员」入口只对超级管理员显示。
- [x] 维护者候选为空时，应用详情显示候选条件与管理员授权路径。

## 权限与安全

- [x] 普通企业管理员、开发者、成员读取或写入管理员面板均返回 403；界面不显示入口。
- [x] 超级管理员是唯一可授予/撤销委派管理员的角色；服务端与前端双重限制。
- [x] 超级管理员没有撤销操作；直接调用撤销返回拒绝。
- [x] 授予管理员不改变目标账户的开发者资格、应用成员关系和生产访问。
- [x] 旧 `authority_role` / `user_authority.allow=true` 不再让账户通过管理员检查。
- [x] `user_authority.allow=false` 仍能拒绝超级管理员或委派管理员的对应操作。
- [x] 未注册的操作仍然拒绝，即使调用者是超级管理员。
- [x] 候选引导不包含具体账户是否存在、启用或具备资格的信息。

## 委派流程

- [x] 超级管理员授予一个启用账户后，该账户刷新页面即可进入企业管理。
- [x] 被委派管理员可以审批另一个开发者提交的生产申请。
- [x] 被委派管理员不能审批自己的申请（自批规则不变）。
- [x] 被委派管理员不能进入管理员面板。
- [x] 撤销后，目标账户下一次管理请求被拒绝，刷新后管理入口消失。
- [x] 撤销不删除账户、开发者资格、应用成员关系或会话。
- [x] 停用账户不能被授予管理员。
- [x] 重复授予/撤销返回 `changed=false`，不产生重复审计。
- [x] 撤销仍是活跃“管理员直接配置”应用负责人的管理员时返回 `owner_required`；交接或停用后可撤销。
- [x] 每次实际变化都写入 `account.administrator.change` 审计，包含操作者、目标和结果。

## 维护者协作引导

- [x] 负责人打开候选搜索时，当前负责人不出现在可选列表。
- [x] 没有任何可见候选时，显示“候选需已启用、有开发者资格、并由管理员授予候选可见性”以及管理员路径。
- [x] 有关键词但无匹配时，显示“没有匹配的账户”，不误报为没有候选。
- [x] 管理员授予候选可见性后，负责人刷新应用详情即可搜索到该账户并添加维护者。
- [x] 未授权账户仍然不可见。

## 集成与回归

- [x] 应用注册、开发环境登录、生产审批、访问分配、组管理、审计查询回归通过。
- [x] 现有超级管理员账户仍能访问全部管理页面。
- [x] 原有开发者控制台、账户中心、OIDC 登录流程不受影响。
- [x] 升级后旧非超管管理员按文档重新委派后恢复管理能力。

## 编译与测试

- [x] 后端编译无错误。
- [x] 后端新增测试通过：`identity_administrator`。
- [x] 后端相关测试通过：`identity_actions`、`identity_governance`、`identity_console`。
- [x] 前端类型检查通过。
- [x] 前端单元测试通过（含 EntityPicker 空插槽、导航权限）。
- [x] 前端构建通过。

## 端到端场景

- [x] 场景 1：超级管理员在管理员面板授予第二管理员 → 第二管理员审批生产申请 → 审批成功。
- [x] 场景 2：超级管理员撤销第二管理员 → 第二管理员管理入口消失、管理请求 403 → 开发者资格和成员关系保留。
- [x] 场景 3：负责人搜索不可见维护者 → 看到候选条件与管理员路径 → 管理员授权候选可见性 → 负责人刷新后可添加维护者。
- [x] 场景 4：撤销仍负责活跃管理员直接配置应用的管理员 → 提示先交接/停用 → 交接后可撤销。

## 验证记录（2026-11-30）

- `cargo check -p yufu`：通过。
- `cargo check --tests`：通过。
- `cargo fmt --all -- --check`：通过。
- `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`：通过。
- `cargo test --test mod identity_administrator -- --test-threads=1`：4 passed。
- `cargo test --test mod identity_governance -- --test-threads=1`：4 passed。
- `cargo test --test mod identity_actions -- --test-threads=1`：6 passed。
- `cargo test --test mod identity_console -- --test-threads=1`：5 passed。
- `cargo test --test mod identity_developer -- --test-threads=1`：6 passed。
- `cargo test --test mod identity_account -- --test-threads=1`：12 passed。
- `cargo test --test mod site_branding -- --test-threads=1`：5 passed。
- `cargo test --test mod identity_admin_application -- --test-threads=1`：3 passed。
- `npm run check`：通过。
- `npm run test`：26 files / 230 tests passed。
- `npm run lint`：通过。
- `npm run build`：通过。
- 浏览器目标场景（Chromium）：
  - `production governance reviews, assigns and activates two applications`：1 passed。
  - `a real administrator establishes the enterprise directory and its access boundaries`：1 passed。
  - `a developer registers Web A and SPA B, collaborates, transfers ownership and signs in a test user`：1 passed。
  - `super administrator delegates and revokes an enterprise administrator from the panel`：1 passed。
- 说明：本地目标浏览器场景使用 Chromium；Firefox/WebKit 由 CI 的浏览器任务覆盖。浏览器测试会启动真实 OP/A/B/API 与隔离数据库。
