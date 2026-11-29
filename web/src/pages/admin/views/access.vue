<script setup lang="ts">
defineOptions({ name: 'AdminAccessDirectory' })
import { computed } from 'vue'
import { useRoute } from 'vue-router'
import PageHeader from '@/components/workspace/page-header.vue'
import AccessAppsView from '../components/access/access-apps-view.vue'
import AccessGroupsView from '../components/access/access-groups-view.vue'
import AccessAccountsView from '../components/access/access-accounts-view.vue'

const route = useRoute()
const view = computed(() => {
    const name = String(route.name ?? '')
    if (name === 'admin-access-groups') return 'groups'
    if (name === 'admin-access-accounts') return 'accounts'
    return 'apps'
})
const views = [
    { id: 'apps', label: '按应用', name: 'admin-access-apps' },
    { id: 'groups', label: '按用户组', name: 'admin-access-groups' },
    { id: 'accounts', label: '按账户', name: 'admin-access-accounts' },
] as const
</script>

<template>
    <div class="workspace-page">
        <PageHeader
            title="访问授权"
            eyebrow="ACCESS"
            hint="统一查看应用、用户组与账户之间的生产访问关系；批量变更原子生效，来源与继承始终可见。"
        >
            <nav class="access-tabs" aria-label="访问授权视角">
                <RouterLink
                    v-for="item in views"
                    :key="item.id"
                    :to="{ name: item.name }"
                    class="access-tab"
                    :class="{ 'is-active': view === item.id }"
                    :aria-current="view === item.id ? 'page' : undefined"
                >{{ item.label }}</RouterLink>
            </nav>
        </PageHeader>

        <AccessAppsView v-if="view === 'apps'" />
        <AccessGroupsView v-else-if="view === 'groups'" />
        <AccessAccountsView v-else />
    </div>
</template>

<style scoped>
.access-tabs {
    display: inline-flex;
    gap: 4px;
    padding: 3px;
    border: 1px solid hsl(var(--border));
    border-radius: 9px;
    background: hsl(var(--muted) / 0.35);
}
.access-tab {
    padding: 5px 12px;
    border-radius: 6px;
    color: hsl(var(--muted-foreground));
    font-size: 11.5px;
    font-weight: 600;
    transition: color 120ms ease, background 120ms ease, box-shadow 120ms ease;
}
.access-tab:hover {
    color: hsl(var(--foreground));
}
.access-tab.is-active {
    background: hsl(var(--card));
    color: hsl(var(--foreground));
    box-shadow: var(--shadow-sm);
}
</style>
