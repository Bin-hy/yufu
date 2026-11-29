import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { mount, flushPromises, type VueWrapper } from '@vue/test-utils'
import { createRouter, createMemoryHistory } from 'vue-router'
import Dashboard from '@/pages/dashboard/views/dashboard-home.vue'
import { pinia } from '@/pinia'
import { useUserStore } from '@/pinia/stores/user'
import { resetSession } from '@/workspace/session'

const mocked = vi.hoisted(() => ({
    accountOverview: vi.fn(),
    developerOverview: vi.fn(),
    adminOverview: vi.fn(),
    applications: vi.fn(),
}))
vi.mock('@/pages/account/api/overview', () => ({
    getAccountOverview: mocked.accountOverview,
    getDeveloperOverview: mocked.developerOverview,
}))
vi.mock('@/pages/account/api', () => ({ getApplications: mocked.applications }))
vi.mock('@/pages/admin/api', () => ({ getOverview: mocked.adminOverview }))

const baseSession = {
    user_id: 12,
    sub: '12',
    username: 'employee',
    nickname: '员工甲',
    email: 'employee@example.com',
    person_kind: 'employee' as const,
    developer_enabled: false,
    administrator: false,
    super_administrator: false,
    sso_session_id: 'root',
    auth_time: 10,
    expires_at: 9999999999,
    csrf_token: 'proof',
}
const overview = {
    access: { production: 2, development: 1 },
    security: {
        email_verified: true,
        active_centers: 1,
        active_rp_sessions: 2,
        consents: 3,
        external_identities: 1,
    },
    recent_events: [
        {
            id: 'e1',
            request_id: 'r1',
            actor_id: 12,
            action: 'session.login',
            object_kind: 'account',
            object_id: '12',
            happened_at: Math.floor(Date.now() / 1000) - 120,
            result: 'success',
            reason_code: null,
            change_summary: {},
        },
    ],
}
const productionApp = {
    environment_id: 'prod-env',
    application_id: 1,
    name: '生产应用',
    environment: 'production',
    client_id: 'client',
    launchable: true,
    launch_description: null,
    sources: [],
}
const developmentApp = {
    environment_id: 'dev-env',
    application_id: 2,
    name: '开发应用',
    environment: 'development',
    client_id: 'client-dev',
    launchable: false,
    launch_description: null,
    sources: [],
}
let wrappers: VueWrapper[] = []

beforeEach(() => {
    resetSession()
    for (const fn of Object.values(mocked)) fn.mockReset()
    mocked.accountOverview.mockResolvedValue(overview)
    mocked.applications.mockImplementation((_after, _signal, environment: string) =>
        Promise.resolve({
            items: environment === 'production' ? [productionApp] : [developmentApp],
            next: null,
        }),
    )
    mocked.developerOverview.mockResolvedValue({
        apps: 1,
        pending_approvals: 1,
        inactive_apps: 0,
        environments_without_active_config: 1,
        environments_without_reader: 1,
    })
    mocked.adminOverview.mockResolvedValue({
        accounts: { total: 5, disabled: 1, developers: 2 },
        deliveries: { pending: 1, leased: 0, retry: 1, delivered: 3, permanent_failure: 1, expired: 0 },
        approvals: { pending: 2 },
        migrations: { unmanaged: 1, unresolved_conflicts: 0 },
        audit: { recent_failures: 1 },
    })
})
afterEach(() => {
    wrappers.forEach((wrapper) => wrapper.unmount())
    wrappers = []
})
async function render(session: typeof baseSession) {
    useUserStore(pinia).setCenterSession(session)
    const router = createRouter({
        history: createMemoryHistory(),
        routes: [
            { path: '/dashboard', name: 'dashboard-home', component: {} },
            { path: '/account', name: 'account-overview', component: {} },
            { path: '/account/profile', name: 'account-profile', component: {} },
            { path: '/account/apps', name: 'account-apps', component: {} },
            { path: '/account/consents', name: 'account-consents', component: {} },
            { path: '/account/sessions', name: 'account-sessions', component: {} },
            { path: '/account/identities', name: 'account-identities', component: {} },
            { path: '/developer/apps', name: 'developer-apps', component: {} },
            { path: '/admin', name: 'admin-overview', component: {} },
            { path: '/admin/accounts', name: 'admin-accounts', component: {} },
            { path: '/admin/external-providers', name: 'admin-external-providers', component: {} },
            { path: '/admin/access/apps', name: 'admin-access-apps', component: {} },
            { path: '/admin/apps', name: 'admin-apps', component: {} },
            { path: '/admin/migrations', name: 'admin-migrations', component: {} },
            { path: '/admin/audit', name: 'admin-audit', component: {} },
            { path: '/admin/deliveries', name: 'admin-deliveries', component: {} },
        ],
    })
    await router.push('/dashboard')
    const wrapper = mount(Dashboard, {
        attachTo: document.body,
        global: { plugins: [pinia, router] },
    })
    wrappers.push(wrapper)
    await flushPromises()
    return wrapper
}

it('普通成员看到访问、安全和近期活动，但没有角色待办', async () => {
    const wrapper = await render(baseSession)
    expect(wrapper.text()).toContain('我的访问')
    expect(wrapper.text()).toContain('安全状态')
    expect(wrapper.text()).toContain('近期活动')
    expect(wrapper.text()).toContain('登录账户')
    expect(wrapper.text()).toContain('生产应用')
    expect(wrapper.text()).toContain('开发应用')
    expect(wrapper.text()).not.toContain('开发者待办')
    expect(wrapper.text()).not.toContain('管理员待办')
    expect(mocked.developerOverview).not.toHaveBeenCalled()
    expect(mocked.adminOverview).not.toHaveBeenCalled()
})

it('开发者看到开发者待办，不请求管理员待办', async () => {
    const wrapper = await render({ ...baseSession, developer_enabled: true })
    expect(wrapper.text()).toContain('开发者待办')
    expect(wrapper.text()).toContain('待审批生产')
    expect(wrapper.text()).not.toContain('管理员待办')
    expect(mocked.developerOverview).toHaveBeenCalled()
    expect(mocked.adminOverview).not.toHaveBeenCalled()
})

it('管理员看到管理员待办，普通成员区块仍可见', async () => {
    const wrapper = await render({ ...baseSession, administrator: true })
    expect(wrapper.text()).toContain('管理员待办')
    expect(wrapper.text()).toContain('待审批生产配置')
    expect(wrapper.text()).toContain('我的访问')
    expect(mocked.adminOverview).toHaveBeenCalled()
})

it('个人概览失败只影响对应区块，快捷应用仍展示', async () => {
    mocked.accountOverview.mockRejectedValueOnce({ response: { status: 503 } })
    const wrapper = await render(baseSession)
    expect(wrapper.text()).toContain('生产应用')
    expect(wrapper.text()).toContain('重试')
})
