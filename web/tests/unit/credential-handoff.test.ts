import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { mount, flushPromises, type VueWrapper } from '@vue/test-utils'
import CredentialHandoffDrawer from '@/pages/developer/components/credential-handoff-drawer.vue'
import {
    clientSecretHandoff,
    handoffEnvText,
    handoffFileName,
    readerSecretHandoff,
} from '@/lib/credential-handoff'

const mocked = vi.hoisted(() => ({ modal: vi.fn(), toast: vi.fn() }))
vi.mock('@/utils/modal', () => ({ showModal: mocked.modal }))
vi.mock('@/utils/toast', () => ({ emitToast: mocked.toast }))

const client = clientSecretHandoff({
    environmentId: 'dev-env',
    environmentKind: 'development',
    clientId: 'client-dev',
    secret: 'client-secret-value',
    issuer: 'https://id.example',
})
const reader = readerSecretHandoff({
    environmentId: 'prod-env',
    environmentKind: 'production',
    readerId: 'reader-prod',
    audience: 'urn:app:api',
    secret: 'reader-secret-value',
    issuer: 'https://id.example',
})
let wrappers: VueWrapper[] = []

beforeEach(() => {
    mocked.modal.mockReset()
    mocked.toast.mockReset()
    mocked.modal.mockResolvedValue(false)
})
afterEach(() => {
    wrappers.forEach((wrapper) => wrapper.unmount())
    wrappers = []
    document.body.innerHTML = ''
})

function mountDrawer() {
    const wrapper = mount(CredentialHandoffDrawer, {
        attachTo: document.body,
        props: { open: true, items: [client, reader] },
    })
    wrappers.push(wrapper)
    return wrapper
}
function button(label: string) {
    return [...document.querySelectorAll<HTMLButtonElement>('[role="dialog"] button')].find(
        (candidate) => candidate.textContent?.trim() === label,
    )!
}

describe('credential handoff', () => {
    it('generates environment-specific env files without mixing secret types', () => {
        expect(Object.keys(client.env)).toEqual(['ISSUER', 'CLIENT_ID', 'CLIENT_SECRET'])
        expect(Object.keys(reader.env)).toEqual([
            'ISSUER',
            'READER_CLIENT_ID',
            'READER_CLIENT_SECRET',
        ])
        expect(handoffEnvText(client)).toContain('CLIENT_SECRET=client-secret-value')
        expect(handoffEnvText(client)).not.toContain('READER_CLIENT_ID')
        expect(handoffEnvText(reader)).toContain('READER_CLIENT_ID=reader-prod')
        expect(handoffEnvText(reader)).not.toContain('\nCLIENT_ID=')
        expect(handoffFileName(client)).toBe('yufu-development-client-secret.env')
        expect(handoffFileName(reader)).toBe('yufu-production-introspection.env')
    })

    it('requires acknowledgement before the primary close', async () => {
        const wrapper = mountDrawer()
        await flushPromises()
        expect(button('我已安全保存').disabled).toBe(true)
        const ack = document.getElementById('credential-handoff-ack') as HTMLInputElement
        ack.click()
        await flushPromises()
        expect(button('我已安全保存').disabled).toBe(false)
        button('我已安全保存').click()
        await flushPromises()
        expect(wrapper.emitted('update:open')?.[0]?.[0]).toBe(false)
        expect(wrapper.emitted('closed')).toHaveLength(1)
    })

    it('asks for confirmation before abandoning and stays open when cancelled', async () => {
        mountDrawer()
        await flushPromises()
        button('放弃并关闭').click()
        await flushPromises()
        expect(mocked.modal).toHaveBeenCalledWith(
            expect.objectContaining({ confirmText: '放弃并关闭', destructive: true }),
        )
        expect(document.querySelector('[role="dialog"]')).not.toBeNull()
    })

    it('blocks the header close until confirmed and closes after confirmation', async () => {
        const wrapper = mountDrawer()
        await flushPromises()
        const close = document.querySelector<HTMLButtonElement>(
            '[role="dialog"] button[aria-label="关闭弹窗"]',
        )!
        close.click()
        await flushPromises()
        expect(mocked.modal).toHaveBeenCalledTimes(1)
        expect(wrapper.emitted('update:open')).toBeUndefined()
        mocked.modal.mockResolvedValue(true)
        close.click()
        await flushPromises()
        expect(wrapper.emitted('update:open')?.[0]?.[0]).toBe(false)
        expect(wrapper.emitted('closed')).toHaveLength(1)
    })
})
