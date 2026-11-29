<script setup lang="ts">
import { computed, onBeforeUnmount, reactive, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { Network, Pencil, Plus, RefreshCw, Search, Trash2, Users } from '@lucide/vue'
import { usePageContext } from '@/workspace/page-context'
import { useCursorPage } from '@/composables/use-cursor-page'
import { useAsyncQuery } from '@/composables/use-async-query'
import { useAsyncMutation } from '@/composables/use-async-mutation'
import { useOperationKey } from '@/composables/use-ephemeral-result'
import { groupChange } from '@/pages/admin/api'
import { emitToast } from '@/utils/toast'
import FailureFeedback from '@/components/Feedback/failure-feedback.vue'
import DataState from '@/components/workspace/data-state.vue'
import UiButton from '@/components/ui/button/button.vue'
import UiInput from '@/components/ui/input/input.vue'
import UiFormField from '@/components/ui/form-field/form-field.vue'
import UiDialog from '@/components/ui/dialog/dialog.vue'
import AccessTargetPicker from './access-target-picker.vue'
import {
    batchAssignments,
    batchGroupMembers,
    getAccessGroup,
    listAccessGroupApps,
    listAccessGroupMembers,
    listAccessGroups,
} from '../../api/access'
import type { AccessPick, AssignmentChange } from '../../api/access-type'

const context = usePageContext()
const route = useRoute()
const router = useRouter()

const selectedId = computed(() =>
    typeof route.params.id === 'string' ? route.params.id : '',
)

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
    () => `access-groups:${query.value}`,
    (after: string | undefined, signal) =>
        listAccessGroups(after, signal, query.value || undefined),
    () => context.active.value,
)
const { data: groups, status, error, refreshing } = list
watch(query, () => list.first())

const detail = useAsyncQuery({
    key: () => `access-group:${selectedId.value}`,
    active: () => context.active.value && !!selectedId.value,
    loader: (signal) => getAccessGroup(selectedId.value, signal),
})
const { data: group, status: groupStatus, error: groupError } = detail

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
    () => `access-group-members:${selectedId.value}:${memberQuery.value}`,
    (after: number | undefined, signal) =>
        listAccessGroupMembers(
            selectedId.value,
            after,
            signal,
            memberQuery.value || undefined,
        ),
    () => context.active.value && !!selectedId.value,
)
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
const grantedApps = useCursorPage(
    () => `access-group-apps:${selectedId.value}:${appQuery.value}`,
    (after: number | undefined, signal) =>
        listAccessGroupApps(
            selectedId.value,
            after,
            signal,
            appQuery.value || undefined,
        ),
    () => context.active.value && !!selectedId.value,
)
watch([selectedId, memberQuery], () => {
    if (selectedId.value) members.first()
})
watch([selectedId, appQuery], () => {
    if (selectedId.value) grantedApps.first()
})

const mutation = useAsyncMutation()
const { pending, error: writeError } = mutation
const operationKey = useOperationKey()

const editorOpen = ref(false)
const editing = ref(false)
const form = reactive({ name: '', description: '' })
const formId = computed(() => (editing.value ? selectedId.value : 'new'))

const selectedMembers = ref(new Set<number>())
const selectedApps = ref(new Set<number>())
const failedMembers = ref<AccessPick[]>([])
const failedApps = ref<AccessPick[]>([])

function toggleMember(userId: number) {
    const next = new Set(selectedMembers.value)
    if (next.has(userId)) next.delete(userId)
    else next.add(userId)
    selectedMembers.value = next
}
function toggleApp(appId: number) {
    const next = new Set(selectedApps.value)
    if (next.has(appId)) next.delete(appId)
    else next.add(appId)
    selectedApps.value = next
}

function openCreate() {
    editing.value = false
    form.name = ''
    form.description = ''
    editorOpen.value = true
}
function openEdit() {
    if (!group.value) return
    editing.value = true
    form.name = group.value.name
    form.description = group.value.description ?? ''
    editorOpen.value = true
}
async function saveGroup() {
    if (!form.name.trim()) {
        emitToast({ type: 'warning', message: '请输入用户组名称' })
        return
    }
    const body = {
        name: form.name.trim(),
        description: form.description.trim() || null,
        ...(editing.value ? { expected_revision: group.value!.revision } : {}),
    }
    const path = editing.value ? '/' + selectedId.value : ''
    const done = await mutation.run(
        () =>
            groupChange(
                path,
                editing.value ? 'PATCH' : 'POST',
                body,
                operationKey({ path, body }),
            ),
        async (receipt) => {
            editorOpen.value = false
            if (editing.value) {
                await Promise.all([detail.refresh(), list.refresh()])
            } else {
                await list.refresh()
                const id = receipt.summary.group_id
                if (typeof id === 'string')
                    void router.push({
                        name: 'admin-access-groups',
                        params: { id },
                    })
            }
            emitToast({
                type: 'success',
                message: editing.value ? '用户组已更新' : '用户组已创建',
            })
        },
    )
    if (!done) return
}
async function deleteGroup() {
    if (!group.value) return
    const body = { expected_revision: group.value.revision }
    const done = await mutation.confirm(
        {
            title: '删除用户组',
            content: `删除“${group.value.name}”会移除 ${group.value.member_count} 名成员关系与 ${group.value.app_count} 个应用授权；成员账户不会被删除。`,
            confirmText: '删除用户组',
            destructive: true,
        },
        () =>
            groupChange(
                '/' + group.value!.group_id,
                'DELETE',
                body,
                operationKey({ id: group.value!.group_id, body }),
            ),
    )
    if (done) {
        await list.refresh()
        void router.push({ name: 'admin-access-groups' })
        emitToast({ type: 'success', message: '用户组已删除' })
    }
}

async function refreshAll() {
    await Promise.all([detail.refresh(), list.refresh(), members.first(), grantedApps.first()])
}

const pickerOpen = ref(false)
const pickerMode = ref<'members' | 'apps'>('members')
const pickerTitle = computed(() =>
    pickerMode.value === 'members' ? '添加组成员' : '为组添加应用授权',
)
const pickerExclude = computed(() => {
    if (pickerMode.value === 'members')
        return members.data.value?.items.map((member) => member.user_id) ?? []
    return grantedApps.data.value?.items.map((app) => app.application_id) ?? []
})
function openPicker(mode: 'members' | 'apps') {
    pickerMode.value = mode
    pickerOpen.value = true
}
function onPickerConfirm(picks: AccessPick[]) {
    if (pickerMode.value === 'members') void addMembers(picks)
    else void addApps(picks)
}

async function addMembers(picks: AccessPick[]) {
    if (!group.value || !picks.length) return
    const userIds = picks.map((pick) => Number(pick.value))
    const done = await mutation.run(
        () =>
            batchGroupMembers(
                group.value!.group_id,
                {
                    present: true,
                    user_ids: userIds,
                    expected_revision: group.value!.revision,
                },
                operationKey({ group: group.value!.group_id, present: true, userIds }),
            ),
        async () => {
            failedMembers.value = []
            await refreshAll()
            emitToast({ type: 'success', message: `已添加 ${picks.length} 名成员` })
        },
    )
    if (!done) failedMembers.value = picks
}
async function retryMembers() {
    const picks = failedMembers.value
    await detail.refresh()
    await addMembers(picks)
}
async function removeMembers(userIds: number[]) {
    if (!group.value || !userIds.length) return
    const done = await mutation.confirm(
        {
            title: '移除组成员',
            content: `将移除 ${userIds.length} 名成员。若成员仅通过本组获得某些应用访问，移除后会失去这些访问；账户本身不受影响。`,
            confirmText: '移除成员',
            destructive: true,
        },
        () =>
            batchGroupMembers(
                group.value!.group_id,
                {
                    present: false,
                    user_ids: userIds,
                    expected_revision: group.value!.revision,
                },
                operationKey({ group: group.value!.group_id, present: false, userIds }),
            ),
    )
    if (done) {
        selectedMembers.value = new Set()
        await refreshAll()
        emitToast({ type: 'success', message: '成员已移除' })
    }
}
async function removeSelectedMembers() {
    await removeMembers([...selectedMembers.value])
}

async function addApps(picks: AccessPick[]) {
    if (!group.value || !picks.length) return
    const changes: AssignmentChange[] = picks
        .filter((pick) => pick.revision != null)
        .map((pick) => ({
            application_id: Number(pick.value),
            expected_revision: pick.revision!,
            target: { kind: 'group', id: group.value!.group_id },
        }))
    if (!changes.length) return
    const done = await mutation.run(
        () =>
            batchAssignments(
                { present: true, changes },
                operationKey({ group: group.value!.group_id, present: true, changes }),
            ),
        async () => {
            failedApps.value = []
            await refreshAll()
            emitToast({ type: 'success', message: `已为组添加 ${changes.length} 个应用授权` })
        },
    )
    if (!done) failedApps.value = picks
}
async function retryApps() {
    const picks = failedApps.value
    await detail.refresh()
    await addApps(picks)
}
async function removeApps(apps: { application_id: number; name: string; revision: number }[]) {
    if (!group.value || !apps.length) return
    const changes: AssignmentChange[] = apps.map((app) => ({
        application_id: app.application_id,
        expected_revision: app.revision,
        target: { kind: 'group', id: group.value!.group_id },
    }))
    const done = await mutation.confirm(
        {
            title: '移除组应用授权',
            content: `将移除 ${apps.length} 个应用授权；若成员仅通过本组获得这些应用的访问，访问会被撤销（组内 ${group.value.member_count} 名成员）。`,
            confirmText: '移除应用授权',
            destructive: true,
        },
        () =>
            batchAssignments(
                { present: false, changes },
                operationKey({ group: group.value!.group_id, present: false, changes }),
            ),
    )
    if (done) {
        selectedApps.value = new Set()
        await refreshAll()
        emitToast({ type: 'success', message: '应用授权已移除' })
    }
}
async function removeSelectedApps() {
    const selected = (grantedApps.data.value?.items ?? []).filter((app) =>
        selectedApps.value.has(app.application_id),
    )
    await removeApps(selected)
}

function openGroup(item: { group_id: string }) {
    void router.push({ name: 'admin-access-groups', params: { id: item.group_id } })
}
</script>

<template>
    <div class="access-layout">
        <section class="panel access-list-panel">
            <div class="table-toolbar">
                <div class="search-box">
                    <Search :size="15" aria-hidden="true" />
                    <UiInput
                        id="access-group-search"
                        v-model="search"
                        clearable
                        placeholder="搜索用户组名称或 ID…"
                        aria-label="搜索用户组"
                    />
                </div>
                <span class="toolbar-spacer text-[11px] text-muted-foreground">
                    {{ groups?.items.length ?? 0 }} 个组{{ groups?.next ? '，还有更多' : '' }}
                </span>
                <UiButton size="sm" @click="openCreate"><Plus :size="13" aria-hidden="true" />新建用户组</UiButton>
                <UiButton variant="ghost" size="sm" :loading="refreshing" :disabled="refreshing" @click="list.refresh()">
                    <RefreshCw v-if="!refreshing" :size="13" aria-hidden="true" />刷新
                </UiButton>
            </div>
            <DataState
                :status="status"
                :error="error"
                :refreshing="refreshing"
                :empty="!groups?.items.length"
                empty-title="还没有用户组"
                empty-description="创建用户组后可以批量汇总成员与应用访问。"
                :skeleton-rows="3"
                @retry="list.refresh()"
            >
                <div class="access-list">
                    <button
                        v-for="item in groups?.items"
                        :key="item.group_id"
                        type="button"
                        class="access-list-item"
                        :class="{ 'is-active': item.group_id === selectedId }"
                        @click="openGroup(item)"
                    >
                        <span class="flex min-w-0 items-start gap-2.5">
                            <span class="list-icon !h-8 !w-8"><Network :size="15" aria-hidden="true" /></span>
                            <span class="min-w-0 flex-1">
                                <span class="block truncate text-xs font-semibold">{{ item.name }}</span>
                                <span class="mt-1 block text-[10.5px] text-muted-foreground">
                                    成员 {{ item.member_count }} · 应用 {{ item.app_count }}
                                </span>
                                <span class="mt-0.5 block truncate text-[10px] text-muted-foreground">{{ item.description || '未填写说明' }}</span>
                            </span>
                        </span>
                    </button>
                </div>
                <div v-if="groups?.next" class="flex justify-center border-t border-border p-3">
                    <UiButton variant="outline" size="sm" :loading="refreshing" :disabled="refreshing" @click="list.next()">
                        加载更多用户组
                    </UiButton>
                </div>
            </DataState>
        </section>

        <section class="access-detail">
            <section v-if="!selectedId" class="panel surface-body text-sm text-muted-foreground">
                从左侧选择一个用户组，管理成员与应用授权。
            </section>
            <DataState v-else :status="groupStatus" :error="groupError" @retry="detail.refresh()">
                <template v-if="group">
                    <FailureFeedback
                        :failure="mutation.failure.value"
                        :message="writeError"
                        :recovery-label="['reload', 'check-result'].includes(mutation.failure.value?.recovery ?? '') ? '重新加载并核对' : undefined"
                        :recover="refreshAll"
                    />
                    <section class="panel">
                        <header class="panel-heading">
                            <div class="min-w-0">
                                <h2 class="truncate">{{ group.name }}</h2>
                                <p class="mt-1 text-[11px] text-muted-foreground">
                                    组 {{ group.group_id }} · 版本 {{ group.revision }} · 更新
                                    {{ new Date(group.updated_at * 1000).toLocaleString('zh-CN') }}
                                </p>
                            </div>
                            <div class="flex flex-wrap gap-2">
                                <UiButton variant="outline" :disabled="pending" @click="openEdit">
                                    <Pencil :size="13" aria-hidden="true" />编辑资料
                                </UiButton>
                                <UiButton
                                    variant="outline"
                                    class="!border-destructive/25 !text-destructive hover:!bg-destructive/5"
                                    :disabled="pending"
                                    @click="deleteGroup"
                                ><Trash2 :size="13" aria-hidden="true" />删除组</UiButton>
                            </div>
                        </header>
                        <div class="surface-body">
                            <p class="text-[11.5px] text-muted-foreground">{{ group.description || '未填写说明' }}</p>
                            <div class="metric-grid mt-4">
                                <article class="metric-card">
                                    <span class="metric-label"><Users :size="13" aria-hidden="true" />成员</span>
                                    <strong class="metric-value">{{ group.member_count }}</strong>
                                </article>
                                <article class="metric-card">
                                    <span class="metric-label"><Network :size="13" aria-hidden="true" />授权应用</span>
                                    <strong class="metric-value">{{ group.app_count }}</strong>
                                </article>
                            </div>
                        </div>
                    </section>

                    <section class="panel">
                        <header class="panel-heading">
                            <div>
                                <h2>组成员</h2>
                                <p>移除成员可能撤销其仅通过本组获得的应用访问。</p>
                            </div>
                            <div class="flex flex-wrap gap-2">
                                <UiButton variant="outline" :disabled="pending" @click="openPicker('members')">
                                    添加成员
                                </UiButton>
                                <UiButton
                                    variant="outline"
                                    :disabled="pending || !selectedMembers.size"
                                    @click="removeSelectedMembers"
                                >移除所选成员</UiButton>
                            </div>
                        </header>
                        <div class="surface-body space-y-3">
                            <div v-if="failedMembers.length" class="flex flex-wrap items-center gap-2 rounded-lg border border-warning/30 bg-warning/[0.05] p-3 text-[11px]">
                                <span>上次添加未提交：{{ failedMembers.map((pick) => pick.label).join('、') }}</span>
                                <UiButton variant="outline" size="sm" :disabled="pending" @click="retryMembers">重新核对并重试</UiButton>
                                <UiButton variant="ghost" size="sm" :disabled="pending" @click="failedMembers = []">放弃</UiButton>
                            </div>
                            <div class="search-box mr-auto w-64">
                                <Search :size="13" aria-hidden="true" />
                                <UiInput
                                    id="access-group-member-search"
                                    v-model="memberSearch"
                                    clearable
                                    placeholder="搜索组成员…"
                                    aria-label="搜索组成员"
                                />
                            </div>
                            <DataState
                                :status="members.status.value"
                                :error="members.error.value"
                                :refreshing="members.refreshing.value"
                                :empty="!members.data.value?.items.length"
                                empty-title="没有匹配的成员"
                                empty-description="调整搜索词或先添加成员。"
                                :skeleton-rows="2"
                                @retry="members.refresh()"
                            >
                                <div class="space-y-1.5">
                                    <div
                                        v-for="member in members.data.value?.items"
                                        :key="member.user_id"
                                        class="access-row"
                                    >
                                        <input
                                            type="checkbox"
                                            :checked="selectedMembers.has(member.user_id)"
                                            @change="toggleMember(member.user_id)"
                                        />
                                        <span class="min-w-0 flex-1">
                                            <span class="block truncate text-[11.5px] font-semibold">
                                                {{ member.nickname || member.username }}
                                                <span class="font-normal text-muted-foreground">@{{ member.username }}</span>
                                                <span v-if="!member.enabled" class="status-badge status-muted ml-1">已停用</span>
                                            </span>
                                            <span class="block text-[10px] text-muted-foreground">账户 {{ member.user_id }}</span>
                                        </span>
                                        <button
                                            type="button"
                                            class="icon-button text-destructive"
                                            :disabled="pending"
                                            title="移除成员"
                                            @click="removeMembers([member.user_id])"
                                        >×</button>
                                    </div>
                                </div>
                                <div v-if="members.data.value?.next" class="mt-3 flex justify-center">
                                    <UiButton variant="outline" size="sm" :disabled="members.refreshing.value" @click="members.next()">
                                        下一页成员
                                    </UiButton>
                                </div>
                            </DataState>
                        </div>
                    </section>

                    <section class="panel">
                        <header class="panel-heading">
                            <div>
                                <h2>应用授权</h2>
                                <p>组内成员通过本组获得这些应用的生产访问。</p>
                            </div>
                            <div class="flex flex-wrap gap-2">
                                <UiButton variant="outline" :disabled="pending" @click="openPicker('apps')">
                                    添加应用
                                </UiButton>
                                <UiButton
                                    variant="outline"
                                    :disabled="pending || !selectedApps.size"
                                    @click="removeSelectedApps"
                                >移除所选应用</UiButton>
                            </div>
                        </header>
                        <div class="surface-body space-y-3">
                            <p v-if="group.member_count > 1000" class="inline-notice is-warning">
                                该组有 {{ group.member_count }} 名成员，组对应用授权受现有单次容量保护，可能提示分批或拆分用户组。
                            </p>
                            <div v-if="failedApps.length" class="flex flex-wrap items-center gap-2 rounded-lg border border-warning/30 bg-warning/[0.05] p-3 text-[11px]">
                                <span>上次添加未提交：{{ failedApps.map((pick) => pick.label).join('、') }}</span>
                                <UiButton variant="outline" size="sm" :disabled="pending" @click="retryApps">重新核对并重试</UiButton>
                                <UiButton variant="ghost" size="sm" :disabled="pending" @click="failedApps = []">放弃</UiButton>
                            </div>
                            <div class="search-box mr-auto w-64">
                                <Search :size="13" aria-hidden="true" />
                                <UiInput
                                    id="access-group-app-search"
                                    v-model="appSearch"
                                    clearable
                                    placeholder="搜索已授权应用…"
                                    aria-label="搜索已授权应用"
                                />
                            </div>
                            <DataState
                                :status="grantedApps.status.value"
                                :error="grantedApps.error.value"
                                :refreshing="grantedApps.refreshing.value"
                                :empty="!grantedApps.data.value?.items.length"
                                empty-title="尚未授权应用"
                                empty-description="添加应用后，组内成员可通过本组获得生产访问。"
                                :skeleton-rows="2"
                                @retry="grantedApps.refresh()"
                            >
                                <div class="space-y-1.5">
                                    <div
                                        v-for="item in grantedApps.data.value?.items"
                                        :key="item.application_id"
                                        class="access-row"
                                    >
                                        <input
                                            type="checkbox"
                                            :checked="selectedApps.has(item.application_id)"
                                            @change="toggleApp(item.application_id)"
                                        />
                                        <span class="min-w-0 flex-1">
                                            <span class="block truncate text-[11.5px] font-semibold">{{ item.name }}</span>
                                            <span class="block text-[10px] text-muted-foreground">
                                                应用 {{ item.application_id }} · 版本 {{ item.revision }} ·
                                                {{ item.active ? '启用中' : '已停用' }}
                                            </span>
                                        </span>
                                        <button
                                            type="button"
                                            class="icon-button text-destructive"
                                            :disabled="pending"
                                            title="移除应用授权"
                                            @click="removeApps([item])"
                                        >×</button>
                                    </div>
                                </div>
                                <div v-if="grantedApps.data.value?.next" class="mt-3 flex justify-center">
                                    <UiButton variant="outline" size="sm" :disabled="grantedApps.refreshing.value" @click="grantedApps.next()">
                                        下一页应用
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
            :title="pickerTitle"
            :kind="pickerMode === 'members' ? 'account' : 'app'"
            :input-id="pickerMode === 'members' ? 'access-group-member-target' : 'access-group-app-target'"
            :exclude-values="pickerExclude"
            @confirm="onPickerConfirm"
        />

        <UiDialog
            v-model:open="editorOpen"
            :title="editing ? '编辑用户组' : '新建用户组'"
            description="用户组只汇总显式分配的应用访问，不会改变全局权限。"
            :confirm-text="editing ? '保存用户组' : '创建用户组'"
            :busy="pending"
            :error="writeError"
            @confirm="saveGroup"
        >
            <div class="space-y-4">
                <UiFormField :id="'access-group-name-' + formId" label="组名称" required>
                    <UiInput
                        :id="'access-group-name-' + formId"
                        v-model="form.name"
                        required
                        :disabled="pending"
                        placeholder="例如：数据平台协作者"
                    />
                </UiFormField>
                <UiFormField :id="'access-group-description-' + formId" label="说明" optional>
                    <UiInput
                        :id="'access-group-description-' + formId"
                        v-model="form.description"
                        :disabled="pending"
                        placeholder="说明这个组的用途与边界"
                    />
                </UiFormField>
            </div>
        </UiDialog>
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
