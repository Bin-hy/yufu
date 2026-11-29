import { identityRequest } from '@/http/identity'
import type {
    AccessAccountAppPage,
    AccessAccountDetail,
    AccessAccountPage,
    AccessAppDetail,
    AccessAppPage,
    AccessBatchRequest,
    AccessGroupAppPage,
    AccessGroupDetail,
    AccessGroupMemberPage,
    AccessGroupPage,
    AccessMemberPage,
    GroupMembersBatchRequest,
    TestUsersBatchRequest,
} from './access-type'

const options = { errorPresentation: 'local' as const }

export interface AccessReceipt {
    operation_id: string
    summary: Record<string, unknown>
}

export const listAccessApps = (after?: number, signal?: AbortSignal, q?: string) =>
    identityRequest<AccessAppPage>({
        ...options,
        url: 'admin/access/apps',
        params: { after, q, limit: 25 },
        signal,
    })

export const getAccessApp = (id: number, signal?: AbortSignal) =>
    identityRequest<AccessAppDetail>({
        ...options,
        url: `admin/access/apps/${id}`,
        signal,
    })

export const listAccessAppMembers = (
    id: number,
    after?: number,
    signal?: AbortSignal,
    q?: string,
) =>
    identityRequest<AccessMemberPage>({
        ...options,
        url: `admin/access/apps/${id}/members`,
        params: { after, q, limit: 25 },
        signal,
    })

export const listAccessGroups = (after?: string, signal?: AbortSignal, q?: string) =>
    identityRequest<AccessGroupPage>({
        ...options,
        url: 'admin/access/groups',
        params: { after, q, limit: 25 },
        signal,
    })

export const getAccessGroup = (id: string, signal?: AbortSignal) =>
    identityRequest<AccessGroupDetail>({
        ...options,
        url: `admin/access/groups/${encodeURIComponent(id)}`,
        signal,
    })

export const listAccessGroupMembers = (
    id: string,
    after?: number,
    signal?: AbortSignal,
    q?: string,
) =>
    identityRequest<AccessGroupMemberPage>({
        ...options,
        url: `admin/access/groups/${encodeURIComponent(id)}/members`,
        params: { after, q, limit: 25 },
        signal,
    })

export const listAccessGroupApps = (
    id: string,
    after?: number,
    signal?: AbortSignal,
    q?: string,
) =>
    identityRequest<AccessGroupAppPage>({
        ...options,
        url: `admin/access/groups/${encodeURIComponent(id)}/apps`,
        params: { after, q, limit: 25 },
        signal,
    })

export const listAccessAccounts = (
    after?: number,
    signal?: AbortSignal,
    q?: string,
    enabled?: boolean,
) =>
    identityRequest<AccessAccountPage>({
        ...options,
        url: 'admin/access/accounts',
        params: { after, q, enabled, limit: 25 },
        signal,
    })

export const getAccessAccount = (id: number, signal?: AbortSignal) =>
    identityRequest<AccessAccountDetail>({
        ...options,
        url: `admin/access/accounts/${id}`,
        signal,
    })

export const listAccessAccountApps = (
    id: number,
    after?: number,
    signal?: AbortSignal,
    q?: string,
) =>
    identityRequest<AccessAccountAppPage>({
        ...options,
        url: `admin/access/accounts/${id}/apps`,
        params: { after, q, limit: 25 },
        signal,
    })

export const batchAssignments = (body: AccessBatchRequest, key: string) =>
    identityRequest<AccessReceipt>({
        ...options,
        url: 'admin/access/assignments',
        method: 'PATCH',
        data: body,
        headers: { 'Idempotency-Key': key },
    })

export const batchGroupMembers = (
    groupId: string,
    body: GroupMembersBatchRequest,
    key: string,
) =>
    identityRequest<AccessReceipt>({
        ...options,
        url: `admin/groups/${encodeURIComponent(groupId)}/members`,
        method: 'PATCH',
        data: body,
        headers: { 'Idempotency-Key': key },
    })

export const batchTestUsers = (
    appId: number,
    environmentId: string,
    body: TestUsersBatchRequest,
    key: string,
) =>
    identityRequest<AccessReceipt>({
        ...options,
        url: `admin/apps/${appId}/environments/${encodeURIComponent(environmentId)}/test-users`,
        method: 'PATCH',
        data: body,
        headers: { 'Idempotency-Key': key },
    })
