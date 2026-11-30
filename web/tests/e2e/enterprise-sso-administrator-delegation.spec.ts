import { randomUUID } from 'node:crypto'

import { expect, test, type APIRequestContext, type Browser, type BrowserContext, type Page } from '@playwright/test'

import { config, type SsoConfig } from './enterprise-sso-fixture'

interface Account {
  username: string
  password: string
  nickname: string
}

async function json<T = Record<string, unknown>>(
  response: { text(): Promise<string>; status(): number },
  expected = 200,
): Promise<T> {
  const body = await response.text()
  expect(response.status(), body).toBe(expected)
  return JSON.parse(body) as T
}

async function csrf(request: APIRequestContext, cfg: SsoConfig): Promise<string> {
  const response = await request.get(cfg.opOrigin + '/api/v1/identity/csrf', {
    headers: { origin: cfg.opOrigin },
  })
  return (await json<{ csrf_token: string }>(response)).csrf_token
}

async function write(
  request: APIRequestContext,
  cfg: SsoConfig,
  method: string,
  path: string,
  data: unknown,
): Promise<Awaited<ReturnType<APIRequestContext['fetch']>>> {
  return request.fetch(cfg.opOrigin + '/api/v1' + path, {
    method,
    headers: { origin: cfg.opOrigin, 'x-csrf-token': await csrf(request, cfg) },
    data,
  })
}

async function centerLogin(page: Page, cfg: SsoConfig, username: string, password: string) {
  await page.goto(cfg.opOrigin + '/login')
  await page.getByLabel('用户名', { exact: true }).fill(username)
  await page.getByLabel('密码', { exact: true }).fill(password)
  await page.getByRole('button', { name: '登录', exact: true }).click()
  await page.waitForURL(
    (url) => url.origin === cfg.opOrigin && url.pathname === '/account',
    { timeout: 30_000 },
  )
  await expect(page.locator('.nav-group-title').first()).toBeVisible()
}

async function inviteAndAccept(
  rootRequest: APIRequestContext,
  browser: Browser,
  cfg: SsoConfig,
  account: Account,
): Promise<{ context: BrowserContext; page: Page; userId: number }> {
  const issued = await json<{ secret: string }>(
    await write(rootRequest, cfg, 'POST', '/admin/invitations', {
      purpose: 'onboarding',
      person_kind: 'employee',
      developer_grant: false,
      target_user_id: null,
    }),
  )
  const context = await browser.newContext({ ignoreHTTPSErrors: true })
  const page = await context.newPage()
  page.setDefaultTimeout(30_000)
  const exchange = await json<{ action_id: string }>(
    await write(context.request, cfg, 'POST', '/identity/actions/exchange', {
      kind: 'invitation',
      secret: issued.secret,
    }),
  )
  const accepted = await json<{ user_id: number }>(
    await write(context.request, cfg, 'POST', '/identity/invitations/accept', {
      action_id: exchange.action_id,
      existing_account: false,
      username: account.username,
      password: account.password,
      nickname: account.nickname,
    }),
  )
  return { context, page, userId: accepted.user_id }
}

test('super administrator delegates and revokes an enterprise administrator from the panel', async ({
  page,
  browser,
}) => {
  test.setTimeout(120_000)
  const cfg = config()
  const suffix = randomUUID().slice(0, 8)
  const account: Account = {
    username: `delegated-${suffix}`,
    password: `Delegated-${suffix}-Passw0rd!`,
    nickname: `Delegated ${suffix}`,
  }
  let delegatedContext: BrowserContext | undefined
  try {
    await centerLogin(page, cfg, cfg.username, cfg.password)
    const created = await inviteAndAccept(page.request, browser, cfg, account)
    delegatedContext = created.context

    await page.goto(cfg.opOrigin + '/admin/administrators')
    await expect(page.getByRole('heading', { name: '管理员', exact: true })).toBeVisible()
    await expect(page.getByText('内置超级管理员').first()).toBeVisible()

    await page.getByRole('button', { name: '授予管理员' }).click()
    const input = page.locator('#administrator-candidate')
    await input.click()
    await input.fill(account.username)
    await page.locator(`.entity-picker-option[data-value="${created.userId}"]`).click()
    const grantedResponse = page.waitForResponse(
      (response) =>
        response.url().endsWith(`/api/v1/admin/administrators/${created.userId}`) &&
        response.request().method() === 'PATCH',
    )
    await page.getByRole('dialog').getByRole('button', { name: '授予管理员' }).click()
    await json(await grantedResponse)
    await expect(page.getByText('委派管理员').first()).toBeVisible()

    await centerLogin(created.page, cfg, account.username, account.password)
    await expect(
      created.page.locator('.nav-group-title').filter({ hasText: '企业管理' }),
    ).toBeVisible()
    await created.page.goto(cfg.opOrigin + '/admin/accounts')
    await expect(created.page.getByRole('heading', { name: '企业账户' })).toBeVisible()
    await created.page.goto(cfg.opOrigin + '/admin/administrators')
    await expect(created.page.getByText('无法访问此页面')).toBeVisible()

    await page.reload()
    const row = page.locator('tr', { hasText: account.username })
    await expect(row).toBeVisible()
    await row.getByRole('button', { name: '撤销管理员' }).click()
    const revokedResponse = page.waitForResponse(
      (response) =>
        response.url().endsWith(`/api/v1/admin/administrators/${created.userId}`) &&
        response.request().method() === 'PATCH',
    )
    await page.getByRole('alertdialog').getByRole('button', { name: '撤销管理员' }).click()
    await json(await revokedResponse)
    await expect(page.locator('tr', { hasText: account.username })).toHaveCount(0)

    await created.page.reload()
    await expect(
      created.page.locator('.nav-group-title').filter({ hasText: '企业管理' }),
    ).toHaveCount(0)
    await created.page.goto(cfg.opOrigin + '/admin/accounts')
    await expect(created.page.getByText('无法访问此页面')).toBeVisible()
  } finally {
    await delegatedContext?.close()
  }
})
