import type { Page } from '@/pages/account/api/type'
import type {
    Assignment,
    AssignmentSummary,
    TestUserSummary,
} from '@/pages/developer/api/type'

export interface AccessSource {
    kind: 'direct' | 'group' | 'maintainer' | 'test_user'
    source_id: string
    label: string
}

export interface AccessAppCounts {
    direct_users: number
    direct_groups: number
    effective_users: number
    test_users: number
}

export interface AccessAppSummary {
    application_id: number
    name: string
    description: string | null
    active: boolean
    pending_approval: boolean
    revision: number
    counts: AccessAppCounts
}

export interface AccessAppDetail {
    application_id: number
    name: string
    active: boolean
    revision: number
    development_environment_id: string
    direct_assignments: AssignmentSummary[]
    test_users: TestUserSummary[]
    counts: AccessAppCounts
}

export interface EffectiveMember {
    user_id: number
    username: string
    nickname: string
    enabled: boolean
    sources: AccessSource[]
}

export interface AccessGroupSummary {
    group_id: string
    name: string
    description: string | null
    revision: number
    member_count: number
    app_count: number
    updated_at: number
}

export interface AccessGroupDetail {
    group_id: string
    name: string
    description: string | null
    revision: number
    member_count: number
    app_count: number
    updated_at: number
}

export interface AccessGroupMember {
    user_id: number
    username: string
    nickname: string
    enabled: boolean
}

export interface AccessGroupApp {
    application_id: number
    name: string
    active: boolean
    revision: number
}

export interface AccessAccountSummary {
    user_id: number
    username: string
    nickname: string
    enabled: boolean
    developer_enabled: boolean
    direct_apps: number
    inherited_apps: number
    effective_apps: number
}

export interface AccountGroupMembership {
    group_id: string
    name: string
    app_count: number
    revision: number
}

export interface AccessDirectApp {
    application_id: number
    name: string
    active: boolean
    revision: number
}

export interface AccessAccountDetail {
    user_id: number
    username: string
    nickname: string
    enabled: boolean
    developer_enabled: boolean
    direct_apps: number
    inherited_apps: number
    effective_apps: number
    direct_applications: AccessDirectApp[]
    groups: AccountGroupMembership[]
}

export interface EffectiveApp {
    application_id: number
    name: string
    active: boolean
    revision: number
    sources: AccessSource[]
}

export interface AssignmentChange {
    application_id: number
    expected_revision: number
    target: Assignment
}

export interface AccessBatchRequest {
    present: boolean
    changes: AssignmentChange[]
}

export interface GroupMembersBatchRequest {
    present: boolean
    user_ids: number[]
    expected_revision: number
}

export interface TestUsersBatchRequest {
    present: boolean
    user_ids: number[]
    expected_revision: number
}

export interface AccessPick {
    value: string | number
    label: string
    secondary?: string
    revision?: number
}

export type AccessAppPage = Page<AccessAppSummary, number>
export type AccessMemberPage = Page<EffectiveMember, number>
export type AccessGroupPage = Page<AccessGroupSummary, string>
export type AccessGroupMemberPage = Page<AccessGroupMember, number>
export type AccessGroupAppPage = Page<AccessGroupApp, number>
export type AccessAccountPage = Page<AccessAccountSummary, number>
export type AccessAccountAppPage = Page<EffectiveApp, number>
