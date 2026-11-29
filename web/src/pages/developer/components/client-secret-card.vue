<script setup lang="ts">
import { computed } from 'vue'
import { Copy, KeyRound, RefreshCw } from '@lucide/vue'
import UiButton from '@/components/ui/button/button.vue'
import type { Environment } from '../api/type'

const props = defineProps<{
    environment: Environment
    pending: boolean
}>()
const emit = defineEmits<{
    reset: []
    copy: [value: string]
}>()

const serverWeb = computed(() => props.environment.primary_client_kind === 'server_web')
const lastReset = computed(() =>
    props.environment.secret_updated_at
        ? new Date(props.environment.secret_updated_at * 1000).toLocaleString('zh-CN')
        : '—',
)
</script>

<template>
    <article class="space-y-4 rounded-xl border border-border bg-card p-4" data-credential-card="client">
        <header class="flex flex-wrap items-start justify-between gap-2">
            <div class="min-w-0">
                <h3 class="flex items-center gap-2 text-sm font-semibold">
                    <KeyRound :size="15" class="text-primary" aria-hidden="true" />OIDC 客户端密钥
                </h3>
                <p class="mt-1 text-[11px] leading-5 text-muted-foreground">
                    服务端 Web 用它在服务端兑换授权码，通常放在环境变量 <code class="mono">CLIENT_SECRET</code>。
                    浏览器不能保存该秘密。
                </p>
            </div>
            <span
                class="status-badge"
                :class="
                    !serverWeb
                        ? 'status-muted'
                        : environment.secret_configured
                          ? 'status-success'
                          : 'status-warning'
                "
            >
                {{ !serverWeb ? '不适用' : environment.secret_configured ? '已配置' : '未配置' }}
            </span>
        </header>

        <template v-if="serverWeb">
            <div class="copy-field">
                <div class="min-w-0">
                    <p class="text-[10px] font-semibold uppercase tracking-wider text-muted-foreground">Client ID</p>
                    <code class="mt-1 block break-all">{{ environment.client_id }}</code>
                </div>
                <button
                    type="button"
                    class="icon-button"
                    aria-label="复制 Client ID"
                    title="复制 Client ID"
                    @click="emit('copy', environment.client_id)"
                >
                    <Copy :size="13" aria-hidden="true" />
                </button>
            </div>
            <dl class="grid gap-2 text-[11px] sm:grid-cols-2">
                <div class="rounded-lg border border-border bg-muted/25 p-2.5">
                    <dt class="text-muted-foreground">最近轮换</dt>
                    <dd class="mt-1 font-medium">{{ lastReset }}</dd>
                </div>
                <div class="rounded-lg border border-border bg-muted/25 p-2.5">
                    <dt class="text-muted-foreground">签发序号</dt>
                    <dd class="mt-1 font-medium">
                        {{ environment.secret_revision === 0 ? '初始签发' : `第 ${environment.secret_revision} 次轮换` }}
                    </dd>
                </div>
            </dl>
            <div class="flex flex-wrap items-center justify-between gap-2 border-t border-border pt-3">
                <p class="text-[10.5px] text-muted-foreground">
                    关闭交接后无法再次查看；丢失只能重置，旧密钥会立即失效。
                </p>
                <UiButton variant="outline" :disabled="pending" :loading="pending" @click="emit('reset')">
                    <RefreshCw :size="13" aria-hidden="true" />重置客户端密钥
                </UiButton>
            </div>
        </template>

        <p v-else class="text-[11.5px] leading-5 text-muted-foreground">
            浏览器 SPA 与桌面/CLI 原生客户端使用授权码 + S256 PKCE，不持有客户端密钥，因此没有可重置的秘密。
            如后端需要校验访问令牌，请使用右侧的 API 内省凭据。
        </p>
    </article>
</template>
