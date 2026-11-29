import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { mount, flushPromises, type VueWrapper } from '@vue/test-utils'
import { createRouter, createMemoryHistory, type Router } from 'vue-router'
import type { Component } from 'vue'
import { pinia } from '@/pinia'
import { useUserStore } from '@/pinia/stores/user'
import { resetSession } from '@/workspace/session'
import ConfirmHost from '@/components/Feedback/confirm-host.vue'
import EntityPicker from '@/components/ui/entity-picker/entity-picker.vue'
import AccessAppsView from '@/pages/admin/components/access/access-apps-view.vue'
import AccessGroupsView from '@/pages/admin/components/access/access-groups-view.vue'
import AccessAccountsView from '@/pages/admin/components/access/access-accounts-view.vue'
import AccessTargetPicker from '@/pages/admin/components/access/access-target-picker.vue'

const mocked = vi.hoisted(() => ({
    listAccessApps: vi.fn(),
    getAccessApp: vi.fn(),
    listAccessAppMembers: vi.fn(),
    listAccessGroups: vi.fn(),
    getAccessGroup: vi.fn(),
    listAccessGroupMembers: vi.fn(),
    listAccessGroupApps: vi.fn(),
    listAccessAccounts: vi.fn(),
    getAccessAccount: vi.fn(),
    listAccessAccountApps: vi.fn(),
    batchAssignments: vi.fn(),
    batchGroupMembers: vi.fn(),
    batchTestUsers: vi.fn(),
    searchAccounts: vi.fn(),
    searchGroups: vi.fn(),
    groupChange: vi.fn(),
    toast: vi.fn(),
}))
vi.mock('@/pages/admin/api/access', () => ({
    listAccessApps: mocked.listAccessApps,
    getAccessApp: mocked.getAccessApp,
    listAccessAppMembers: mocked.listAccessAppMembers,
    listAccessGroups: mocked.listAccessGroups,
    getAccessGroup: mocked.getAccessGroup,
    listAccessGroupMembers: mocked.listAccessGroupMembers,
    listAccessGroupApps: mocked.listAccessGroupApps,
    listAccessAccounts: mocked.listAccessAccounts,
    getAccessAccount: mocked.getAccessAccount,
    listAccessAccountApps: mocked.listAccessAccountApps,
    batchAssignments: mocked.batchAssignments,
    batchGroupMembers: mocked.batchGroupMembers,
    batchTestUsers: mocked.batchTestUsers,
}))
vi.mock('@/pages/admin/api', () => ({
    searchAccounts: mocked.searchAccounts,
    searchGroups: mocked.searchGroups,
    groupChange: mocked.groupChange,
}))
vi.mock('@/utils/toast', () => ({ emitToast: mocked.toast }))

const identity = {
    user_id: 12,
    sub: '12',
    username: 'operator',
    nickname: '操作人',
    person_kind: 'employee' as const,
    developer_enabled: true,
    administrator: true,
    super_administrator: false,
    sso_session_id: 'root',
    auth_time: 10,
    expires_at: 9999999999,
    csrf_token: 'proof',
}
const appSummary = {
    application_id: 1,
    name: '订单系统',
    description: '订单与履约',
    active: true,
    pending_approval: false,
    revision: 7,
    counts: { direct_users: 1, direct_groups: 1, effective_users: 2, test_users: 0 },
}
const appDetail = {
    ...appSummary,
    development_environment_id: 'dev',
    direct_assignments: [
        { target: { kind: 'user' as const, id: 31 }, label: '成员甲', secondary: '账户 31 · @member' },
        { target: { kind: 'group' as const, id: 'g1' }, label: '数据组', secondary: '用户组 g1 · 2 位成员' },
    ],
    test_users: [],
}
const groupDetail = {
    group_id: 'g1',
    name: '数据组',
    description: '数据平台协作者',
    revision: 3,
    member_count: 2,
    app_count: 1,
    updated_at: 0,
}
let wrappers: VueWrapper[] = []

beforeEach(() => {
    resetSession()
    for (const fn of Object.values(mocked)) fn.mockReset()
    useUserStore(pinia).setCenterSession(identity)
    mocked.listAccessApps.mockResolvedValue({ items: [appSummary], next: null })
    mocked.getAccessApp.mockResolvedValue(appDetail)
    mocked.listAccessAppMembers.mockResolvedValue({
        items: [
            { user_id: 31, username: 'member', nickname: '成员甲', enabled: true, sources: [{ kind: 'direct', source_id: '31', label: '直接分配' }] },
        ],
        next: null,
    })
    mocked.listAccessGroups.mockResolvedValue({ items: [groupDetail], next: null })
    mocked.getAccessGroup.mockResolvedValue(groupDetail)
    mocked.listAccessGroupMembers.mockResolvedValue({
        items: [
            { user_id: 31, username: 'member', nickname: '成员甲', enabled: true },
            { user_id: 32, username: 'other', nickname: '成员乙', enabled: true },
        ],
        next: null,
    })
    mocked.listAccessGroupApps.mockResolvedValue({
        items: [{ application_id: 1, name: '订单系统', active: true, revision: 7 }],
        next: null,
    })
    mocked.listAccessAccounts.mockResolvedValue({
        items: [
            {
                user_id: 31,
                username: 'member',
                nickname: '成员甲',
                enabled: true,
                developer_enabled: false,
                direct_apps: 1,
                inherited_apps: 1,
                effective_apps: 1,
            },
        ],
        next: null,
    })
    mocked.getAccessAccount.mockResolvedValue({
        user_id: 31,
        username: 'member',
        nickname: '成员甲',
        enabled: true,
        developer_enabled: false,
        direct_apps: 1,
        inherited_apps: 1,
        effective_apps: 1,
        direct_applications: [{ application_id: 1, name: '订单系统', active: true, revision: 7 }],
        groups: [{ group_id: 'g1', name: '数据组', app_count: 1, revision: 3 }],
    })
    mocked.listAccessAccountApps.mockResolvedValue({
        items: [
            {
                application_id: 1,
                name: '订单系统',
                active: true,
                revision: 7,
                sources: [
                    { kind: 'direct', source_id: '31', label: '直接分配' },
                    { kind: 'group', source_id: 'g1', label: '数据组' },
                ],
            },
        ],
        next: null,
    })
    mocked.batchAssignments.mockResolvedValue({ operation_id: 'op', summary: {} })
    mocked.batchGroupMembers.mockResolvedValue({ operation_id: 'op', summary: {} })
    mocked.batchTestUsers.mockResolvedValue({ operation_id: 'op', summary: {} })
    mocked.searchAccounts.mockResolvedValue({
        items: [
            { user_id: 31, username: 'member', nickname: '成员甲', enabled: true, person_kind: 'employee', developer_enabled: false, revision: 1 },
            { user_id: 32, username: 'other', nickname: '成员乙', enabled: true, person_kind: 'employee', developer_enabled: false, revision: 1 },
        ],
        next: null,
    })
    mocked.searchGroups.mockResolvedValue({ items: [], next: null })
    mocked.groupChange.mockResolvedValue({ operation_id: 'op', summary: { group_id: 'g1', revision: 4 } })
})
afterEach(() => {
    wrappers.forEach((wrapper) => wrapper.unmount())
    wrappers = []
    document.body.innerHTML = ''
})
async function render(component: Component, path: string): Promise<{ page: VueWrapper; router: Router }> {
    const router = createRouter({
        history: createMemoryHistory(),
        routes: [
            { path: '/admin/access/apps/:id?', name: 'admin-access-apps', component: {} },
            { path: '/admin/access/groups/:id?', name: 'admin-access-groups', component: {} },
            { path: '/admin/access/accounts/:id?', name: 'admin-access-accounts', component: {} },
            { path: '/admin/apps/:id', name: 'admin-app', component: {} },
            { path: '/admin/accounts', name: 'admin-accounts', component: {} },
        ],
    })
    await router.push(path)
    const page = mount(component, { attachTo: document.body, global: { plugins: [pinia, router] } })
    const host = mount(ConfirmHost, { attachTo: document.body, global: { plugins: [pinia, router] } })
    wrappers.push(page, host)
    await flushPromises()
    return { page, router }
}
function dialogButton(label: string) {
    return [...document.querySelectorAll<HTMLButtonElement>('[role="dialog"] button, [role="alertdialog"] button')].find(
        (button) => button.textContent?.trim() === label,
    )!
}

it('用户组视角批量移除成员使用组版本提交', async () => {
    const { page } = await render(AccessGroupsView, '/admin/access/groups/g1')
    expect(page.text()).toContain('数据组')
    const remove = page.findAll('button[title="移除成员"]')[0]!
    await remove.trigger('click')
    await flushPromises()
    expect(document.querySelector('[role="alertdialog"]')?.textContent).toContain('移除组成员')
    dialogButton('移除成员').click()
    await flushPromises()
    expect(mocked.batchGroupMembers).toHaveBeenCalledWith(
        'g1',
        { present: false, user_ids: [31], expected_revision: 3 },
        expect.any(String),
    )
})

it('应用视角批量移除直配使用应用版本并保留组授权', async () => {
    const { page } = await render(AccessAppsView, '/admin/access/apps/1')
    expect(page.text()).toContain('订单系统')
    const checkboxes = page.findAll('input[type="checkbox"]')
    await checkboxes[0]!.setValue(true)
    await page.findAll('button').find((button) => button.text() === '移除所选直配')!.trigger('click')
    await flushPromises()
    expect(document.querySelector('[role="alertdialog"]')?.textContent).toContain('仍通过用户组继承')
    dialogButton('移除直配').click()
    await flushPromises()
    expect(mocked.batchAssignments).toHaveBeenCalledWith(
        {
            present: false,
            changes: [
                {
                    application_id: 1,
                    expected_revision: 7,
                    target: { kind: 'user', id: 31 },
                },
            ],
        },
        expect.any(String),
    )
})

it('账户视角展示直配与组继承来源', async () => {
    const { page } = await render(AccessAccountsView, '/admin/access/accounts/31')
    expect(page.text()).toContain('成员甲')
    expect(page.text()).toContain('直配应用')
    expect(page.text()).toContain('所属用户组')
    expect(page.text()).toContain('数据组')
    expect(page.text()).toContain('直配')
    expect(page.text()).toContain('组：数据组')
})

it('多选选择器累积多个账户并一次确认', async () => {
    const wrapper = mount(AccessTargetPicker, {
        attachTo: document.body,
        props: { open: true, title: '添加测试账户', kind: 'account' },
        global: { plugins: [pinia] },
    })
    wrappers.push(wrapper)
    await flushPromises()
    const picker = wrapper.findComponent(EntityPicker)
    picker.vm.$emit('select', { value: 31, label: '成员甲', secondary: '@member' })
    picker.vm.$emit('select', { value: 32, label: '成员乙', secondary: '@other' })
    await flushPromises()
    expect(document.body.textContent).toContain('成员甲')
    expect(document.body.textContent).toContain('成员乙')
    const confirm = document.querySelectorAll<HTMLButtonElement>('[role="dialog"] button')
    ;[...confirm].find((button) => button.textContent?.includes('添加 2 个账户'))!.click()
    await flushPromises()
    expect(wrapper.emitted('confirm')?.[0]?.[0]).toEqual([
        { value: 31, label: '成员甲', secondary: '@member' },
        { value: 32, label: '成员乙', secondary: '@other' },
    ])
    expect(wrapper.emitted('update:open')?.[0]?.[0]).toBe(false)
})
