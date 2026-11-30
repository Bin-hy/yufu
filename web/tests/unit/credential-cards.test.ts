import { afterEach, expect, it } from 'vitest'
import { mount, flushPromises, type VueWrapper } from '@vue/test-utils'
import ClientSecretCard from '@/pages/developer/components/client-secret-card.vue'
import IntrospectionCredentialCard from '@/pages/developer/components/introspection-credential-card.vue'
import type { Environment, Reader } from '@/pages/developer/api/type'

let wrappers: VueWrapper[] = []
afterEach(() => {
    wrappers.forEach((wrapper) => wrapper.unmount())
    wrappers = []
})

const config = {
    launch_url: null,
    launch_description: null,
    client_kind: 'server_web' as const,
    redirect_uris: ['https://app.example/callback'],
    post_logout_redirect_uris: [],
    browser_origins: [],
    access_audience: 'urn:app:api',
    identity_scopes: 'openid profile',
    consent_policy: 'user_consent' as const,
    logout_capability: 'online' as const,
    backchannel_logout_uri: null,
}
function environment(kind: 'server_web' | 'browser_spa', configured = true): Environment {
    return {
        environment_id: 'env',
        kind: 'development',
        client_id: 'client-id',
        primary_client_kind: kind,
        secret_revision: 2,
        secret_configured: configured,
        secret_updated_at: 1_700_000_000,
        revision: 1,
        lifecycle_epoch: 1,
        active_version_id: 'version',
        latest: { version_id: 'version', version: 1, config, candidate_client_id: null },
        active_config: config,
        pending_approval: null,
    }
}
function reader(id: string, created: number, audience: string, enabled = true): Reader {
    return {
        id,
        reader_id: id,
        environment_id: 'env',
        approved_audience: audience,
        enabled,
        revision: 1,
        created_at: created,
        updated_at: created + 10,
    }
}

it('客户端密钥卡片区分服务端 Web 与 SPA', async () => {
    const server = mount(ClientSecretCard, {
        props: { environment: environment('server_web'), pending: false },
    })
    wrappers.push(server)
    await flushPromises()
    expect(server.text()).toContain('已配置')
    expect(server.text()).toContain('第 2 次')
    await server.find('button[aria-label="复制 Client ID"]').trigger('click')
    expect(server.emitted('copy')?.[0]?.[0]).toBe('client-id')
    await server.findAll('button').find((button) => button.text().includes('重置客户端密钥'))!.trigger('click')
    expect(server.emitted('reset')).toHaveLength(1)

    const spa = mount(ClientSecretCard, {
        props: { environment: environment('browser_spa', false), pending: false },
    })
    wrappers.push(spa)
    await flushPromises()
    expect(spa.text()).toContain('不适用')
    expect(spa.text()).toContain('不持有客户端密钥')
    expect(spa.findAll('button').some((button) => button.text().includes('重置客户端密钥'))).toBe(false)
})

it('内省凭据默认选择最早启用且匹配 Audience 的凭据', async () => {
    const card = mount(IntrospectionCredentialCard, {
        props: {
            readers: [
                reader('reader-new', 200, 'urn:app:api'),
                reader('reader-old', 100, 'urn:app:api'),
                reader('reader-mismatch', 300, 'urn:old:api'),
            ],
            activeAudience: 'urn:app:api',
            pending: false,
            readerAllowed: true,
        },
    })
    wrappers.push(card)
    await flushPromises()
    const defaultArticle = card
        .findAll('article')
        .find((article) => article.text().includes('默认') && article.text().includes('reader-'))
    expect(defaultArticle?.text()).toContain('reader-old')
    expect(card.text()).toContain('附加凭据与历史凭据')
    expect(card.text()).toContain('reader-new')
    expect(card.text()).toContain('Audience 已变更')
    expect(card.text()).toContain('需要重建')
})

it('停用默认凭据后默认标记移动到下一个可用凭据', async () => {
    const card = mount(IntrospectionCredentialCard, {
        props: {
            readers: [
                reader('reader-old', 100, 'urn:app:api', false),
                reader('reader-new', 200, 'urn:app:api', true),
            ],
            activeAudience: 'urn:app:api',
            pending: false,
            readerAllowed: true,
        },
    })
    wrappers.push(card)
    await flushPromises()
    const defaultArticle = card
        .findAll('article')
        .find((article) => article.text().includes('默认') && article.text().includes('reader-'))
    expect(defaultArticle?.text()).toContain('reader-new')
})

it('无生效 Audience 时禁用创建并提示先完成配置', async () => {
    const card = mount(IntrospectionCredentialCard, {
        props: { readers: [], activeAudience: null, pending: false, readerAllowed: true },
    })
    wrappers.push(card)
    await flushPromises()
    expect(card.text()).toContain('先完成配置')
    const create = card.findAll('button').find((button) => button.text().includes('创建默认凭据'))!
    expect(create.attributes('disabled')).toBeDefined()
})

it('原生客户端不提供内省凭据创建入口', async () => {
    const card = mount(IntrospectionCredentialCard, {
        props: {
            readers: [],
            activeAudience: 'urn:app:api',
            pending: false,
            readerAllowed: false,
        },
    })
    wrappers.push(card)
    await flushPromises()
    expect(card.text()).toContain('原生客户端不提供 API 内省凭据')
    const create = card.findAll('button').find((button) => button.text().includes('创建默认凭据'))
    expect(create?.attributes('disabled')).toBeDefined()
})
