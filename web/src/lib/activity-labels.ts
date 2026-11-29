const labels: Record<string, string> = {
    'session.login': '登录账户',
    'session.reauthenticate': '重新认证',
    'session.revoke': '退出中心会话',
    'session.rp_logout': '退出应用',
    'consent.grant': '同意资料授权',
    'consent.withdraw': '撤回资料授权',
    'account.profile.update': '更新账户资料',
    'account.password.change': '修改密码',
    'account.password.reset': '重置密码',
    'account.invitation.accept': '接受邀请',
    'external.bind': '绑定第三方身份',
    'external.unbind': '解绑第三方身份',
    'external.login': '第三方登录',
    'external.account_create': '创建第三方账户',
}

export function activityLabel(action: string) {
    return labels[action] ?? '安全操作'
}

export function activityResultLabel(result: string) {
    if (result === 'success') return '成功'
    if (result === 'denied') return '已拒绝'
    return '失败'
}

export function activityResultTone(result: string) {
    if (result === 'success') return 'status-success'
    if (result === 'denied') return 'status-warning'
    return 'status-danger'
}
