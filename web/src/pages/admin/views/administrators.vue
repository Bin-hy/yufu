<script setup lang="ts">
defineOptions({ name: 'AdminAdministrators' })
import { onBeforeUnmount, ref, watch } from 'vue'
import { Search, ShieldCheck, UserPlus } from '@lucide/vue'
import { listAdministrators, searchAccounts, setAdministrator } from '../api'
import type { EnterpriseAccount, EnterpriseAdministrator } from '../api/type'
import { useCursorList } from '@/composables/use-cursor-list'
import { useRowMutation } from '@/composables/use-row-mutation'
import { useRouteFilters } from '@/composables/use-route-filters'
import { emitToast } from '@/utils/toast'
import PageHeader from '@/components/workspace/page-header.vue'
import InfoHint from '@/components/workspace/info-hint.vue'
import DataState from '@/components/workspace/data-state.vue'
import UiInput from '@/components/ui/input/input.vue'
import UiButton from '@/components/ui/button/button.vue'
import UiFormField from '@/components/ui/form-field/form-field.vue'
import UiDialog from '@/components/ui/dialog/dialog.vue'
import EntityPicker from '@/components/ui/entity-picker/entity-picker.vue'
import type { PickerOption } from '@/components/ui/entity-picker/types'
import { accountOption } from '@/lib/picker-options'

const filters = useRouteFilters({ q: '' })
const query = ref(filters.values.value.q)
let timer: number | undefined
watch(query, (value) => {
    window.clearTimeout(timer)
    timer = window.setTimeout(() => void filters.set({ q: value.trim() }), 240)
})
watch(
    () => filters.values.value.q,
    (value) => {
        if (value !== query.value.trim()) query.value = value
    },
)
onBeforeUnmount(() => window.clearTimeout(timer))

const list = useCursorList<EnterpriseAdministrator, number>(
    () => `enterprise-administrators:${filters.values.value.q}`,
    (after, signal) =>
        listAdministrators(after, signal, filters.values.value.q || undefined),
)
const { items, hasMore, status, error, refreshing } = list
const mutation = useRowMutation()
const { pending, error: writeError, rowPending } = mutation

const grantOpen = ref(false)
const candidate = ref(0)
const candidateLabel = ref('')
const candidateSecondary = ref('')
const candidateRevision = ref(0)
const accounts = new Map<number, EnterpriseAccount>()

function resetCandidate() {
    candidate.value = 0
    candidateLabel.value = ''
    candidateSecondary.value = ''
    candidateRevision.value = 0
}
function openGrant() {
    resetCandidate()
    grantOpen.value = true
}
async function loadCandidates(keyword: string, signal: AbortSignal): Promise<PickerOption[]> {
    const page = await searchAccounts(keyword, signal)
    for (const account of page.items) accounts.set(account.user_id, account)
    return page.items.filter((account) => account.enabled).map(accountOption)
}
function chooseCandidate(option: PickerOption) {
    candidate.value = Number(option.value)
    candidateLabel.value = option.label
    candidateSecondary.value = option.secondary ?? ''
    candidateRevision.value = accounts.get(candidate.value)?.revision ?? 0
}
async function grant() {
    if (!candidate.value) return
    const saved = await mutation.runRow(
        'grant',
        () => setAdministrator(candidate.value, true, candidateRevision.value),
        async (result) => {
            grantOpen.value = false
            await list.refresh()
            emitToast({
                type: 'success',
                message: result.changed ? '已授予企业管理员资格' : '该账户已经是企业管理员',
            })
        },
    )
    if (saved) grantOpen.value = false
}
async function revoke(row: EnterpriseAdministrator) {
    const name = row.nickname || row.username
    const saved = await mutation.confirmRow(
        row.user_id,
        {
            title: '撤销企业管理员',
            content: `撤销 ${name} 后，该账户将立即失去企业管理权限。开发者资格、应用成员关系与账号状态不受影响。`,
            confirmText: '撤销管理员',
            destructive: true,
        },
        () => setAdministrator(row.user_id, false, row.revision),
    )
    if (!saved) return
    await list.refresh()
    emitToast({ type: 'success', message: '已撤销企业管理员资格' })
}
</script>

<template>
    <div class="workspace-page">
        <PageHeader
            title="管理员"
            eyebrow="ADMINISTRATORS"
            hint="委派企业管理员负责账户、应用审批与访问分配；只有超级管理员可以授予或撤销。"
        >
            <UiButton @click="openGrant">
                <UserPlus :size="14" aria-hidden="true" />授予管理员
            </UiButton>
        </PageHeader>
        <p v-if="writeError" role="alert" class="form-alert mb-4">{{ writeError }}</p>

        <section class="panel">
            <header class="panel-heading">
                <h2 class="flex items-center gap-2">
                    企业管理员
                    <InfoHint text="内置超级管理员不可撤销；委派管理员不会自动获得开发者资格或应用访问权。" />
                </h2>
                <ShieldCheck :size="18" class="text-muted-foreground" aria-hidden="true" />
            </header>
            <div class="table-toolbar">
                <div class="search-box">
                    <Search :size="15" aria-hidden="true" />
                    <UiInput v-model="query" clearable placeholder="搜索管理员：名称、用户名或 ID…" aria-label="搜索管理员" />
                </div>
                <span class="toolbar-spacer text-[11px] text-muted-foreground">
                    已加载 {{ items.length }} 位管理员{{ hasMore ? '，还有更多' : '' }}
                </span>
            </div>
            <DataState
                :status="status"
                :error="error"
                :refreshing="refreshing"
                :empty="!items.length"
                :empty-title="filters.values.value.q ? '没有匹配的管理员' : '还没有管理员记录'"
                :empty-description="filters.values.value.q ? '换个关键词。' : '超级管理员会自动出现在这里。'"
                :skeleton-rows="3"
                @retry="list.refresh()"
            >
                <div class="table-scroll desktop-table">
                    <table class="data-table">
                        <thead>
                            <tr>
                                <th>管理员</th>
                                <th>来源</th>
                                <th>状态</th>
                                <th class="text-right">操作</th>
                            </tr>
                        </thead>
                        <tbody>
                            <tr v-for="row in items" :key="row.user_id">
                                <td>
                                    <div class="flex items-center gap-3">
                                        <span class="list-icon !h-9 !w-9 !rounded-lg text-[11px] font-semibold">
                                            {{ (row.nickname || row.username).slice(0, 1).toUpperCase() }}
                                        </span>
                                        <div>
                                            <p class="cell-primary">{{ row.nickname || row.username }}</p>
                                            <p class="cell-muted mt-0.5">{{ row.username }} · #{{ row.user_id }}</p>
                                        </div>
                                    </div>
                                </td>
                                <td>
                                    <span class="status-badge" :class="row.source === 'super' ? 'status-info' : 'status-success'">
                                        {{ row.source === 'super' ? '内置超级管理员' : '委派管理员' }}
                                    </span>
                                </td>
                                <td>
                                    <span class="status-badge" :class="row.enabled ? 'status-success' : 'status-muted'">
                                        {{ row.enabled ? '启用' : '停用' }}
                                    </span>
                                </td>
                                <td class="cell-actions">
                                    <span v-if="row.source === 'super'" class="cell-muted">内置 · 不可撤销</span>
                                    <UiButton v-else variant="outline" size="sm" :disabled="pending" :loading="rowPending(row.user_id)" @click="revoke(row)">撤销管理员</UiButton>
                                </td>
                            </tr>
                        </tbody>
                    </table>
                </div>
                <div class="mobile-list">
                    <article v-for="row in items" :key="row.user_id" class="list-card">
                        <div class="flex items-start gap-3">
                            <span class="list-icon">{{ (row.nickname || row.username).slice(0, 1).toUpperCase() }}</span>
                            <div class="min-w-0">
                                <div class="flex flex-wrap items-center gap-2">
                                    <h3 class="list-title">{{ row.nickname || row.username }}</h3>
                                    <span class="status-badge" :class="row.source === 'super' ? 'status-info' : 'status-success'">
                                        {{ row.source === 'super' ? '内置超级管理员' : '委派管理员' }}
                                    </span>
                                    <span class="status-badge" :class="row.enabled ? 'status-success' : 'status-muted'">{{ row.enabled ? '启用' : '停用' }}</span>
                                </div>
                                <p class="list-meta">{{ row.username }} · #{{ row.user_id }}</p>
                            </div>
                        </div>
                        <div class="list-row-actions">
                            <span v-if="row.source === 'super'" class="cell-muted">内置 · 不可撤销</span>
                            <UiButton v-else variant="outline" size="sm" :disabled="pending" :loading="rowPending(row.user_id)" @click="revoke(row)">撤销管理员</UiButton>
                        </div>
                    </article>
                </div>
                <div v-if="hasMore" class="flex justify-center border-t border-border p-4">
                    <UiButton variant="outline" :loading="refreshing" :disabled="refreshing" @click="list.next()">加载更多管理员</UiButton>
                </div>
            </DataState>
        </section>

        <UiDialog
            v-model:open="grantOpen"
            title="授予企业管理员"
            description="被授予者将获得账户管理、应用审批、访问分配与审计等管理能力。"
            confirm-text="授予管理员"
            :busy="pending"
            :confirm-disabled="!candidate"
            :error="writeError"
            @confirm="grant"
        >
            <UiFormField id="administrator-candidate" label="账户" required hint="只能授予已启用账户；不会附带开发者资格、应用成员关系或生产访问。">
                <EntityPicker
                    id="administrator-candidate"
                    :model-value="candidate || null"
                    :selected-label="candidateLabel"
                    :selected-secondary="candidateSecondary"
                    :load="loadCandidates"
                    placeholder="搜索账户名称或用户名…"
                    :disabled="pending"
                    @update:model-value="(value) => { if (value === null) resetCandidate() }"
                    @select="chooseCandidate"
                />
            </UiFormField>
        </UiDialog>
    </div>
</template>
