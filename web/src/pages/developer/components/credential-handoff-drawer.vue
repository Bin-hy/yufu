<script setup lang="ts">
import { ref, watch } from 'vue'
import { Copy, Download, ShieldAlert } from '@lucide/vue'
import UiDialog from '@/components/ui/dialog/dialog.vue'
import UiButton from '@/components/ui/button/button.vue'
import { showModal } from '@/utils/modal'
import { emitToast } from '@/utils/toast'
import {
    handoffEnvText,
    handoffFileName,
    type HandoffItem,
} from '@/lib/credential-handoff'

const props = defineProps<{
    open: boolean
    items: HandoffItem[]
}>()
const emit = defineEmits<{
    'update:open': [value: boolean]
    closed: []
}>()

const acknowledged = ref(false)
watch(
    () => props.open,
    (open) => {
        if (open) acknowledged.value = false
    },
)

async function copy(value: string, label: string) {
    try {
        await navigator.clipboard.writeText(value)
        emitToast({ type: 'success', message: label + '已复制' })
    } catch {
        emitToast({ type: 'error', message: '无法访问剪贴板，请手动选择复制' })
    }
}

function download(item: HandoffItem) {
    const blob = new Blob([handoffEnvText(item)], { type: 'text/plain;charset=utf-8' })
    const url = URL.createObjectURL(blob)
    const anchor = document.createElement('a')
    anchor.href = url
    anchor.download = handoffFileName(item)
    anchor.click()
    URL.revokeObjectURL(url)
}

async function confirmAbandon(): Promise<boolean> {
    return showModal({
        title: '密钥尚未保存',
        content: '关闭后这些密钥将永久丢失，无法再次查看；只能重新重置生成。',
        confirmText: '放弃并关闭',
        cancelText: '继续保存',
        destructive: true,
    })
}

async function beforeClose(): Promise<boolean> {
    if (acknowledged.value) return true
    return confirmAbandon()
}

async function abandon() {
    if (!(await confirmAbandon())) return
    acknowledged.value = false
    emit('update:open', false)
    emit('closed')
}

function saveAndClose() {
    if (!acknowledged.value) return
    acknowledged.value = false
    emit('update:open', false)
    emit('closed')
}

function updateOpen(value: boolean) {
    emit('update:open', value)
    if (!value) {
        acknowledged.value = false
        emit('closed')
    }
}
</script>

<template>
    <UiDialog
        :open="open"
        title="保存接入凭据"
        description="秘密只展示一次，请复制或下载后再关闭。"
        size="lg"
        side
        hide-footer
        :before-close="beforeClose"
        @update:open="updateOpen"
    >
        <div class="space-y-4">
            <div class="inline-notice is-warning">
                <ShieldAlert :size="15" class="mt-0.5 shrink-0 text-warning" aria-hidden="true" />
                <p>
                    仅此次展示。关闭后无法再次查看；如果丢失，只能在接入凭据区重置，旧密钥会立即失效。
                </p>
            </div>

            <article
                v-for="item in items"
                :key="item.id"
                class="space-y-3 rounded-xl border border-border bg-card p-4"
                :data-credential-kind="item.kind"
                :data-credential-environment="item.environmentKind"
                :data-reader-id="item.readerId"
            >
                <div class="flex flex-wrap items-start justify-between gap-2">
                    <div class="min-w-0">
                        <h3 class="text-sm font-semibold">{{ item.label }}</h3>
                        <p class="mt-1 text-[11px] text-muted-foreground">
                            {{ item.kind === 'client_secret' ? '用于服务端兑换授权码' : '用于服务端调用 /oidc/introspect' }}
                        </p>
                    </div>
                    <span
                        class="status-badge"
                        :class="item.environmentKind === 'production' ? 'status-warning' : 'status-info'"
                    >{{ item.environmentKind === 'development' ? '开发环境' : '生产环境' }}</span>
                </div>

                <dl class="space-y-1.5 text-[11px]">
                    <div v-if="item.clientId" class="flex flex-wrap justify-between gap-2">
                        <dt class="text-muted-foreground">Client ID</dt>
                        <dd class="mono break-all text-right">{{ item.clientId }}</dd>
                    </div>
                    <div v-if="item.readerId" class="flex flex-wrap justify-between gap-2">
                        <dt class="text-muted-foreground">Reader ID</dt>
                        <dd class="mono break-all text-right">{{ item.readerId }}</dd>
                    </div>
                    <div v-if="item.audience" class="flex flex-wrap justify-between gap-2">
                        <dt class="text-muted-foreground">Audience</dt>
                        <dd class="mono break-all text-right">{{ item.audience }}</dd>
                    </div>
                </dl>

                <div class="copy-field">
                    <code data-credential-secret class="break-all">{{ item.secret }}</code>
                    <button
                        type="button"
                        class="icon-button"
                        :aria-label="'复制 ' + item.label"
                        title="复制密钥"
                        @click="copy(item.secret, '密钥')"
                    >
                        <Copy :size="14" aria-hidden="true" />
                    </button>
                </div>

                <div class="flex flex-wrap gap-2">
                    <UiButton variant="outline" size="sm" @click="copy(item.secret, '密钥')">
                        <Copy :size="13" aria-hidden="true" />复制密钥
                    </UiButton>
                    <UiButton variant="outline" size="sm" @click="download(item)">
                        <Download :size="13" aria-hidden="true" />下载 .env
                    </UiButton>
                </div>
            </article>

            <label class="checkbox-field">
                <input id="credential-handoff-ack" v-model="acknowledged" type="checkbox" />
                <span>我已安全保存以上 {{ items.length }} 个秘密</span>
            </label>

            <div class="flex flex-wrap justify-end gap-2 border-t border-border pt-4">
                <UiButton variant="outline" @click="abandon">放弃并关闭</UiButton>
                <UiButton :disabled="!acknowledged" @click="saveAndClose">我已安全保存</UiButton>
            </div>
        </div>
    </UiDialog>
</template>
