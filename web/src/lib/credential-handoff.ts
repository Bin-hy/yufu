export type HandoffKind = 'client_secret' | 'reader_secret'
export type HandoffEnvironmentKind = 'development' | 'production'

export interface HandoffItem {
    id: string
    kind: HandoffKind
    environmentId: string
    environmentKind: HandoffEnvironmentKind
    label: string
    secret: string
    clientId?: string
    readerId?: string
    audience?: string
    env: Record<string, string>
}

function environmentLabel(kind: HandoffEnvironmentKind) {
    return kind === 'development' ? '开发环境' : '生产环境'
}

export function clientSecretHandoff(input: {
    environmentId: string
    environmentKind: HandoffEnvironmentKind
    clientId: string
    secret: string
    issuer: string
}): HandoffItem {
    return {
        id: `client:${input.environmentId}`,
        kind: 'client_secret',
        environmentId: input.environmentId,
        environmentKind: input.environmentKind,
        label: `${environmentLabel(input.environmentKind)} · OIDC 客户端密钥`,
        secret: input.secret,
        clientId: input.clientId,
        env: {
            ISSUER: input.issuer,
            CLIENT_ID: input.clientId,
            CLIENT_SECRET: input.secret,
        },
    }
}

export function readerSecretHandoff(input: {
    environmentId: string
    environmentKind: HandoffEnvironmentKind
    readerId: string
    audience: string
    secret: string
    issuer: string
}): HandoffItem {
    return {
        id: `reader:${input.readerId}`,
        kind: 'reader_secret',
        environmentId: input.environmentId,
        environmentKind: input.environmentKind,
        label: `${environmentLabel(input.environmentKind)} · API 内省凭据`,
        secret: input.secret,
        readerId: input.readerId,
        audience: input.audience,
        env: {
            ISSUER: input.issuer,
            READER_CLIENT_ID: input.readerId,
            READER_CLIENT_SECRET: input.secret,
        },
    }
}

export function handoffEnvText(item: HandoffItem): string {
    return [
        `# ${item.label}`,
        ...Object.entries(item.env).map(([key, value]) => `${key}=${value}`),
        '',
    ].join('\n')
}

export function handoffFileName(item: HandoffItem): string {
    const kind = item.kind === 'client_secret' ? 'client-secret' : 'introspection'
    return `yufu-${item.environmentKind}-${kind}.env`
}
