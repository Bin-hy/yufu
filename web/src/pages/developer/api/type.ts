import type { Page } from '@/pages/account/api/type'
export type ClientKind = 'server_web' | 'browser_spa' | 'native'
export interface EnvironmentConfig { launch_url?: string | null; launch_description?: string | null; client_kind: ClientKind; redirect_uris: string[]; post_logout_redirect_uris: string[]; browser_origins: string[]; access_audience: string; identity_scopes: string; consent_policy: 'user_consent' | 'enterprise_preconsent'; logout_capability: 'backchannel_and_online' | 'online' | 'local_only'; backchannel_logout_uri: string | null }
export interface Environment { environment_id: string; kind: 'development' | 'production'; client_id: string; primary_client_kind: ClientKind; secret_revision: number; secret_configured: boolean; secret_updated_at: number | null; revision: number; lifecycle_epoch: number; active_version_id: string | null; latest: { version_id: string; version: number; config: EnvironmentConfig; candidate_client_id: string | null }; active_config: EnvironmentConfig | null; pending_approval: string | null }
export interface ApplicationMember { user_id: number; member_role: string; username?: string; nickname?: string }
export interface TestUserSummary { user_id: number; environment_id: string; username: string; nickname: string }
export interface ApplicationAccess { assignments: AssignmentSummary[]; test_users: TestUserSummary[] }
export interface Application { application_id: number; app_key: string; name: string; description: string | null; management_mode: 'developer_managed' | 'admin_configured'; third_party: boolean; active: boolean; revision: number; owner_user_id: number; members: ApplicationMember[]; environments: Environment[]; access: ApplicationAccess }
export interface Registration { app_key: string; name: string; description: string | null; third_party: boolean; development: EnvironmentConfig; production: EnvironmentConfig }
export interface Assignment { kind: 'user' | 'group'; id: number | string }
export interface AssignmentSummary { target: Assignment; label: string; secondary: string }
export interface IssuedEnvironmentSecret { environment_id: string; client_secret: string }
export interface RegistrationReceipt { operation_id: string; application_id: number; management_mode: string; environments: { environment_id: string; client_id: string; kind: string; active_version_id: string | null }[]; secrets?: IssuedEnvironmentSecret[]; newly_issued_secrets?: IssuedEnvironmentSecret[] }
export interface ChangeReceipt { operation_id: string; summary: Record<string, string | number | boolean | null>; client_secret?: string }
export interface Reader { id: string; reader_id: string; environment_id: string; approved_audience: string; enabled: boolean; revision: number; created_at: number; updated_at: number }
export interface ReaderReceipt { operation_id: string; reader_id: string; revision: number; secret?: string }
export interface Delivery { id: string; event_id: string; application_id: number; name: string; environment: 'development' | 'production'; status: string; attempt_count: number; next_attempt_at: number; last_error_code: string | null; created_at: number; delivered_at: number | null }
export interface Approval { approval_id: string; application_id: number; environment_id: string; version_id: string; config: EnvironmentConfig; snapshot: { owner_user_id: number; [key: string]: unknown }; requested_by: number; status: string; reviewed_by: number | null; reason: string | null; logout_limitation_accepted: boolean }
export type ApplicationsPage = Page<Application, number>
export const emptyConfig = (): EnvironmentConfig => ({ launch_url: null, launch_description: null, client_kind: 'server_web', redirect_uris: [], post_logout_redirect_uris: [], browser_origins: [], access_audience: '', identity_scopes: 'openid profile email', consent_policy: 'user_consent', logout_capability: 'online', backchannel_logout_uri: null })
