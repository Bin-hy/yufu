<script setup lang="ts">
import { computed } from 'vue'
import { Copy, KeyRound, Plus, RefreshCw, ShieldAlert } from '@lucide/vue'
import UiButton from '@/components/ui/button/button.vue'
import type { Reader } from '../api/type'

const props = defineProps<{
    readers: Reader[]
    activeAudience: string | null
    pending: boolean
    readerAllowed: boolean
}>()
const emit = defineEmits<{
    create: []
    reset: [reader: Reader]
    toggle: [reader: Reader]
    copy: [reader: Reader]
}>()

const sorted = computed(() =>
    [...props.readers].sort((left, right) => left.created_at - right.created_at),
)
const matching = computed(() =>
    sorted.value.filter(
        (reader) => reader.enabled && reader.approved_audience === props.activeAudience,
    ),
)
const defaultReader = computed(() => matching.value[0] ?? null)
const additional = computed(() =>
    sorted.value.filter((reader) => reader.id !== defaultReader.value?.id),
)
const hasActiveAudience = computed(() => !!props.activeAudience)
const canCreate = computed(() => props.readerAllowed && hasActiveAudience.value)

function mismatched(reader: Reader) {
    return !!props.activeAudience && reader.approved_audience !== props.activeAudience
}
function lastReset(reader: Reader) {
    return reader.updated_at
        ? new Date(reader.updated_at * 1000).toLocaleString('zh-CN')
        : '—'
}
</script>

<template>
    <article class="space-y-4 rounded-xl border border-border bg-card p-4" data-credential-card="introspection">
        <header class="flex flex-wrap items-start justify-between gap-2">
            <div class="min-w-0">
                <h3 class="flex items-center gap-2 text-sm font-semibold">
                    <KeyRound :size="15" class="text-primary" aria-hidden="true" />API 内省凭据
                </h3>
                <p class="mt-1 text-[11px] leading-5 text-muted-foreground">
                    应用后端用它调用 <code class="mono">/oidc/introspect</code> 校验访问令牌，通常放在
                    <code class="mono">READER_CLIENT_ID</code> / <code class="mono">READER_CLIENT_SECRET</code>。
                    浏览器不能保存该秘密。
                </p>
            </div>
            <UiButton
                variant="outline"
                size="sm"
                :disabled="pending || !canCreate"
                @click="emit('create')"
            >
                <Plus :size="13" aria-hidden="true" />
                {{ defaultReader ? '添加附加凭据' : '创建默认凭据' }}
            </UiButton>
        </header>

        <p v-if="!readerAllowed" class="inline-notice is-warning">
            <ShieldAlert :size="14" class="mt-0.5 shrink-0 text-warning" aria-hidden="true" />
            桌面/CLI 原生客户端不提供 API 内省凭据。
        </p>
        <p v-else-if="!hasActiveAudience" class="inline-notice is-warning">
            <ShieldAlert :size="14" class="mt-0.5 shrink-0 text-warning" aria-hidden="true" />
            此环境尚未生效配置，先完成配置后才能创建 API 内省凭据。
        </p>

        <div v-if="defaultReader" class="space-y-2">
            <p class="text-[10.5px] font-semibold uppercase tracking-wider text-muted-foreground">默认凭据</p>
            <article class="rounded-lg border border-primary/30 bg-primary/[0.04] p-3">
                <div class="flex flex-wrap items-start justify-between gap-2">
                    <div class="min-w-0">
                        <p class="flex flex-wrap items-center gap-1.5 text-[11.5px] font-semibold">
                            <span class="status-badge status-brand">默认</span>
                            <span class="mono break-all">{{ defaultReader.reader_id }}</span>
                        </p>
                        <p class="mt-1 break-all text-[10px] text-muted-foreground">
                            Audience {{ defaultReader.approved_audience }} · 最近轮换 {{ lastReset(defaultReader) }}
                        </p>
                    </div>
                    <span class="status-badge" :class="defaultReader.enabled ? 'status-success' : 'status-muted'">
                        {{ defaultReader.enabled ? '启用' : '停用' }}
                    </span>
                </div>
                <div class="mt-2 flex flex-wrap gap-1.5">
                    <UiButton variant="ghost" size="sm" :disabled="pending" @click="emit('copy', defaultReader)">
                        <Copy :size="12" aria-hidden="true" />复制 ID
                    </UiButton>
                    <UiButton v-if="readerAllowed" variant="ghost" size="sm" :disabled="pending" @click="emit('reset', defaultReader)">
                        <RefreshCw :size="12" aria-hidden="true" />重置秘密
                    </UiButton>
                    <UiButton v-if="readerAllowed" variant="ghost" size="sm" :disabled="pending" @click="emit('toggle', defaultReader)">
                        {{ defaultReader.enabled ? '停用' : '启用' }}
                    </UiButton>
                </div>
            </article>
        </div>

        <p v-else-if="hasActiveAudience" class="text-[11.5px] text-muted-foreground">
            尚未创建与当前 Audience 匹配的内省凭据。创建后只需把凭据交给后端 API。
        </p>

        <div v-if="additional.length" class="space-y-2 border-t border-border pt-3">
            <p class="text-[10.5px] font-semibold uppercase tracking-wider text-muted-foreground">
                附加凭据与历史凭据 · {{ additional.length }}
            </p>
            <article
                v-for="reader in additional"
                :key="reader.id"
                class="rounded-lg border border-border p-3"
                :data-reader-id="reader.reader_id"
            >
                <div class="flex flex-wrap items-start justify-between gap-2">
                    <div class="min-w-0">
                        <p class="flex flex-wrap items-center gap-1.5 text-[11.5px] font-semibold">
                            <span class="status-badge status-info">附加</span>
                            <span class="mono break-all">{{ reader.reader_id }}</span>
                            <span v-if="mismatched(reader)" class="status-badge status-warning">Audience 已变更</span>
                            <span v-if="!reader.enabled" class="status-badge status-muted">已停用</span>
                        </p>
                        <p class="mt-1 break-all text-[10px] text-muted-foreground">
                            Audience {{ reader.approved_audience }} · 最近轮换 {{ lastReset(reader) }}
                        </p>
                    </div>
                    <span v-if="mismatched(reader)" class="status-badge status-warning">需要重建</span>
                </div>
                <div class="mt-2 flex flex-wrap gap-1.5">
                    <UiButton variant="ghost" size="sm" :disabled="pending" @click="emit('copy', reader)">
                        <Copy :size="12" aria-hidden="true" />复制 ID
                    </UiButton>
                    <UiButton v-if="readerAllowed" variant="ghost" size="sm" :disabled="pending" @click="emit('reset', reader)">
                        <RefreshCw :size="12" aria-hidden="true" />重置秘密
                    </UiButton>
                    <UiButton v-if="readerAllowed" variant="ghost" size="sm" :disabled="pending" @click="emit('toggle', reader)">
                        {{ reader.enabled ? '停用' : '启用' }}
                    </UiButton>
                    <UiButton
                        v-if="readerAllowed && mismatched(reader)"
                        variant="outline"
                        size="sm"
                        :disabled="pending"
                        @click="emit('create')"
                    >用当前 Audience 重建</UiButton>
                </div>
            </article>
        </div>
    </article>
</template>
