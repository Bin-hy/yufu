<script setup lang="ts">
import type { AccessSource } from '../../api/access-type'

defineProps<{ sources: AccessSource[] }>()

function text(source: AccessSource) {
    if (source.kind === 'direct') return '直配'
    if (source.kind === 'group') return `组：${source.label}`
    return source.label
}
</script>

<template>
    <div class="flex flex-wrap gap-1">
        <span
            v-for="source in sources"
            :key="source.kind + ':' + source.source_id"
            class="status-badge"
            :class="
                source.kind === 'direct'
                    ? 'status-brand'
                    : source.kind === 'group'
                      ? 'status-info'
                      : 'status-muted'
            "
            :title="source.label"
        >{{ text(source) }}</span>
        <span v-if="!sources.length" class="text-[10.5px] text-muted-foreground">无来源</span>
    </div>
</template>
