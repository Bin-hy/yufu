<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import UiDialog from '@/components/ui/dialog/dialog.vue'
import EntityPicker from '@/components/ui/entity-picker/entity-picker.vue'
import type { PickerOption } from '@/components/ui/entity-picker/types'
import { searchAccounts, searchGroups } from '@/pages/admin/api'
import { accountOption, groupOption } from '@/lib/picker-options'
import { listAccessApps } from '../../api/access'
import type { AccessPick } from '../../api/access-type'

const props = withDefaults(
    defineProps<{
        open: boolean
        title: string
        kind: 'account' | 'group' | 'app'
        inputId?: string
        excludeValues?: (string | number)[]
        placeholder?: string
    }>(),
    {
        inputId: 'access-target-search',
        excludeValues: () => [],
        placeholder: '',
    },
)
const emit = defineEmits<{
    'update:open': [value: boolean]
    confirm: [picks: AccessPick[]]
}>()

const picks = ref<AccessPick[]>([])
const pickerValue = ref<string | number | null>(null)
const pickerLabel = ref('')
const pickerSecondary = ref('')

const label = computed(() =>
    props.kind === 'account' ? '账户' : props.kind === 'group' ? '用户组' : '应用',
)
const placeholder = computed(
    () =>
        props.placeholder ||
        (props.kind === 'account'
            ? '搜索账户名称或用户名…'
            : props.kind === 'group'
              ? '搜索用户组名称…'
              : '搜索应用名称…'),
)

watch(
    () => props.open,
    (open) => {
        if (!open) return
        picks.value = []
        pickerValue.value = null
        pickerLabel.value = ''
        pickerSecondary.value = ''
    },
)

function excluded(value: string | number) {
    return (
        props.excludeValues.includes(value) ||
        picks.value.some((pick) => pick.value === value)
    )
}

async function load(query: string, signal: AbortSignal): Promise<PickerOption[]> {
    if (props.kind === 'account') {
        const page = await searchAccounts(query, signal)
        return page.items.filter((item) => !excluded(item.user_id)).map(accountOption)
    }
    if (props.kind === 'group') {
        const page = await searchGroups(query, signal)
        return page.items.filter((item) => !excluded(item.group_id)).map(groupOption)
    }
    const page = await listAccessApps(undefined, signal, query || undefined)
    const items: AccessPick[] = page.items
        .filter((item) => !excluded(item.application_id))
        .map((item) => ({
            value: item.application_id,
            label: item.name,
            secondary: item.description || (item.active ? '应用启用中' : '应用已停用'),
            revision: item.revision,
        }))
    return items
}

function select(option: PickerOption) {
    const pick = option as AccessPick
    if (!excluded(pick.value)) picks.value.push(pick)
    pickerValue.value = null
    pickerLabel.value = ''
    pickerSecondary.value = ''
}

function updateModel(value: string | number | null) {
    pickerValue.value = value
    if (value === null) {
        pickerLabel.value = ''
        pickerSecondary.value = ''
    }
}

function remove(value: string | number) {
    picks.value = picks.value.filter((pick) => pick.value !== value)
}

function confirm() {
    if (!picks.value.length) return
    emit('confirm', picks.value.map((pick) => ({ ...pick })))
    emit('update:open', false)
}
</script>

<template>
    <UiDialog
        :open="open"
        :title="title"
        :description="`可连续选择多个${label}，确认后一次提交。`"
        :confirm-text="`添加 ${picks.length || ''}${picks.length ? ' 个' : ''}${label}`"
        :confirm-disabled="!picks.length"
        @update:open="emit('update:open', $event)"
        @confirm="confirm"
    >
        <div class="space-y-4">
            <EntityPicker
                :id="inputId"
                :model-value="pickerValue"
                :selected-label="pickerLabel"
                :selected-secondary="pickerSecondary"
                :load="load"
                :placeholder="placeholder"
                @update:model-value="updateModel"
                @select="select"
            />
            <div v-if="picks.length" class="flex flex-wrap gap-1.5">
                <span
                    v-for="pick in picks"
                    :key="pick.value"
                    class="inline-flex max-w-full items-center gap-1 rounded-md border border-primary/30 bg-primary/5 px-2 py-1 text-[10.5px]"
                >
                    <span class="min-w-0">
                        <span class="block truncate font-semibold">{{ pick.label }}</span>
                        <span v-if="pick.secondary" class="block truncate opacity-70">{{ pick.secondary }}</span>
                    </span>
                    <button
                        type="button"
                        class="ml-0.5 text-muted-foreground hover:text-destructive"
                        :aria-label="'取消选择 ' + pick.label"
                        @click="remove(pick.value)"
                    >×</button>
                </span>
            </div>
            <p v-else class="text-[11px] text-muted-foreground">
                尚未选择{{ label }}。搜索并点击结果即可加入待提交列表。
            </p>
        </div>
    </UiDialog>
</template>
