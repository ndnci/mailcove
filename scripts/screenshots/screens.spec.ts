import { mkdirSync } from 'node:fs'
import { expect, test, type Browser, type Page } from '@playwright/test'

// The screens of the README and the documentation, in English, light and dark, from a Mailcove
// started in demo mode and seeded by seed.py (fictional data only). Each screen is taken in both
// themes one after the other, so that both show the same state (which messages are read…).
test.describe.configure({ mode: 'serial' })

const BASE = (process.env.MAILCOVE_URL ?? 'http://localhost:8025').replace(/\/$/, '')
const OUT = process.env.SCREENSHOTS_DIR ?? 'out'
const PROJECT = '/p/default'

type Theme = 'light' | 'dark'
type Mode = 'simple' | 'advanced'
interface Message {
  id: string
  subject: string
  to: { address: string }[]
}

let messages: Message[] = []

async function api(method: string, path: string, body?: unknown) {
  const res = await fetch(`${BASE}/api/v1${path}`, {
    method,
    headers: body === undefined ? undefined : { 'Content-Type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
  })
  expect(res.ok, `${method} ${path}: ${res.status}`).toBeTruthy()
  return res.status === 204 ? undefined : res.json()
}

function message(subject: string, to: string): Message {
  const found = messages.find((m) => m.subject === subject && m.to.some((a) => a.address === to))
  expect(found, `message "${subject}" to ${to}`).toBeTruthy()
  return found as Message
}

/** Opens a message the way a click in the list does, its preview loaded. */
async function openMessage(page: Page, m: Message, waitFor?: string) {
  await api('PATCH', `/messages/${m.id}`, { is_read: true })
  await page.goto(`${PROJECT}/m/${m.id}`)
  await expect(page.getByRole('heading', { name: m.subject })).toBeVisible()
  if (waitFor) await expect(page.frameLocator('iframe[title="Preview"]').getByText(waitFor).first()).toBeVisible()
}

async function shoot(browser: Browser, name: string, mode: Mode, open: (page: Page) => Promise<void>) {
  for (const theme of ['light', 'dark'] as Theme[]) {
    const context = await browser.newContext({
      baseURL: BASE,
      viewport: { width: 1440, height: 900 },
      deviceScaleFactor: 1600 / 1440,
      locale: 'en-US',
      timezoneId: 'UTC',
      colorScheme: theme,
    })
    await context.addInitScript(
      ([t, m]) => {
        localStorage.setItem('mailcove.theme', t)
        localStorage.setItem('mailcove.mode', m)
        localStorage.setItem('mailcove.locale', 'en')
      },
      [theme, mode],
    )
    const page = await context.newPage()
    await open(page)
    await expect(page.getByLabel('Live updates connected')).toBeVisible()
    await expect(page.locator('html')).toHaveClass(theme === 'dark' ? /\bdark\b/ : /^(?!.*\bdark\b)/)
    await page.evaluate(() => document.fonts.ready)
    await page.mouse.move(1439, 899)
    await page.waitForTimeout(800)
    await page.screenshot({ path: `${OUT}/${name}-${theme}.png`, animations: 'disabled' })
    await context.close()
  }
}

test('screens', async ({ browser }) => {
  mkdirSync(OUT, { recursive: true })
  messages = (await api('GET', '/projects/default/messages?limit=100')).items
  const order = message('Your order #A-10482 is confirmed', 'alice@example.com')
  const welcome = message('Welcome to Acme, confirm your email', 'alice@example.com')
  const aboard = message('Welcome aboard, confirm your email', 'alice@example.com')
  const code = message('Your Acme sign-in code', 'bob@example.com')

  // Advanced mode: a confirmed order in the HTML preview.
  await shoot(browser, 'hero', 'advanced', (page) => openMessage(page, order, 'Track my order'))

  // Simple mode: the inbox and one message, nothing else.
  await shoot(browser, 'simple', 'simple', (page) => openMessage(page, welcome, 'Confirm my email'))

  // The one-time code found in a sign-in email.
  await shoot(browser, 'codes', 'advanced', async (page) => {
    await openMessage(page, code)
    await page.getByRole('tab', { name: /Links & codes/ }).click()
    await expect(page.getByText('482913', { exact: true })).toBeVisible()
  })

  // The Quick actions launcher (Ctrl+K) over the inbox.
  await shoot(browser, 'quick-actions', 'advanced', async (page) => {
    await openMessage(page, order, 'Track my order')
    await page.keyboard.press('Control+K')
    await expect(page.getByRole('dialog').getByText('Temporary inbox', { exact: true })).toBeVisible()
  })

  // Automation & CI, on the Playwright recipe.
  await shoot(browser, 'automation', 'advanced', async (page) => {
    await page.goto(`${PROJECT}/automation`)
    await page.getByRole('tab', { name: 'Playwright' }).click()
    await expect(page.getByText("import { test, expect } from '@playwright/test'")).toBeVisible()
  })

  // Webhooks and the deliveries made while seed.py sent its messages.
  await shoot(browser, 'webhooks', 'advanced', async (page) => {
    await page.goto(`${PROJECT}/webhooks`)
    await expect(page.getByText('Delivered').first()).toBeVisible()
  })

  // Inboxes: default, temporary ones and one with failure simulation.
  await shoot(browser, 'inboxes', 'advanced', async (page) => {
    await page.goto(`${PROJECT}/inboxes`)
    await expect(page.getByText('PR #512 preview').first()).toBeVisible()
    await expect(page.getByText('Chaos testing').first()).toBeVisible()
  })

  // Two versions of a welcome email compared.
  await shoot(browser, 'compare', 'advanced', async (page) => {
    await page.goto(`${PROJECT}/compare?a=${welcome.id}&b=${aboard.id}`)
    await expect(page.getByText('Changed fields')).toBeVisible()
  })
})
