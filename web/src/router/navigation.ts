import { LayoutDashboard, Users, AppWindow, KeyRound, ScrollText, UserRound, Network, ShieldCheck } from '@lucide/vue'
import type { Component } from 'vue'
import type { CenterSession } from '@/pages/account/api/type'
export interface NavigationItem { name: string; title: string; icon: Component; children?: string[]; qualification?: 'super_administrator' }
export interface NavigationGroup { title: string; qualification?: 'developer' | 'administrator' | 'super_administrator'; items: NavigationItem[] }
export const navigationGroups: NavigationGroup[] = [
    { title: '账户中心', items: [
        { name: 'dashboard-home', title: '工作台', icon: LayoutDashboard },
        { name: 'account-overview', title: '账户概览', icon: LayoutDashboard },
        { name: 'account-profile', title: '账户资料', icon: UserRound },
        { name: 'account-apps', title: '可访问应用', icon: AppWindow },
        { name: 'account-consents', title: '资料授权', icon: KeyRound },
        { name: 'account-identities', title: '第三方身份', icon: Network },
        { name: 'account-sessions', title: '登录会话', icon: ShieldCheck },
    ] },
    { title: '开发者控制台', qualification: 'developer', items: [
        { name: 'developer-apps', title: '我的应用', icon: AppWindow },
    ] },
    { title: '系统设置', qualification: 'super_administrator', items: [{ name: 'admin-site-settings', title: '站点设置', icon: ShieldCheck }] },
    { title: '企业管理', qualification: 'administrator', items: [
        { name: 'admin-overview', title: '管理总览', icon: LayoutDashboard },
        { name: 'admin-accounts', title: '账户与邀请', icon: Users },
        { name: 'admin-administrators', title: '管理员', icon: ShieldCheck, qualification: 'super_administrator' },
        { name: 'admin-external-providers', title: '第三方登录', icon: KeyRound },
        { name: 'admin-access-apps', title: '访问授权', icon: Network, children: ['admin-access-groups', 'admin-access-accounts'] },
        { name: 'admin-apps', title: '应用与审批', icon: AppWindow },
        { name: 'admin-migrations', title: '历史接入纳管', icon: ShieldCheck },
        { name: 'admin-audit', title: '身份审计', icon: ScrollText },
        { name: 'admin-deliveries', title: '退出通知', icon: Network },
    ] },
]
export function navigationFor(identity: Pick<CenterSession, 'developer_enabled' | 'administrator' | 'super_administrator'> | null) {
    if (!identity) return []
    return navigationGroups
        .filter(group => qualified(group.qualification, identity))
        .map(group => ({ ...group, items: group.items.filter(item => qualified(item.qualification, identity)) }))
        .filter(group => group.items.length > 0)
}
function qualified(qualification: 'developer' | 'administrator' | 'super_administrator' | undefined, identity: Pick<CenterSession, 'developer_enabled' | 'administrator' | 'super_administrator'>) {
    if (qualification === 'super_administrator') return identity.super_administrator === true
    if (qualification === 'developer') return identity.developer_enabled
    if (qualification === 'administrator') return identity.administrator
    return true
}
export const assignmentLinks: NavigationItem[] = []
export function activeNavigation(name: unknown) {
    return navigationGroups.flatMap(group => group.items).find(item => item.name === name || item.children?.includes(String(name)))
}
