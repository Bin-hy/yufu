<script setup lang="ts">
import { computed } from 'vue'
import { useRouter } from 'vue-router'
import {
    AppWindow,
    ArrowRight,
    Clock,
    Command,
    KeyRound,
    ScrollText,
    ShieldCheck,
    TriangleAlert,
    Users,
} from '@lucide/vue'
import { navigationFor } from '@/router/navigation'
import PageHeader from '@/components/workspace/page-header.vue'
import UiButton from '@/components/ui/button/button.vue'
import RelativeTime from '@/components/workspace/relative-time.vue'
import { useUserStore } from '@/pinia/stores/user'
import { useCommandStore } from '@/pinia/stores/command'
import { useShortcutLabel } from '@/composables/use-platform'
import { usePageContext } from '@/workspace/page-context'
import { useAsyncQuery } from '@/composables/use-async-query'
import { getAccountOverview, getDeveloperOverview } from '@/pages/account/api/overview'
import { getApplications } from '@/pages/account/api'
import { getOverview } from '@/pages/admin/api'
import {
    activityLabel,
    activityResultLabel,
    activityResultTone,
} from '@/lib/activity-labels'
import type { PersonalApplication } from '@/pages/account/api/type'

const user = useUserStore(),
    router = useRouter(),
    command = useCommandStore(),
    context = usePageContext(),
    { commandKey } = useShortcutLabel()

const descriptions: Record<string, string> = {
    'account-overview': '查看身份、访问、安全与近期活动。',
    'account-profile': '更新显示名称、邮箱与账户安全设置。',
    'account-apps': '查看企业已明确分配给你的应用环境。',
    'account-consents': '检查并撤回应用对账户资料的访问授权。',
    'account-sessions': '查看登录设备与会话，及时撤销异常访问。',
    'account-identities': '管理绑定的第三方登录身份。',
    'developer-apps': '注册与维护应用，管理开发和生产的接入配置。',
    'admin-accounts': '邀请成员、调整账户资格并签发重置链接。',
    'admin-access-apps': '统一管理应用、用户组与账户之间的访问授权。',
    'admin-apps': '审批生产接入，查看应用配置与访问分配。',
    'admin-migrations': '扫描历史客户端，明确归属后纳入统一治理。',
    'admin-audit': '查询账户、应用与授权操作的完整摘要。',
    'admin-deliveries': '追踪退出通知投递与失败重试状态。',
}
const shortcuts = computed(() =>
    navigationFor(user.centerSession)
        .flatMap((group) => group.items)
        .filter((item) => item.name !== 'dashboard-home')
        .map((item) => ({
            ...item,
            group: navigationFor(user.centerSession).find((group) => group.items.includes(item))?.title ?? '',
            description: descriptions[item.name] ?? '进入' + item.title + '。',
        })),
)
const displayName = computed(
    () => user.userInfo?.nickname || user.userInfo?.username || '欢迎回来',
)
const avatar = computed(() => displayName.value.slice(0, 1).toUpperCase())
const roleLabel = computed(() =>
    user.centerSession?.administrator
        ? '企业管理员'
        : user.centerSession?.developer_enabled
            ? '开发者'
            : '企业成员',
)
const expiry = computed(() => {
    const value = user.centerSession?.expires_at
    return value ? new Date(value * 1000).toLocaleString('zh-CN') : '当前会话'
})

const overview = useAsyncQuery({
    key: 'workbench-account-overview',
    active: () => context.active.value,
    loader: getAccountOverview,
})
const quickApps = useAsyncQuery({
    key: 'workbench-quick-apps',
    active: () => context.active.value,
    loader: async (signal) => {
        const [production, development] = await Promise.all([
            getApplications(undefined, signal, 'production', undefined, 4),
            getApplications(undefined, signal, 'development', undefined, 4),
        ])
        return [...production.items, ...development.items].slice(0, 4)
    },
})
const developer = useAsyncQuery({
    key: 'workbench-developer-overview',
    active: () => context.active.value && !!user.centerSession?.developer_enabled,
    loader: getDeveloperOverview,
})
const administrator = useAsyncQuery({
    key: 'workbench-admin-overview',
    active: () => context.active.value && !!user.centerSession?.administrator,
    loader: getOverview,
})

const securityItems = computed(() => {
    const security = overview.data.value?.security
    return [
        {
            label: '邮箱验证',
            value: security ? (security.email_verified ? '已验证' : '未验证') : '—',
            to: '/account/profile',
            icon: ShieldCheck,
        },
        {
            label: '第三方身份',
            value: security ? `${security.external_identities} 个` : '—',
            to: '/account/identities',
            icon: KeyRound,
        },
        {
            label: '有效会话',
            value: security ? `${security.active_centers + security.active_rp_sessions} 个` : '—',
            to: '/account/sessions',
            icon: Users,
        },
        {
            label: '资料授权',
            value: security ? `${security.consents} 个` : '—',
            to: '/account/consents',
            icon: AppWindow,
        },
    ]
})
const developerTodos = computed(() => {
    const data = developer.data.value
    return [
        { label: '待审批生产', count: data?.pending_approvals ?? 0, to: { name: 'developer-apps' } },
        { label: '停用应用', count: data?.inactive_apps ?? 0, to: { name: 'developer-apps' } },
        { label: '缺生效配置', count: data?.environments_without_active_config ?? 0, to: { name: 'developer-apps' } },
        { label: '缺内省凭据', count: data?.environments_without_reader ?? 0, to: { name: 'developer-apps' } },
    ]
})
const adminAttention = computed(() => {
    const data = administrator.data.value
    if (!data) return []
    const entries: { label: string; count: number; to: { name: string } }[] = []
    if (data.approvals?.pending) entries.push({ label: '待审批生产配置', count: data.approvals.pending, to: { name: 'admin-apps' } })
    const failed = (data.deliveries?.permanent_failure ?? 0) + (data.deliveries?.retry ?? 0)
    if (failed) entries.push({ label: '失败或待重试退出通知', count: failed, to: { name: 'admin-deliveries' } })
    if (data.migrations?.unmanaged) entries.push({ label: '待纳管历史客户端', count: data.migrations.unmanaged, to: { name: 'admin-migrations' } })
    if (data.audit?.recent_failures) entries.push({ label: '近 24h 非成功审计', count: data.audit.recent_failures, to: { name: 'admin-audit' } })
    return entries
})
const recentEvents = computed(() => overview.data.value?.recent_events ?? [])

function openApp(app: PersonalApplication) {
    if (app.launchable)
        window.location.assign(
            `/api/v1/account/apps/${encodeURIComponent(app.environment_id)}/launch`,
        )
    else void router.push('/account/apps')
}
</script>
<template>
    <div class="workspace-page">
        <PageHeader
            title="工作台"
            eyebrow="OVERVIEW"
            hint="集中查看身份、访问范围、安全状态、近期活动与需要跟进的事项。"
        >
            <UiButton variant="outline" @click="command.show()">
                <Command :size="14" aria-hidden="true" />搜索
                <kbd class="kbd">{{ commandKey }}</kbd>
            </UiButton>
        </PageHeader>

        <section class="hero-panel">
            <div class="hero-copy">
                <div class="page-eyebrow !mb-4">IDENTITY & ACCESS</div>
                <h2>你好，{{ displayName }}</h2>
                <div class="hero-badges">
                    <span><ShieldCheck :size="13" aria-hidden="true" />统一身份</span>
                    <span><KeyRound :size="13" aria-hidden="true" />会话保护</span>
                    <span><ScrollText :size="13" aria-hidden="true" />审计写入</span>
                </div>
                <div class="flex flex-wrap items-center gap-2.5">
                    <UiButton @click="router.push('/account')">
                        账户概览<ArrowRight :size="14" aria-hidden="true" />
                    </UiButton>
                    <UiButton variant="outline" @click="router.push('/account/apps')">
                        可访问应用
                    </UiButton>
                </div>
                <p v-if="user.identityError" role="alert" class="inline-error mt-4">
                    {{ user.identityError }}
                    <button type="button" class="underline" @click="user.ensureSession">重新获取身份</button>
                </p>
            </div>
            <aside class="identity-card" aria-label="当前身份">
                <div class="identity-card-top">
                    <span class="identity-avatar">{{ avatar }}</span>
                    <span class="status-badge status-success">
                        <span class="status-dot" aria-hidden="true" />已验证
                    </span>
                </div>
                <div>
                    <p class="identity-name">{{ displayName }}</p>
                    <p class="identity-username">@{{ user.centerSession?.username }}</p>
                </div>
                <dl class="identity-list">
                    <div><dt>账户角色</dt><dd>{{ roleLabel }}</dd></div>
                    <div><dt>人员类型</dt><dd>{{ user.centerSession?.person_kind === 'employee' ? '企业员工' : '受邀合作方' }}</dd></div>
                    <div><dt>会话有效至</dt><dd>{{ expiry }}</dd></div>
                </dl>
                <div class="identity-card-footer">
                    <ShieldCheck :size="14" aria-hidden="true" />
                    主体 ID {{ user.centerSession?.sub }}
                </div>
            </aside>
        </section>

        <div class="metric-grid mt-4">
            <RouterLink class="metric-card transition-colors hover:border-primary/40" to="/account/apps">
                <span class="metric-label"><AppWindow :size="13" aria-hidden="true" />已分配生产应用</span>
                <strong class="metric-value">{{ overview.data.value?.access.production ?? '—' }}</strong>
            </RouterLink>
            <RouterLink class="metric-card transition-colors hover:border-primary/40" to="/account/apps">
                <span class="metric-label"><AppWindow :size="13" aria-hidden="true" />已分配开发应用</span>
                <strong class="metric-value">{{ overview.data.value?.access.development ?? '—' }}</strong>
            </RouterLink>
            <RouterLink class="metric-card transition-colors hover:border-primary/40" to="/account/sessions">
                <span class="metric-label"><Users :size="13" aria-hidden="true" />有效会话</span>
                <strong class="metric-value">
                    {{ overview.data.value ? overview.data.value.security.active_centers + overview.data.value.security.active_rp_sessions : '—' }}
                </strong>
            </RouterLink>
            <RouterLink class="metric-card transition-colors hover:border-primary/40" to="/account/consents">
                <span class="metric-label"><KeyRound :size="13" aria-hidden="true" />资料授权</span>
                <strong class="metric-value">{{ overview.data.value?.security.consents ?? '—' }}</strong>
            </RouterLink>
        </div>

        <p v-if="overview.error.value" role="alert" class="inline-error mt-4">
            {{ overview.error.value }}
            <button type="button" class="underline" @click="overview.refresh()">重试</button>
        </p>

        <div class="content-grid content-grid-2 mt-5">
            <section class="panel">
                <header class="panel-heading">
                    <div>
                        <h2 class="flex items-center gap-2"><AppWindow :size="15" class="text-primary" aria-hidden="true" />我的访问</h2>
                        <p>企业明确分配给你的应用环境；快捷入口优先生产环境。</p>
                    </div>
                    <RouterLink class="ui-button ui-button-outline" to="/account/apps">查看全部</RouterLink>
                </header>
                <div class="surface-body">
                    <p v-if="quickApps.error.value" role="alert" class="inline-error">
                        {{ quickApps.error.value }}
                        <button type="button" class="underline" @click="quickApps.refresh()">重试</button>
                    </p>
                    <div v-else-if="quickApps.data.value?.length" class="grid gap-2 sm:grid-cols-2">
                        <button
                            v-for="app in quickApps.data.value"
                            :key="app.environment_id"
                            type="button"
                            class="access-row text-left"
                            @click="openApp(app)"
                        >
                            <span class="list-icon !h-8 !w-8"><AppWindow :size="14" aria-hidden="true" /></span>
                            <span class="min-w-0 flex-1">
                                <span class="block truncate text-[11.5px] font-semibold">{{ app.name }}</span>
                                <span class="block truncate text-[10px] text-muted-foreground">
                                    {{ app.environment === 'production' ? '生产环境' : '开发环境' }} ·
                                    {{ app.launchable ? '可直接打开' : '从应用登录入口访问' }}
                                </span>
                                <span v-if="app.sources?.length" class="mt-1 flex flex-wrap gap-1">
                                    <span v-for="source in app.sources" :key="source.kind + ':' + source.source_id" class="status-badge status-muted">{{ source.label }}</span>
                                </span>
                            </span>
                            <ArrowRight :size="14" class="shrink-0 text-muted-foreground" aria-hidden="true" />
                        </button>
                    </div>
                    <p v-else-if="quickApps.status.value === 'ready'" class="text-[11.5px] text-muted-foreground">
                        尚无明确分配的应用。联系管理员分配访问。
                    </p>
                    <p v-else class="text-[11.5px] text-muted-foreground">正在读取可访问应用…</p>
                </div>
            </section>

            <section class="panel">
                <header class="panel-heading">
                    <div>
                        <h2 class="flex items-center gap-2"><ShieldCheck :size="15" class="text-primary" aria-hidden="true" />安全状态</h2>
                        <p>邮箱、第三方身份、会话与资料授权。</p>
                    </div>
                    <RouterLink class="ui-button ui-button-outline" to="/account">账户概览</RouterLink>
                </header>
                <div class="surface-body">
                    <div class="grid gap-2 sm:grid-cols-2">
                        <RouterLink
                            v-for="item in securityItems"
                            :key="item.label"
                            :to="item.to"
                            class="access-row"
                        >
                            <span class="list-icon !h-8 !w-8"><component :is="item.icon" :size="14" aria-hidden="true" /></span>
                            <span class="min-w-0 flex-1">
                                <span class="block text-[10.5px] text-muted-foreground">{{ item.label }}</span>
                                <span class="block text-[12px] font-semibold">{{ item.value }}</span>
                            </span>
                            <ArrowRight :size="13" class="shrink-0 text-muted-foreground" aria-hidden="true" />
                        </RouterLink>
                    </div>
                </div>
            </section>
        </div>

        <div class="content-grid content-grid-2 mt-4">
            <section class="panel">
                <header class="panel-heading">
                    <div>
                        <h2 class="flex items-center gap-2"><Clock :size="15" class="text-primary" aria-hidden="true" />近期活动</h2>
                        <p>最近的安全相关操作，仅显示当前账户。</p>
                    </div>
                </header>
                <div class="surface-body">
                    <div v-if="recentEvents.length" class="space-y-1.5">
                        <article v-for="event in recentEvents" :key="event.id" class="access-row">
                            <span class="min-w-0 flex-1">
                                <span class="flex flex-wrap items-center gap-1.5">
                                    <span class="text-[11.5px] font-semibold">{{ activityLabel(event.action) }}</span>
                                    <span class="status-badge" :class="activityResultTone(event.result)">{{ activityResultLabel(event.result) }}</span>
                                </span>
                                <span class="mt-0.5 block text-[10px] text-muted-foreground">
                                    {{ event.object_kind }} {{ event.object_id }} ·
                                    <RelativeTime :at="event.happened_at" />
                                </span>
                            </span>
                        </article>
                    </div>
                    <p v-else-if="overview.status.value === 'ready'" class="text-[11.5px] text-muted-foreground">暂无近期安全活动。</p>
                    <p v-else class="text-[11.5px] text-muted-foreground">正在读取近期活动…</p>
                </div>
            </section>

            <section v-if="user.centerSession?.developer_enabled" class="panel">
                <header class="panel-heading">
                    <div>
                        <h2 class="flex items-center gap-2"><AppWindow :size="15" class="text-primary" aria-hidden="true" />开发者待办</h2>
                        <p>仅统计你维护的应用。</p>
                    </div>
                    <RouterLink class="ui-button ui-button-outline" :to="{ name: 'developer-apps' }">开发者控制台</RouterLink>
                </header>
                <div class="surface-body">
                    <p v-if="developer.error.value" role="alert" class="inline-error">
                        {{ developer.error.value }}
                        <button type="button" class="underline" @click="developer.refresh()">重试</button>
                    </p>
                    <div v-else class="grid gap-2 sm:grid-cols-2">
                        <RouterLink v-for="item in developerTodos" :key="item.label" :to="item.to" class="access-row">
                            <span class="min-w-0 flex-1 text-[11.5px]">{{ item.label }}</span>
                            <span class="status-badge" :class="item.count ? 'status-warning' : 'status-muted'">{{ item.count }}</span>
                        </RouterLink>
                    </div>
                </div>
            </section>

            <section v-if="user.centerSession?.administrator" class="panel">
                <header class="panel-heading">
                    <div>
                        <h2 class="flex items-center gap-2"><TriangleAlert :size="15" class="text-warning" aria-hidden="true" />管理员待办</h2>
                        <p>企业身份治理中需要跟进的事项。</p>
                    </div>
                    <RouterLink class="ui-button ui-button-outline" :to="{ name: 'admin-overview' }">管理总览</RouterLink>
                </header>
                <div class="surface-body">
                    <p v-if="administrator.error.value" role="alert" class="inline-error">
                        {{ administrator.error.value }}
                        <button type="button" class="underline" @click="administrator.refresh()">重试</button>
                    </p>
                    <div v-else-if="adminAttention.length" class="space-y-1.5">
                        <RouterLink v-for="item in adminAttention" :key="item.label" :to="item.to" class="access-row">
                            <span class="min-w-0 flex-1 text-[11.5px]">{{ item.label }}</span>
                            <span class="status-badge status-warning">{{ item.count }}</span>
                        </RouterLink>
                    </div>
                    <p v-else class="text-[11.5px] text-muted-foreground">暂无待办事项。</p>
                </div>
            </section>
        </div>

        <div class="page-section-title mt-5">
            <h2>快捷入口</h2>
            <span class="status-badge status-muted">{{ shortcuts.length }}</span>
        </div>
        <div class="grid gap-3 md:grid-cols-2 xl:grid-cols-3">
            <router-link
                v-for="item in shortcuts"
                :key="item.name"
                :to="{ name: item.name }"
                class="shortcut-card group"
                :title="item.description"
            >
                <span class="shortcut-icon">
                    <component :is="item.icon" :size="18" aria-hidden="true" />
                </span>
                <span class="min-w-0 flex-1">
                    <span class="shortcut-group">{{ item.group }}</span>
                    <span class="shortcut-title">{{ item.title }}</span>
                </span>
                <ArrowRight
                    :size="15"
                    class="mt-0.5 shrink-0 text-muted-foreground/50 transition-all group-hover:translate-x-0.5 group-hover:text-primary"
                    aria-hidden="true"
                />
            </router-link>
        </div>
    </div>
</template>

<style scoped>
.hero-panel {
    display: grid;
    grid-template-columns: minmax(0, 1.35fr) minmax(280px, 0.65fr);
    gap: 28px;
    padding: 28px;
    border: 1px solid hsl(var(--border));
    border-radius: 18px;
    background:
        radial-gradient(700px 320px at 100% 0%, hsl(var(--primary) / 0.12), transparent 62%),
        hsl(var(--card));
    box-shadow: var(--shadow-sm);
}
.hero-copy h2 {
    margin: 0;
    font-size: clamp(26px, 3vw, 34px);
    line-height: 1.16;
    font-weight: 650;
    letter-spacing: -0.045em;
}
.hero-badges {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin: 14px 0 20px;
}
.hero-badges span {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 5px 9px;
    border: 1px solid hsl(var(--border));
    border-radius: 999px;
    background: hsl(var(--muted) / 0.35);
    color: hsl(var(--muted-foreground));
    font-size: 10.5px;
    font-weight: 600;
}
.identity-card {
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 18px;
    border: 1px solid hsl(var(--border));
    border-radius: 14px;
    background: hsl(var(--card) / 0.75);
    backdrop-filter: blur(10px);
    box-shadow: var(--shadow-sm);
}
.identity-card-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
}
.identity-avatar {
    width: 46px;
    height: 46px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: 13px;
    background: linear-gradient(145deg, hsl(var(--primary)), hsl(var(--primary) / 0.68));
    color: hsl(var(--primary-foreground));
    font-size: 18px;
    font-weight: 700;
    box-shadow: 0 8px 20px -8px hsl(var(--primary) / 0.7);
}
.identity-name {
    margin: 0;
    font-size: 22px;
    font-weight: 650;
    letter-spacing: -0.035em;
}
.identity-username {
    margin-top: 2px;
    color: hsl(var(--muted-foreground));
    font-size: 11.5px;
}
.identity-list {
    display: grid;
    gap: 8px;
    margin: 0;
    padding-top: 14px;
    border-top: 1px solid hsl(var(--border));
}
.identity-list > div {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
}
.identity-list dt {
    color: hsl(var(--muted-foreground));
    font-size: 10.5px;
}
.identity-list dd {
    margin: 0;
    font-size: 11.5px;
    font-weight: 600;
    text-align: right;
}
.identity-card-footer {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: auto;
    padding-top: 12px;
    border-top: 1px solid hsl(var(--border));
    color: hsl(var(--muted-foreground));
    font-size: 10.5px;
}
.access-row {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 7px 9px;
    border: 1px solid hsl(var(--border));
    border-radius: 8px;
    background: hsl(var(--card));
}
.access-row:hover {
    border-color: hsl(var(--primary) / 0.25);
}
.shortcut-card {
    display: flex;
    align-items: flex-start;
    gap: 13px;
    padding: 16px;
    border: 1px solid hsl(var(--border));
    border-radius: 12px;
    background: hsl(var(--card));
    box-shadow: var(--shadow-sm);
    transition:
        border-color 140ms ease,
        box-shadow 140ms ease,
        transform 140ms ease;
}
.shortcut-card:hover {
    border-color: hsl(var(--primary) / 0.4);
    box-shadow: var(--shadow-md);
    transform: translateY(-1px);
}
.shortcut-icon {
    width: 38px;
    height: 38px;
    flex: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: 10px;
    background: hsl(var(--secondary));
    color: hsl(var(--secondary-foreground));
}
.shortcut-group {
    display: block;
    color: hsl(var(--muted-foreground));
    font-size: 9.5px;
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    margin-bottom: 3px;
}
.shortcut-title {
    display: block;
    font-size: 13.5px;
    font-weight: 650;
    letter-spacing: -0.01em;
}
@media (max-width: 1023px) {
    .hero-panel {
        grid-template-columns: minmax(0, 1fr);
    }
}
</style>
