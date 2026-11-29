<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { AppWindow, RefreshCw, Search, ShieldCheck, UserRound, Users } from '@lucide/vue'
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
    getAccessAccount,
    listAccessAccountApps,
    listAccessAccounts,
} from '../../api/access'
import type { AccessPick, AssignmentChange } from '../../api/access-type'
import type { AccessDirectApp } from '../../api/access-type'

const context = usePageContext()
const route = useRoute()
const router = useRouter()

const selectedId = computed(() => {
    const value = Number(route.params.id)
    return Number.isInteger(value) && value > 0 ? value : 0
})

const search = ref('')
const query = ref('')
const status = ref<'all' | 'active' | 'disabled'>('all')
const enabled = computed(() =>
    status.value === 'all' ? undefined : status.value === 'active',
)
let timer: number | undefined
watch(search, (value) => {
    window.clearTimeout(timer)
    timer = window.setTimeout(() => {
        query.value = value.trim()
    }, 240)
})
onBeforeUnmount(() => window.clearTimeout(timer))
const list = useCursorPage(
    () => `access-accounts:${query.value}:${status.value}`,
    (after: number | undefined, signal) =>
        listAccessAccounts(after, signal, query.value || undefined, enabled.value),
    () => context.active.value,
)
const { data: accounts, status: listStatus, error, refreshing } = list
watch([query, status], () => list.first())

const detail = useAsyncQuery({
    key: () => `access-account:${selectedId.value}`,
    active: () => context.active.value && selectedId.value > 0,
    loader: (signal) => getAccessAccount(selectedId.value, signal),
})
const { data: account, status: accountStatus, error: accountError } = detail

const appSearch = ref('')
const appQuery = ref('')
let appTimer: number | undefined
watch(appSearch, (value) => {
    window.clearTimeout(appTimer)
    appTimer = window.setTimeout(() => {
        appQuery.value = value.trim()
    }, 240)
})
onBeforeUnmount(() => window.clearTimeout(appTimer))
const effectiveApps = useCursorPage(
    () => `access-account-apps:${selectedId.value}:${appQuery.value}`,
    (after: number | undefined, signal) =>
        listAccessAccountApps(
            selectedId.value,
            after,
            signal,
            appQuery.value || undefined,
        ),
    () => context.active.value && selectedId.value > 0,
)
watch([selectedId, appQuery], () => {
    if (selectedId.value) effectiveApps.first()
})

const mutation = useAsyncMutation()
const { pending, error: writeError } = mutation
const operationKey = useOperationKey()

const selectedDirectApps = ref(new Set<number>())
const failedPicks = ref<AccessPick[]>([])
const pickerOpen = ref(false)

function toggleDirectApp(appId: number) {
    const next = new Set(selectedDirectApps.value)
    if (next.has(appId)) next.delete(appId)
    else next.add(appId)
    selectedDirectApps.value = next
}
function openPicker() {
    pickerOpen.value = true
}
const pickerExclude = computed(
    () => account.value?.direct_applications.map((app) => app.application_id) ?? [],
)

async function refreshAll() {
    await Promise.all([detail.refresh(), list.refresh(), effectiveApps.first()])
}

async function addApps(picks: AccessPick[]) {
    if (!account.value || !picks.length) return
    const changes: AssignmentChange[] = picks
        .filter((pick) => pick.revision != null)
        .map((pick) => ({
            application_id: Number(pick.value),
            expected_revision: pick.revision!,
            target: { kind: 'user', id: account.value!.user_id },
        }))
    if (!changes.length) return
    const done = await mutation.run(
        () =>
            batchAssignments(
                { present: true, changes },
                operationKey({ user: account.value!.user_id, present: true, changes }),
            ),
        async () => {
            failedPicks.value = []
            await refreshAll()
            emitToast({ type: 'success', message: `已添加 ${changes.length} 个直配应用` })
        },
    )
    if (!done) failedPicks.value = picks
}
async function retryApps() {
    const picks = failedPicks.value
    await detail.refresh()
    await addApps(picks)
}
async function removeDirectApps(apps: AccessDirectApp[]) {
    if (!account.value || !apps.length) return
    const changes: AssignmentChange[] = apps.map((app) => ({
        application_id: app.application_id,
        expected_revision: app.revision,
        target: { kind: 'user', id: account.value!.user_id },
    }))
    const done = await mutation.confirm(
        {
            title: '移除直配应用',
            content: `将移除 ${apps.length} 个直配。若账户仍通过用户组继承访问，访问不会失效；组继承只读，需到用户组视角调整。`,
            confirmText: '移除直配',
            destructive: true,
        },
        () =>
            batchAssignments(
                { present: false, changes },
                operationKey({ user: account.value!.user_id, present: false, changes }),
            ),
    )
    if (done) {
        selectedDirectApps.value = new Set()
        await refreshAll()
        emitToast({ type: 'success', message: '直配应用已移除' })
    }
}
async function removeSelectedApps() {
    const selected = (account.value?.direct_applications ?? []).filter((app) =>
        selectedDirectApps.value.has(app.application_id),
    )
    await removeDirectApps(selected)
}

function openGroup(groupId: string) {
    void router.push({ name: 'admin-access-groups', params: { id: groupId } })
}
function openAccount(item: { user_id: number }) {
    void router.push({ name: 'admin-access-accounts', params: { id: item.user_id } })
}
</script>

<template>
    <div class="access-layout">
        <section class="panel access-list-panel">
            <div class="table-toolbar">
                <div class="search-box">
                    <Search :size="15" aria-hidden="true" />
                    <UiInput
                        id="access-account-search"
                        v-model="search"
                        clearable
                        placeholder="搜索姓名、用户名或 ID…"
                        aria-label="搜索账户"
                    />
                </div>
                <select v-model="status" class="ui-select w-24" aria-label="账户状态">
                    <option value="all">全部</option>
                    <option value="active">启用</option>
                    <option value="disabled">停用</option>
                </select>
                <span class="toolbar-spacer text-[11px] text-muted-foreground">
                    {{ accounts?.items.length ?? 0 }} 个账户{{ accounts?.next ? '，还有更多' : '' }}
                </span>
                <UiButton variant="ghost" size="sm" :loading="refreshing" :disabled="refreshing" @click="list.refresh()">
                    <RefreshCw v-if="!refreshing" :size="13" aria-hidden="true" />刷新
                </UiButton>
            </div>
            <DataState
                :status="listStatus"
                :error="error"
                :refreshing="refreshing"
                :empty="!accounts?.items.length"
                empty-title="没有匹配的账户"
                empty-description="调整搜索词或状态筛选。"
                :skeleton-rows="3"
                @retry="list.refresh()"
            >
                <div class="access-list">
                    <button
                        v-for="item in accounts?.items"
                        :key="item.user_id"
                        type="button"
                        class="access-list-item"
                        :class="{ 'is-active': item.user_id === selectedId }"
                        @click="openAccount(item)"
                    >
                        <span class="flex min-w-0 items-start gap-2.5">
                            <span class="list-icon !h-8 !w-8"><UserRound :size="15" aria-hidden="true" /></span>
                            <span class="min-w-0 flex-1">
                                <span class="flex flex-wrap items-center gap-1.5">
                                    <span class="truncate text-xs font-semibold">{{ item.nickname || item.username }}</span>
                                    <span class="status-badge" :class="item.enabled ? 'status-success' : 'status-muted'">
                                        {{ item.enabled ? '启用' : '停用' }}
                                    </span>
                                    <span v-if="item.developer_enabled" class="status-badge status-info">开发者</span>
                                </span>
                                <span class="mt-1 block text-[10.5px] text-muted-foreground">
                                    @{{ item.username }} · 直配 {{ item.direct_apps }} · 继承 {{ item.inherited_apps }} · 生效
                                    {{ item.effective_apps }}
                                </span>
                            </span>
                        </span>
                    </button>
                </div>
                <div v-if="accounts?.next" class="flex justify-center border-t border-border p-3">
                    <UiButton variant="outline" size="sm" :loading="refreshing" :disabled="refreshing" @click="list.next()">
                        加载更多账户
                    </UiButton>
                </div>
            </DataState>
        </section>

        <section class="access-detail">
            <section v-if="!selectedId" class="panel surface-body text-sm text-muted-foreground">
                从左侧选择一个账户，查看直配、组继承与生效应用。
            </section>
            <DataState v-else :status="accountStatus" :error="accountError" @retry="detail.refresh()">
                <template v-if="account">
                    <FailureFeedback
                        :failure="mutation.failure.value"
                        :message="writeError"
                        :recovery-label="['reload', 'check-result'].includes(mutation.failure.value?.recovery ?? '') ? '重新加载并核对' : undefined"
                        :recover="refreshAll"
                    />
                    <section class="panel">
                        <header class="panel-heading">
                            <div class="min-w-0">
                                <h2 class="truncate">{{ account.nickname || account.username }}</h2>
                                <p class="mt-1 text-[11px] text-muted-foreground">
                                    @{{ account.username }} · 账户 {{ account.user_id }}
                                </p>
                            </div>
                            <div class="flex flex-wrap gap-2">
                                <span class="status-badge" :class="account.enabled ? 'status-success' : 'status-muted'">
                                    {{ account.enabled ? '账户启用' : '账户停用' }}
                                </span>
                                <span v-if="account.developer_enabled" class="status-badge status-info">开发者</span>
                            </div>
                        </header>
                        <div class="metric-grid">
                            <article class="metric-card">
                                <span class="metric-label"><ShieldCheck :size="13" aria-hidden="true" />直配应用</span>
                                <strong class="metric-value">{{ account.direct_apps }}</strong>
                            </article>
                            <article class="metric-card">
                                <span class="metric-label"><Users :size="13" aria-hidden="true" />组继承应用</span>
                                <strong class="metric-value">{{ account.inherited_apps }}</strong>
                            </article>
                            <article class="metric-card">
                                <span class="metric-label"><AppWindow :size="13" aria-hidden="true" />生效应用</span>
                                <strong class="metric-value">{{ account.effective_apps }}</strong>
                            </article>
                        </div>
                    </section>

                    <section class="panel">
                        <header class="panel-heading">
                            <div>
                                <h2>直配应用</h2>
                                <p>只管理直接分配；组继承在下方只读展示。</p>
                            </div>
                            <div class="flex flex-wrap gap-2">
                                <UiButton
                                    variant="outline"
                                    :disabled="pending || !account.enabled"
                                    @click="openPicker"
                                >添加直配应用</UiButton>
                                <UiButton
                                    variant="outline"
                                    :disabled="pending || !selectedDirectApps.size"
                                    @click="removeSelectedApps"
                                >移除所选直配</UiButton>
                            </div>
                        </header>
                        <div class="surface-body space-y-3">
                            <p v-if="!account.enabled" class="inline-notice is-warning">账户已停用，不能新增直配；已有直配可以移除。</p>
                            <div v-if="failedPicks.length" class="flex flex-wrap items-center gap-2 rounded-lg border border-warning/30 bg-warning/[0.05] p-3 text-[11px]">
                                <span>上次添加未提交：{{ failedPicks.map((pick) => pick.label).join('、') }}</span>
                                <UiButton variant="outline" size="sm" :disabled="pending" @click="retryApps">重新核对并重试</UiButton>
                                <UiButton variant="ghost" size="sm" :disabled="pending" @click="failedPicks = []">放弃</UiButton>
                            </div>
                            <div class="space-y-1.5">
                                <div
                                    v-for="app in account.direct_applications"
                                    :key="app.application_id"
                                    class="access-row"
                                >
                                    <input
                                        type="checkbox"
                                        :checked="selectedDirectApps.has(app.application_id)"
                                        @change="toggleDirectApp(app.application_id)"
                                    />
                                    <span class="min-w-0 flex-1">
                                        <span class="block truncate text-[11.5px] font-semibold">{{ app.name }}</span>
                                        <span class="block text-[10px] text-muted-foreground">
                                            应用 {{ app.application_id }} · 版本 {{ app.revision }} ·
                                            {{ app.active ? '启用中' : '已停用' }}
                                        </span>
                                    </span>
                                    <button
                                        type="button"
                                        class="icon-button text-destructive"
                                        :disabled="pending"
                                        title="移除直配"
                                        @click="removeDirectApps([app])"
                                    >×</button>
                                </div>
                                <p v-if="!account.direct_applications.length" class="text-[11px] text-muted-foreground">尚无直配应用。</p>
                            </div>
                        </div>
                    </section>

                    <section class="panel">
                        <header class="panel-heading">
                            <div>
                                <h2>所属用户组</h2>
                                <p>组继承访问只读；需要移除成员时进入用户组视角。</p>
                            </div>
                            <span class="status-badge status-muted">{{ account.groups.length }}</span>
                        </header>
                        <div class="surface-body">
                            <div v-if="account.groups.length" class="grid gap-2 md:grid-cols-2">
                                <button
                                    v-for="group in account.groups"
                                    :key="group.group_id"
                                    type="button"
                                    class="access-row text-left"
                                    @click="openGroup(group.group_id)"
                                >
                                    <span class="min-w-0 flex-1">
                                        <span class="block truncate text-[11.5px] font-semibold">{{ group.name }}</span>
                                        <span class="block text-[10px] text-muted-foreground">
                                            授予 {{ group.app_count }} 个应用 · 组版本 {{ group.revision }}
                                        </span>
                                    </span>
                                    <Users :size="14" class="shrink-0 text-muted-foreground" aria-hidden="true" />
                                </button>
                            </div>
                            <p v-else class="text-[11px] text-muted-foreground">该账户不属于任何用户组。</p>
                        </div>
                    </section>

                    <section class="panel">
                        <header class="panel-heading">
                            <div>
                                <h2>生效应用</h2>
                                <p>直配与组继承合并后的结果，按应用去重并标注来源。</p>
                            </div>
                            <div class="search-box mr-0 w-56">
                                <Search :size="13" aria-hidden="true" />
                                <UiInput
                                    id="access-account-app-search"
                                    v-model="appSearch"
                                    clearable
                                    placeholder="搜索生效应用…"
                                    aria-label="搜索生效应用"
                                />
                            </div>
                        </header>
                        <div class="surface-body">
                            <DataState
                                :status="effectiveApps.status.value"
                                :error="effectiveApps.error.value"
                                :refreshing="effectiveApps.refreshing.value"
                                :empty="!effectiveApps.data.value?.items.length"
                                empty-title="没有生效应用"
                                empty-description="调整搜索词或先分配访问。"
                                :skeleton-rows="2"
                                @retry="effectiveApps.refresh()"
                            >
                                <div class="space-y-1.5">
                                    <div
                                        v-for="app in effectiveApps.data.value?.items"
                                        :key="app.application_id"
                                        class="access-row"
                                    >
                                        <span class="list-icon !h-8 !w-8"><AppWindow :size="14" aria-hidden="true" /></span>
                                        <span class="min-w-0 flex-1">
                                            <span class="block truncate text-[11.5px] font-semibold">{{ app.name }}</span>
                                            <span class="block text-[10px] text-muted-foreground">
                                                应用 {{ app.application_id }} · 版本 {{ app.revision }} ·
                                                {{ app.active ? '启用中' : '已停用' }}
                                            </span>
                                            <AccessSourceBadges class="mt-1" :sources="app.sources" />
                                        </span>
                                    </div>
                                </div>
                                <div v-if="effectiveApps.data.value?.next" class="mt-3 flex justify-center">
                                    <UiButton variant="outline" size="sm" :disabled="effectiveApps.refreshing.value" @click="effectiveApps.next()">
                                        下一页生效应用
                                    </UiButton>
                                </div>
                            </DataState>
                        </div>
                    </section>
                </template>
            </DataState>
        </section>

        <AccessTargetPicker
            v-model:open="pickerOpen"
            title="添加直配应用"
            kind="app"
            input-id="access-account-app-target"
            :exclude-values="pickerExclude"
            @confirm="addApps"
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
