<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import {
    AppWindow,
    FlaskConical,
    RefreshCw,
    Search,
    ShieldCheck,
    UserPlus,
    Users,
} from '@lucide/vue'
import { usePageContext } from '@/workspace/page-context'
import { useCursorPage } from '@/composables/use-cursor-page'
import { useAsyncQuery } from '@/composables/use-async-query'
import { useAsyncMutation } from '@/composables/use-async-mutation'
import { useOperationKey } from '@/composables/use-ephemeral-result'
import { emitToast } from '@/utils/toast'
import FailureFeedback from '@/components/Feedback/failure-feedback.vue'
import DataState from '@/components/workspace/data-state.vue'
import UiButton from '@/components/ui/button/button.vue'
import UiInput from '@/components/ui/input/input.vue'
import AccessTargetPicker from './access-target-picker.vue'
import AccessSourceBadges from './access-source-badges.vue'
import {
    batchAssignments,
    batchTestUsers,
    getAccessApp,
    listAccessAppMembers,
    listAccessApps,
} from '../../api/access'
import type {
    AccessAppSummary,
    AccessPick,
    AssignmentChange,
} from '../../api/access-type'
import type { AssignmentSummary } from '@/pages/developer/api/type'

const context = usePageContext()
const route = useRoute()
const router = useRouter()

const selectedId = computed(() => {
    const value = Number(route.params.id)
    return Number.isInteger(value) && value > 0 ? value : 0
})

const search = ref('')
const query = ref('')
let timer: number | undefined
watch(search, (value) => {
    window.clearTimeout(timer)
    timer = window.setTimeout(() => {
        query.value = value.trim()
    }, 240)
})
onBeforeUnmount(() => window.clearTimeout(timer))

const list = useCursorPage(
    () => `access-apps:${query.value}`,
    (after: number | undefined, signal) =>
        listAccessApps(after, signal, query.value || undefined),
    () => context.active.value,
)
const { data: apps, status, error, refreshing } = list
watch(query, () => list.first())

const detail = useAsyncQuery({
    key: () => `access-app:${selectedId.value}`,
    active: () => context.active.value && selectedId.value > 0,
    loader: (signal) => getAccessApp(selectedId.value, signal),
})
const { data: app, status: appStatus, error: appError } = detail

const memberSearch = ref('')
const memberQuery = ref('')
let memberTimer: number | undefined
watch(memberSearch, (value) => {
    window.clearTimeout(memberTimer)
    memberTimer = window.setTimeout(() => {
        memberQuery.value = value.trim()
    }, 240)
})
onBeforeUnmount(() => window.clearTimeout(memberTimer))
const members = useCursorPage(
    () => `access-app-members:${selectedId.value}:${memberQuery.value}`,
    (after: number | undefined, signal) =>
        listAccessAppMembers(selectedId.value, after, signal, memberQuery.value || undefined),
    () => context.active.value && selectedId.value > 0,
)
watch([selectedId, memberQuery], () => {
    if (selectedId.value) members.first()
})

const mutation = useAsyncMutation()
const { pending, error: writeError } = mutation
const operationKey = useOperationKey()

const directUsers = computed(
    () => app.value?.direct_assignments.filter((entry) => entry.target.kind === 'user') ?? [],
)
const directGroups = computed(
    () => app.value?.direct_assignments.filter((entry) => entry.target.kind === 'group') ?? [],
)
const selectedDirect = ref(new Set<string>())
const selectedTestUsers = ref(new Set<number>())
const failedPicks = ref<AccessPick[]>([])
const failedKind = ref<'account' | 'group'>('account')
const failedTestUsers = ref<AccessPick[]>([])

const directKey = (entry: AssignmentSummary) =>
    `${entry.target.kind}:${String(entry.target.id)}`
function toggleDirect(entry: AssignmentSummary) {
    const key = directKey(entry)
    const next = new Set(selectedDirect.value)
    if (next.has(key)) next.delete(key)
    else next.add(key)
    selectedDirect.value = next
}
function toggleTestUser(userId: number) {
    const next = new Set(selectedTestUsers.value)
    if (next.has(userId)) next.delete(userId)
    else next.add(userId)
    selectedTestUsers.value = next
}

const pickerOpen = ref(false)
const pickerKind = ref<'account' | 'group'>('account')
const pickerMode = ref<'access' | 'test'>('access')
const pickerTitle = computed(() =>
    pickerMode.value === 'test'
        ? '添加开发测试账户'
        : pickerKind.value === 'account'
          ? '添加生产访问账户'
          : '添加生产访问用户组',
)
const pickerExclude = computed(() => {
    if (pickerMode.value === 'test')
        return app.value?.test_users.map((user) => user.user_id) ?? []
    return (
        app.value?.direct_assignments.map((entry) =>
            entry.target.kind === 'user' ? Number(entry.target.id) : String(entry.target.id),
        ) ?? []
    )
})
function openPicker(kind: 'account' | 'group', mode: 'access' | 'test' = 'access') {
    pickerKind.value = kind
    pickerMode.value = mode
    pickerOpen.value = true
}

async function refreshAll() {
    await Promise.all([detail.refresh(), list.refresh(), members.first()])
}

function changesFor(picks: AccessPick[], kind: 'account' | 'group'): AssignmentChange[] {
    if (!app.value) return []
    return picks.map((pick) => ({
        application_id: app.value!.application_id,
        expected_revision: app.value!.revision,
        target:
            kind === 'account'
                ? { kind: 'user' as const, id: Number(pick.value) }
                : { kind: 'group' as const, id: String(pick.value) },
    }))
}

async function addTargets(picks: AccessPick[], kind: 'account' | 'group') {
    if (!app.value || !picks.length) return
    const changes = changesFor(picks, kind)
    if (!changes.length) return
    const done = await mutation.run(
        () =>
            batchAssignments(
                { present: true, changes },
                operationKey({ app: app.value!.application_id, present: true, changes }),
            ),
        async () => {
            failedPicks.value = []
            await refreshAll()
            emitToast({
                type: 'success',
                message: `已授予 ${picks.length} 个${kind === 'account' ? '账户' : '用户组'}`,
            })
        },
    )
    if (!done) {
        failedPicks.value = picks
        failedKind.value = kind
    }
}
async function retryTargets() {
    const picks = failedPicks.value
    const kind = failedKind.value
    await detail.refresh()
    await addTargets(picks, kind)
}

async function removeDirect(entries: AssignmentSummary[]) {
    if (!app.value || !entries.length) return
    const changes: AssignmentChange[] = entries.map((entry) => ({
        application_id: app.value!.application_id,
        expected_revision: app.value!.revision,
        target: entry.target,
    }))
    const groups = entries.filter((entry) => entry.target.kind === 'group')
    const content = groups.length
        ? `将移除 ${entries.length} 条直配；其中 ${groups.length} 个用户组授权会影响组内成员。仍通过用户组继承的账户不会失去访问。`
        : `将移除 ${entries.length} 条直配账户。仍通过用户组继承的账户不会失去访问。`
    const done = await mutation.confirm(
        {
            title: '移除直配',
            content,
            confirmText: '移除直配',
            destructive: true,
        },
        () =>
            batchAssignments(
                { present: false, changes },
                operationKey({ app: app.value!.application_id, present: false, changes }),
            ),
    )
    if (done) {
        selectedDirect.value = new Set()
        await refreshAll()
        emitToast({ type: 'success', message: '直配已移除' })
    }
}
async function removeSelectedDirect() {
    const selected = (app.value?.direct_assignments ?? []).filter((entry) =>
        selectedDirect.value.has(directKey(entry)),
    )
    await removeDirect(selected)
}

async function addTestUsers(picks: AccessPick[]) {
    if (!app.value || !picks.length) return
    const userIds = picks.map((pick) => Number(pick.value))
    const done = await mutation.run(
        () =>
            batchTestUsers(
                app.value!.application_id,
                app.value!.development_environment_id,
                {
                    present: true,
                    user_ids: userIds,
                    expected_revision: app.value!.revision,
                },
                operationKey({ app: app.value!.application_id, test: true, userIds }),
            ),
        async () => {
            failedTestUsers.value = []
            await refreshAll()
            emitToast({ type: 'success', message: `已添加 ${picks.length} 个测试账户` })
        },
    )
    if (!done) failedTestUsers.value = picks
}
async function retryTestUsers() {
    const picks = failedTestUsers.value
    await detail.refresh()
    await addTestUsers(picks)
}
async function removeTestUsers(userIds: number[]) {
    if (!app.value || !userIds.length) return
    const done = await mutation.confirm(
        {
            title: '移除测试账户',
            content: `将从开发环境移除 ${userIds.length} 个测试账户；生产访问不受影响。`,
            confirmText: '移除测试账户',
            destructive: true,
        },
        () =>
            batchTestUsers(
                app.value!.application_id,
                app.value!.development_environment_id,
                {
                    present: false,
                    user_ids: userIds,
                    expected_revision: app.value!.revision,
                },
                operationKey({ app: app.value!.application_id, test: false, userIds }),
            ),
    )
    if (done) {
        selectedTestUsers.value = new Set()
        await refreshAll()
        emitToast({ type: 'success', message: '测试账户已移除' })
    }
}
async function removeSelectedTestUsers() {
    await removeTestUsers([...selectedTestUsers.value])
}

function onPickerConfirm(picks: AccessPick[]) {
    if (pickerMode.value === 'test') void addTestUsers(picks)
    else void addTargets(picks, pickerKind.value)
}

function openApp(item: AccessAppSummary) {
    void router.push({ name: 'admin-access-apps', params: { id: item.application_id } })
}
</script>

<template>
    <div class="access-layout">
        <section class="panel access-list-panel">
            <div class="table-toolbar">
                <div class="search-box">
                    <Search :size="15" aria-hidden="true" />
                    <UiInput
                        id="access-app-search"
                        v-model="search"
                        clearable
                        placeholder="搜索应用名称或标识…"
                        aria-label="搜索应用"
                    />
                </div>
                <span class="toolbar-spacer text-[11px] text-muted-foreground">
                    {{ apps?.items.length ?? 0 }} 个应用{{ apps?.next ? '，还有更多' : '' }}
                </span>
                <UiButton variant="ghost" size="sm" :loading="refreshing" :disabled="refreshing" @click="list.refresh()">
                    <RefreshCw v-if="!refreshing" :size="13" aria-hidden="true" />刷新
                </UiButton>
            </div>
            <DataState
                :status="status"
                :error="error"
                :refreshing="refreshing"
                :empty="!apps?.items.length"
                empty-title="还没有应用"
                empty-description="配置应用后会显示在这里。"
                :skeleton-rows="3"
                @retry="list.refresh()"
            >
                <div class="access-list">
                    <button
                        v-for="item in apps?.items"
                        :key="item.application_id"
                        type="button"
                        class="access-list-item"
                        :class="{ 'is-active': item.application_id === selectedId }"
                        @click="openApp(item)"
                    >
                        <span class="flex min-w-0 items-start gap-2.5">
                            <span class="list-icon !h-8 !w-8"><AppWindow :size="15" aria-hidden="true" /></span>
                            <span class="min-w-0 flex-1">
                                <span class="flex flex-wrap items-center gap-1.5">
                                    <span class="truncate text-xs font-semibold">{{ item.name }}</span>
                                    <span class="status-badge" :class="item.active ? 'status-success' : 'status-muted'">
                                        {{ item.active ? '启用' : '停用' }}
                                    </span>
                                    <span v-if="item.pending_approval" class="status-badge status-warning">待审批</span>
                                </span>
                                <span class="mt-1 block text-[10.5px] text-muted-foreground">
                                    直配 {{ item.counts.direct_users }} 账户 · {{ item.counts.direct_groups }} 组 · 生效
                                    {{ item.counts.effective_users }}
                                </span>
                            </span>
                        </span>
                        <span class="mt-1 truncate text-[10px] text-muted-foreground">{{ item.description || '未填写说明' }}</span>
                    </button>
                </div>
                <div v-if="apps?.next" class="flex justify-center border-t border-border p-3">
                    <UiButton variant="outline" size="sm" :loading="refreshing" :disabled="refreshing" @click="list.next()">
                        加载更多应用
                    </UiButton>
                </div>
            </DataState>
        </section>

        <section class="access-detail">
            <section v-if="!selectedId" class="panel surface-body text-sm text-muted-foreground">
                从左侧选择一个应用，查看并管理它的生产访问与开发测试账户。
            </section>
            <DataState v-else :status="appStatus" :error="appError" @retry="detail.refresh()">
                <template v-if="app">
                    <FailureFeedback
                        :failure="mutation.failure.value"
                        :message="writeError"
                        :recovery-label="['reload', 'check-result'].includes(mutation.failure.value?.recovery ?? '') ? '重新加载并核对' : undefined"
                        :recover="refreshAll"
                    />
                    <section class="panel">
                        <header class="panel-heading">
                            <div class="min-w-0">
                                <h2 class="truncate">{{ app.name }}</h2>
                                <p class="mt-1 text-[11px] text-muted-foreground">
                                    应用 {{ app.application_id }} · 版本 {{ app.revision }} ·
                                    {{ app.active ? '启用中' : '已停用' }}
                                </p>
                            </div>
                            <div class="flex flex-wrap items-center gap-2">
                                <span class="status-badge" :class="app.active ? 'status-success' : 'status-muted'">
                                    {{ app.active ? '应用启用中' : '应用已停用' }}
                                </span>
                                <RouterLink
                                    class="ui-button ui-button-outline"
                                    :to="{ name: 'admin-app', params: { id: app.application_id } }"
                                >查看接入配置</RouterLink>
                            </div>
                        </header>
                        <div class="metric-grid">
                            <article class="metric-card">
                                <span class="metric-label"><UserPlus :size="13" aria-hidden="true" />直配账户</span>
                                <strong class="metric-value">{{ app.counts.direct_users }}</strong>
                            </article>
                            <article class="metric-card">
                                <span class="metric-label"><Users :size="13" aria-hidden="true" />直配用户组</span>
                                <strong class="metric-value">{{ app.counts.direct_groups }}</strong>
                            </article>
                            <article class="metric-card">
                                <span class="metric-label"><ShieldCheck :size="13" aria-hidden="true" />生效账户</span>
                                <strong class="metric-value">{{ app.counts.effective_users }}</strong>
                            </article>
                            <article class="metric-card">
                                <span class="metric-label"><FlaskConical :size="13" aria-hidden="true" />测试账户</span>
                                <strong class="metric-value">{{ app.counts.test_users }}</strong>
                            </article>
                        </div>
                    </section>

                    <section class="panel">
                        <header class="panel-heading">
                            <div>
                                <h2>生产访问</h2>
                                <p>生产环境只认直配与用户组继承；移除直配不会移除组继承。</p>
                            </div>
                            <div class="flex flex-wrap gap-2">
                                <UiButton variant="outline" :disabled="pending" @click="openPicker('account')">
                                    添加账户
                                </UiButton>
                                <UiButton variant="outline" :disabled="pending" @click="openPicker('group')">
                                    添加用户组
                                </UiButton>
                                <UiButton
                                    variant="outline"
                                    :disabled="pending || !selectedDirect.size"
                                    @click="removeSelectedDirect"
                                >移除所选直配</UiButton>
                            </div>
                        </header>
                        <div class="surface-body space-y-4">
                            <div v-if="failedPicks.length" class="flex flex-wrap items-center gap-2 rounded-lg border border-warning/30 bg-warning/[0.05] p-3 text-[11px]">
                                <span>上次授予未提交：{{ failedPicks.map((pick) => pick.label).join('、') }}</span>
                                <UiButton variant="outline" size="sm" :disabled="pending" @click="retryTargets">重新核对并重试</UiButton>
                                <UiButton variant="ghost" size="sm" :disabled="pending" @click="failedPicks = []">放弃</UiButton>
                            </div>

                            <div class="grid gap-4 md:grid-cols-2">
                                <div>
                                    <p class="mb-2 text-[10.5px] font-semibold uppercase tracking-wider text-muted-foreground">
                                        直配账户 · {{ directUsers.length }}
                                    </p>
                                    <div class="space-y-1.5">
                                        <div v-for="entry in directUsers" :key="directKey(entry)" class="access-row">
                                            <input
                                                type="checkbox"
                                                :checked="selectedDirect.has(directKey(entry))"
                                                @change="toggleDirect(entry)"
                                            />
                                            <span class="min-w-0 flex-1">
                                                <span class="block truncate text-[11.5px] font-semibold">{{ entry.label }}</span>
                                                <span class="block truncate text-[10px] text-muted-foreground">{{ entry.secondary }}</span>
                                            </span>
                                            <button
                                                type="button"
                                                class="icon-button text-destructive"
                                                :disabled="pending"
                                                title="移除直配"
                                                @click="removeDirect([entry])"
                                            >×</button>
                                        </div>
                                        <p v-if="!directUsers.length" class="text-[11px] text-muted-foreground">尚无直配账户。</p>
                                    </div>
                                </div>
                                <div>
                                    <p class="mb-2 text-[10.5px] font-semibold uppercase tracking-wider text-muted-foreground">
                                        直配用户组 · {{ directGroups.length }}
                                    </p>
                                    <div class="space-y-1.5">
                                        <div v-for="entry in directGroups" :key="directKey(entry)" class="access-row">
                                            <input
                                                type="checkbox"
                                                :checked="selectedDirect.has(directKey(entry))"
                                                @change="toggleDirect(entry)"
                                            />
                                            <span class="min-w-0 flex-1">
                                                <span class="block truncate text-[11.5px] font-semibold">{{ entry.label }}</span>
                                                <span class="block truncate text-[10px] text-muted-foreground">{{ entry.secondary }}</span>
                                            </span>
                                            <button
                                                type="button"
                                                class="icon-button text-destructive"
                                                :disabled="pending"
                                                title="移除组授权"
                                                @click="removeDirect([entry])"
                                            >×</button>
                                        </div>
                                        <p v-if="!directGroups.length" class="text-[11px] text-muted-foreground">尚无直配用户组。</p>
                                    </div>
                                </div>
                            </div>

                            <div class="border-t border-border pt-4">
                                <div class="mb-2 flex flex-wrap items-center justify-between gap-2">
                                    <p class="text-[10.5px] font-semibold uppercase tracking-wider text-muted-foreground">
                                        生效账户 · {{ app.counts.effective_users }}
                                    </p>
                                    <div class="search-box mr-0 w-56">
                                        <Search :size="13" aria-hidden="true" />
                                        <UiInput
                                            id="access-app-member-search"
                                            v-model="memberSearch"
                                            clearable
                                            placeholder="搜索生效账户…"
                                            aria-label="搜索生效账户"
                                        />
                                    </div>
                                </div>
                                <DataState
                                    :status="members.status.value"
                                    :error="members.error.value"
                                    :refreshing="members.refreshing.value"
                                    :empty="!members.data.value?.items.length"
                                    empty-title="没有匹配的生效账户"
                                    empty-description="调整搜索词或先分配访问。"
                                    :skeleton-rows="2"
                                    @retry="members.refresh()"
                                >
                                    <div class="space-y-1.5">
                                        <div
                                            v-for="member in members.data.value?.items"
                                            :key="member.user_id"
                                            class="access-row"
                                        >
                                            <span class="flex h-7 w-7 items-center justify-center rounded-lg bg-secondary text-[10px] font-semibold">
                                                {{ (member.nickname || member.username).slice(0, 1).toUpperCase() }}
                                            </span>
                                            <span class="min-w-0 flex-1">
                                                <span class="block truncate text-[11.5px] font-semibold">
                                                    {{ member.nickname || member.username }}
                                                    <span class="font-normal text-muted-foreground">@{{ member.username }}</span>
                                                    <span v-if="!member.enabled" class="status-badge status-muted ml-1">已停用</span>
                                                </span>
                                                <AccessSourceBadges class="mt-1" :sources="member.sources" />
                                            </span>
                                        </div>
                                    </div>
                                    <div v-if="members.data.value?.next" class="mt-3 flex justify-center">
                                        <UiButton variant="outline" size="sm" :disabled="members.refreshing.value" @click="members.next()">
                                            下一页生效账户
                                        </UiButton>
                                    </div>
                                </DataState>
                            </div>
                        </div>
                    </section>

                    <section class="panel">
                        <header class="panel-heading">
                            <div>
                                <h2>开发测试账户</h2>
                                <p>仅开发环境生效，不影响生产访问。</p>
                            </div>
                            <div class="flex gap-2">
                                <UiButton variant="outline" :disabled="pending" @click="openPicker('account', 'test')">
                                    添加测试账户
                                </UiButton>
                                <UiButton
                                    variant="outline"
                                    :disabled="pending || !selectedTestUsers.size"
                                    @click="removeSelectedTestUsers"
                                >移除所选测试账户</UiButton>
                            </div>
                        </header>
                        <div class="surface-body space-y-3">
                            <div v-if="failedTestUsers.length" class="flex flex-wrap items-center gap-2 rounded-lg border border-warning/30 bg-warning/[0.05] p-3 text-[11px]">
                                <span>上次添加未提交：{{ failedTestUsers.map((pick) => pick.label).join('、') }}</span>
                                <UiButton variant="outline" size="sm" :disabled="pending" @click="retryTestUsers">重新核对并重试</UiButton>
                                <UiButton variant="ghost" size="sm" :disabled="pending" @click="failedTestUsers = []">放弃</UiButton>
                            </div>
                            <div class="space-y-1.5">
                                <div
                                    v-for="user in app.test_users"
                                    :key="user.user_id"
                                    class="access-row"
                                >
                                    <input
                                        type="checkbox"
                                        :checked="selectedTestUsers.has(user.user_id)"
                                        @change="toggleTestUser(user.user_id)"
                                    />
                                    <span class="min-w-0 flex-1">
                                        <span class="block truncate text-[11.5px] font-semibold">{{ user.nickname || user.username }}</span>
                                        <span class="block truncate text-[10px] text-muted-foreground">@{{ user.username }} · 账户 {{ user.user_id }}</span>
                                    </span>
                                </div>
                                <p v-if="!app.test_users.length" class="text-[11px] text-muted-foreground">尚未添加测试账户。</p>
                            </div>
                        </div>
                    </section>
                </template>
            </DataState>
        </section>

        <AccessTargetPicker
            v-model:open="pickerOpen"
            :title="pickerTitle"
            :kind="pickerKind"
            input-id="access-app-target-search"
            :exclude-values="pickerExclude"
            @confirm="onPickerConfirm"
        />
    </div>
</template>

<style scoped>
.access-layout {
    display: grid;
    grid-template-columns: minmax(260px, 0.72fr) minmax(0, 1.65fr);
    gap: 16px;
    align-items: start;
}
.access-list-panel {
    overflow: hidden;
}
.access-list {
    max-height: calc(100vh - 230px);
    overflow: auto;
}
.access-list-item {
    display: block;
    width: 100%;
    padding: 12px 14px;
    border-bottom: 1px solid hsl(var(--border));
    text-align: left;
    transition: background 120ms ease, border-color 120ms ease;
}
.access-list-item:hover {
    background: hsl(var(--accent) / 0.35);
}
.access-list-item.is-active {
    background: hsl(var(--primary) / 0.08);
    box-shadow: inset 3px 0 0 hsl(var(--primary));
}
.access-detail {
    display: grid;
    gap: 14px;
    min-width: 0;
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
@media (max-width: 1023px) {
    .access-layout {
        grid-template-columns: minmax(0, 1fr);
    }
    .access-list {
        max-height: 320px;
    }
}
</style>
