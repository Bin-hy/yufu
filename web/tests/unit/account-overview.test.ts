import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { mount, flushPromises, type VueWrapper } from '@vue/test-utils'
import { createRouter, createMemoryHistory } from 'vue-router'
import Overview from '@/pages/account/views/overview.vue'
import { workspaceRoutes } from '@/router/routes'
import { pinia } from '@/pinia'
import { useUserStore } from '@/pinia/stores/user'
import { resetSession } from '@/workspace/session'

const mocked = vi.hoisted(() => ({
    overview: vi.fn(),
    identities: vi.fn(),
}))
vi.mock('@/pages/account/api/overview', () => ({ getAccountOverview: mocked.overview }))
vi.mock('@/pages/account/api/identities', () => ({ getExternalIdentities: mocked.identities }))

const session = {
    user_id: 12,
    sub: '12',
    username: 'employee',
    nickname: '员工甲',
    email: 'employee@example.com',
    email_verified: true,
    person_kind: 'employee' as const,
    developer_enabled: false,
    administrator: false,
    super_administrator: false,
    sso_session_id: 'root',
    auth_time: 10,
    expires_at: 9999999999,
    csrf_token: 'proof',
}
let wrappers: VueWrapper[] = []

beforeEach(() => {
    resetSession()
    for (const fn of Object.values(mocked)) fn.mockReset()
    mocked.overview.mockResolvedValue({
        access: { production: 2, development: 1 },
        security: {
            email_verified: true,
            active_centers: 1,
            active_rp_sessions: 2,
            consents: 3,
            external_identities: 1,
        },
        recent_events: [],
    })
    mocked.identities.mockResolvedValue([
        {
            id: 'identity-1',
            provider_key: 'github',
            provider_label: 'GitHub',
            display_name: 'octocat',
            subject_hint: '…1234',
            created_at: 10,
            last_login_at: 20,
        },
    ])
    useUserStore(pinia).setCenterSession(session)
})
afterEach(() => {
    wrappers.forEach((wrapper) => wrapper.unmount())
    wrappers = []
})
async function render() {
    const router = createRouter({
        history: createMemoryHistory(),
        routes: [
            { path: '/account', name: 'account-overview', component: {} },
            { path: '/account/profile', name: 'account-profile', component: {} },
            { path: '/account/apps', name: 'account-apps', component: {} },
            { path: '/account/consents', name: 'account-consents', component: {} },
            { path: '/account/sessions', name: 'account-sessions', component: {} },
            { path: '/account/identities', name: 'account-identities', component: {} },
        ],
    })
    await router.push('/account')
    const wrapper = mount(Overview, {
        attachTo: document.body,
        global: { plugins: [pinia, router] },
    })
    wrappers.push(wrapper)
    await flushPromises()
    return wrapper
}

it('账户概览展示身份、安全、访问与快捷操作', async () => {
    const wrapper = await render()
    const text = wrapper.text()
    expect(text).toContain('账户概览')
    expect(text).toContain('员工甲')
    expect(text).toContain('已验证')
    expect(text).toContain('GitHub')
    expect(text).toContain('生产应用')
    expect(text).toContain('开发应用')
    expect(text).toContain('登录会话')
    expect(text).toContain('资料授权')
    expect(text).toContain('账户资料')
    expect(text).toContain('可访问应用')
    expect(wrapper.find('a[href="/account/profile"]').exists()).toBe(true)
})

it('个人概览失败时身份信息仍在，区块显示重试', async () => {
    mocked.overview.mockRejectedValueOnce({ response: { status: 503 } })
    const wrapper = await render()
    expect(wrapper.text()).toContain('员工甲')
    expect(wrapper.text()).toContain('重试')
})

it('账户中心路由与资料页迁移', () => {
    const all = workspaceRoutes
    const overview = all.find((route) => route.path === '/account')
    const profile = all.find((route) => route.path === '/account/profile')
    expect(overview?.name).toBe('account-overview')
    expect(profile?.name).toBe('account-profile')
    expect(all.find((route) => route.path === '/profile')?.redirect).toBe('/account/profile')
})
