<script setup lang="ts">
defineOptions({ name: 'AccountOverview' })
import { computed } from 'vue'
import { useRouter } from 'vue-router'
import {
    AppWindow,
    ArrowRight,
    BadgeCheck,
    KeyRound,
    LockKeyhole,
    Mail,
    Network,
    ShieldCheck,
    UserRound,
} from '@lucide/vue'
import PageHeader from '@/components/workspace/page-header.vue'
import UiButton from '@/components/ui/button/button.vue'
import { useUserStore } from '@/pinia/stores/user'
import { usePageContext } from '@/workspace/page-context'
import { useAsyncQuery } from '@/composables/use-async-query'
import { getAccountOverview } from '../api/overview'
import { getExternalIdentities } from '../api/identities'

const user = useUserStore(),
    router = useRouter(),
    context = usePageContext()
const overview = useAsyncQuery({
    key: 'account-overview',
    active: () => context.active.value,
    loader: getAccountOverview,
})
const identities = useAsyncQuery({
    key: 'account-overview-identities',
    active: () => context.active.value,
    loader: getExternalIdentities,
})

const displayName = computed(
    () => user.centerSession?.nickname || user.centerSession?.username || '账户',
)
const avatar = computed(() => displayName.value.slice(0, 1).toUpperCase())
const expiry = computed(() => {
    const value = user.centerSession?.expires_at
    return value ? new Date(value * 1000).toLocaleString('zh-CN') : '当前会话'
})
const platformNames = computed(
    () => identities.data.value?.map((identity) => identity.provider_label) ?? [],
)
const access = computed(() => overview.data.value?.access)
const security = computed(() => overview.data.value?.security)
const securityRows = computed(() => [
    {
        label: '邮箱验证',
        value: security.value ? (security.value.email_verified ? '已验证' : '未验证') : '—',
        hint: security.value?.email_verified
            ? '可用于安全通知与找回'
            : '建议在账户资料中补充并验证邮箱',
        to: '/account/profile',
        icon: Mail,
        tone: security.value?.email_verified ? 'status-success' : 'status-warning',
    },
    {
        label: '第三方身份',
        value: security.value ? `${security.value.external_identities} 个` : '—',
        hint: platformNames.value.length ? platformNames.value.join('、') : '尚未绑定第三方身份',
        to: '/account/identities',
        icon: Network,
        tone: security.value?.external_identities ? 'status-brand' : 'status-muted',
    },
    {
        label: '登录会话',
        value: security.value
            ? `${security.value.active_centers} 个中心 · ${security.value.active_rp_sessions} 个应用`
            : '—',
        hint: '发现异常会话时立即撤销',
        to: '/account/sessions',
        icon: ShieldCheck,
        tone: security.value?.active_centers ? 'status-success' : 'status-muted',
    },
    {
        label: '资料授权',
        value: security.value ? `${security.value.consents} 个应用` : '—',
        hint: '撤回后应用需要重新获取同意',
        to: '/account/consents',
        icon: KeyRound,
        tone: security.value?.consents ? 'status-info' : 'status-muted',
    },
])
const quickActions = [
    { label: '账户资料', hint: '显示名称与邮箱', to: '/account/profile', icon: UserRound },
    { label: '修改密码', hint: '修改后需重新登录', to: '/account/profile', icon: LockKeyhole },
    { label: '登录会话', hint: '查看并撤销设备', to: '/account/sessions', icon: ShieldCheck },
    { label: '资料授权', hint: '管理已授权应用', to: '/account/consents', icon: KeyRound },
    { label: '第三方身份', hint: '绑定或解绑账号', to: '/account/identities', icon: Network },
    { label: '可访问应用', hint: '打开已分配应用', to: '/account/apps', icon: AppWindow },
]
</script>

<template>
    <div class="workspace-page">
        <PageHeader
            title="账户概览"
            eyebrow="ACCOUNT"
            hint="集中查看身份、安全状态、访问范围与账户设置入口。"
        >
            <UiButton variant="outline" @click="router.push('/account/profile')">
                <UserRound :size="14" aria-hidden="true" />账户资料
            </UiButton>
        </PageHeader>

        <p v-if="overview.error.value" role="alert" class="form-alert mb-4">
            {{ overview.error.value }}
            <button type="button" class="underline" @click="overview.refresh()">重试</button>
        </p>

        <div class="content-grid content-grid-sidebar">
            <div class="section-stack">
                <section class="panel">
                    <header class="panel-heading">
                        <div>
                            <h2 class="flex items-center gap-2">
                                身份与安全
                                <BadgeCheck :size="15" class="text-primary" aria-hidden="true" />
                            </h2>
                            <p>账户资料、登录方式与访问授权的当前状态。</p>
                        </div>
                        <span class="status-badge" :class="security?.email_verified ? 'status-success' : 'status-warning'">
                            {{ security?.email_verified ? '邮箱已验证' : '邮箱未验证' }}
                        </span>
                    </header>
                    <div class="surface-body">
                        <div class="grid gap-2 sm:grid-cols-2">
                            <RouterLink
                                v-for="row in securityRows"
                                :key="row.label"
                                :to="row.to"
                                class="flex items-center gap-3 rounded-xl border border-border p-3 transition-colors hover:border-primary/30"
                            >
                                <span class="list-icon !h-9 !w-9"><component :is="row.icon" :size="15" aria-hidden="true" /></span>
                                <span class="min-w-0 flex-1">
                                    <span class="flex flex-wrap items-center gap-1.5">
                                        <span class="text-[11.5px] font-semibold">{{ row.label }}</span>
                                        <span class="status-badge" :class="row.tone">{{ row.value }}</span>
                                    </span>
                                    <span class="mt-1 block truncate text-[10px] text-muted-foreground">{{ row.hint }}</span>
                                </span>
                                <ArrowRight :size="13" class="shrink-0 text-muted-foreground" aria-hidden="true" />
                            </RouterLink>
                        </div>
                    </div>
                </section>

                <section class="panel">
                    <header class="panel-heading">
                        <div>
                            <h2 class="flex items-center gap-2"><AppWindow :size="15" class="text-primary" aria-hidden="true" />访问范围</h2>
                            <p>企业明确分配给你的应用环境数量。</p>
                        </div>
                        <RouterLink class="ui-button ui-button-outline" to="/account/apps">查看可访问应用</RouterLink>
                    </header>
                    <div class="metric-grid">
                        <article class="metric-card">
                            <span class="metric-label"><ShieldCheck :size="13" aria-hidden="true" />生产应用</span>
                            <strong class="metric-value">{{ access?.production ?? '—' }}</strong>
                        </article>
                        <article class="metric-card">
                            <span class="metric-label"><AppWindow :size="13" aria-hidden="true" />开发应用</span>
                            <strong class="metric-value">{{ access?.development ?? '—' }}</strong>
                        </article>
                    </div>
                </section>

                <section class="panel">
                    <header class="panel-heading">
                        <div>
                            <h2 class="flex items-center gap-2"><Network :size="15" class="text-primary" aria-hidden="true" />已绑定第三方身份</h2>
                            <p>第三方账号只用于认证身份，下游应用仍只看到统一身份。</p>
                        </div>
                        <RouterLink class="ui-button ui-button-outline" to="/account/identities">管理身份</RouterLink>
                    </header>
                    <div class="surface-body">
                        <p v-if="identities.error.value" role="alert" class="inline-error">
                            {{ identities.error.value }}
                            <button type="button" class="underline" @click="identities.refresh()">重试</button>
                        </p>
                        <div v-else-if="platformNames.length" class="flex flex-wrap gap-1.5">
                            <RouterLink
                                v-for="name in platformNames"
                                :key="name"
                                to="/account/identities"
                                class="status-badge status-brand"
                            >{{ name }}</RouterLink>
                        </div>
                        <p v-else class="text-[11.5px] text-muted-foreground">尚未绑定第三方身份。</p>
                    </div>
                </section>
            </div>

            <aside class="section-stack sticky-column">
                <section class="surface p-5">
                    <div class="flex items-center gap-3">
                        <span class="flex h-12 w-12 items-center justify-center rounded-2xl bg-primary text-lg font-semibold text-primary-foreground shadow-sm">
                            {{ avatar }}
                        </span>
                        <div class="min-w-0">
                            <p class="truncate text-sm font-semibold">{{ displayName }}</p>
                            <p class="mt-0.5 truncate text-[11px] text-muted-foreground">@{{ user.centerSession?.username }}</p>
                        </div>
                    </div>
                    <dl class="mt-5 space-y-3 border-t border-border pt-4 text-[11.5px]">
                        <div class="flex items-center justify-between gap-3">
                            <dt class="text-muted-foreground">邮箱</dt>
                            <dd class="truncate">{{ user.centerSession?.email || '未填写' }}</dd>
                        </div>
                        <div class="flex items-center justify-between gap-3">
                            <dt class="text-muted-foreground">账户类型</dt>
                            <dd>{{ user.centerSession?.person_kind === 'employee' ? '企业员工' : '受邀合作方' }}</dd>
                        </div>
                        <div class="flex items-center justify-between gap-3">
                            <dt class="text-muted-foreground">开发者资格</dt>
                            <dd>{{ user.centerSession?.developer_enabled ? '已开通' : '未开通' }}</dd>
                        </div>
                        <div class="flex items-center justify-between gap-3">
                            <dt class="text-muted-foreground">管理员</dt>
                            <dd>{{ user.centerSession?.administrator ? '是' : '否' }}</dd>
                        </div>
                        <div class="flex items-center justify-between gap-3">
                            <dt class="text-muted-foreground">会话有效至</dt>
                            <dd class="text-right">{{ expiry }}</dd>
                        </div>
                    </dl>
                </section>

                <section class="surface p-5">
                    <h2 class="text-xs font-semibold">快捷操作</h2>
                    <div class="mt-3 space-y-1.5">
                        <RouterLink
                            v-for="action in quickActions"
                            :key="action.label + action.to"
                            :to="action.to"
                            class="flex items-center gap-2 rounded-lg border border-border px-3 py-2 transition-colors hover:border-primary/30"
                        >
                            <component :is="action.icon" :size="14" class="shrink-0 text-muted-foreground" aria-hidden="true" />
                            <span class="min-w-0 flex-1">
                                <span class="block text-[11.5px] font-semibold">{{ action.label }}</span>
                                <span class="block text-[10px] text-muted-foreground">{{ action.hint }}</span>
                            </span>
                            <ArrowRight :size="12" class="shrink-0 text-muted-foreground" aria-hidden="true" />
                        </RouterLink>
                    </div>
                </section>
            </aside>
        </div>
    </div>
</template>
