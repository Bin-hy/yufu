import { identityRequest } from '@/http/identity'
import type { AccountOverview, DeveloperOverview } from './type'

const options = { errorPresentation: 'local' as const }

export const getAccountOverview = (signal?: AbortSignal) =>
    identityRequest<AccountOverview>({ ...options, url: 'account/overview', signal })

export const getDeveloperOverview = (signal?: AbortSignal) =>
    identityRequest<DeveloperOverview>({ ...options, url: 'developer/overview', signal })
