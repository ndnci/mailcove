import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { IconBrandGithub, IconClock, IconRobot, IconTerminal2, IconWebhook, IconBrandJavascript, IconCode } from '@tabler/icons-react'
import { useApp } from '../lib/app'
import { useCurrentProject } from '../lib/project'
import { CopyButton, PageHeader, Section, Tabs } from '../components/ui/basic'
import { SmtpSettings } from '../components/forms/smtp-settings'
import { NotFoundPage } from './not-found'

function Snippet({ code }: { code: string }) {
  return (
    <div className="relative">
      <pre className="code scroll-thin overflow-x-auto">{code}</pre>
      <div className="absolute top-1.5 right-1.5">
        <CopyButton value={code} className="text-zinc-300 hover:bg-zinc-800 hover:text-white" />
      </div>
    </div>
  )
}

type Tool = 'curl' | 'cli' | 'playwright' | 'actions' | 'webhook'

/** Ready-to-paste recipes to use Mailcove from automated tests and CI pipelines. */
export function AutomationPage() {
  const { t } = useTranslation()
  const { system } = useApp()
  const project = useCurrentProject()
  const [tool, setTool] = useState<Tool>('curl')
  if (!project) return <NotFoundPage />
  const url = window.location.origin
  const auth = system.auth.enabled ? ' \\\n  -H "Authorization: Bearer $MAILCOVE_TOKEN"' : ''
  const authHeader = system.auth.enabled ? `,\n  { headers: { Authorization: \`Bearer \${process.env.MAILCOVE_TOKEN}\` } }` : ''
  const p = project.slug

  const snippets: Record<Tool, string> = {
    curl: `# Wait up to 30s for the email, then print its first link and code
curl -fsS "${url}/api/v1/projects/${p}/messages/wait?to=alice@example.com&subject=Welcome&timeout=30s"${auth} \\
  | jq -r '.messages[0] | .links[0], .codes[0]'

# Assert exactly one invoice was sent since the test started (HTTP 417 otherwise)
curl -fsS -X POST "${url}/api/v1/projects/${p}/assert"${auth} \\
  -H "Content-Type: application/json" \\
  -d '{"to":"billing@example.com","subject":"Invoice","since":"5m","count":1,"min_attachments":1}'

# Clean the project before a run
curl -fsS -X DELETE "${url}/api/v1/projects/${p}/messages"${auth}`,
    cli: `# The mailcove binary doubles as a test client
export MAILCOVE_URL=${url}
export MAILCOVE_PROJECT=${p}${system.auth.enabled ? '\nexport MAILCOVE_TOKEN=mc_…' : ''}

# Print the magic link sent to alice (exit code 1 on timeout)
mailcove wait --to alice@example.com --subject "Sign in" --timeout 30s --field link

# Print the one-time code
mailcove latest --to bob@example.com --field code

# Send a test message (with an attachment) to your own Mailcove
mailcove send --smtp ${window.location.hostname}:${system.smtp.port ?? 1025} --to qa@example.com --attach ./invoice.pdf`,
    playwright: `import { test, expect } from '@playwright/test'

const MAILCOVE = '${url}/api/v1/projects/${p}'

async function waitForEmail(query: Record<string, string>) {
  const params = new URLSearchParams({ timeout: '30s', ...query })
  const res = await fetch(\`\${MAILCOVE}/messages/wait?\${params}\`${authHeader})
  expect(res.ok).toBeTruthy()
  return (await res.json()).messages[0]
}

test('sign-up sends a working confirmation link', async ({ page }) => {
  const email = \`user-\${Date.now()}@example.com\`
  await page.goto('/signup')
  await page.getByLabel('Email').fill(email)
  await page.getByRole('button', { name: 'Create account' }).click()

  const message = await waitForEmail({ to: email, subject: 'Confirm' })
  await page.goto(message.links[0])          // magic link extracted by Mailcove
  await expect(page.getByText('Email confirmed')).toBeVisible()
})`,
    actions: `# .github/workflows/e2e.yml
jobs:
  e2e:
    runs-on: ubuntu-latest
    services:
      mailcove:
        image: ghcr.io/ndnci/mailcove-headless:latest
        ports: ["1025:1025", "8025:8025"]
        options: >-
          --health-cmd "mailcove healthcheck"
          --health-interval 2s --health-retries 15
    env:
      SMTP_HOST: localhost
      SMTP_PORT: 1025
      MAILCOVE_URL: http://localhost:8025
    steps:
      - uses: actions/checkout@v4
      - run: npm ci && npx playwright test`,
    webhook: `// Every matching email is POSTed to your endpoint as JSON:
// { event, project, inbox, count, messages: [{ subject, from, to, text, html,
//   headers, links, codes, attachments: [{ filename, content_type, size, content_base64 }] }] }
import crypto from 'node:crypto'

export function verifyMailcove(req, rawBody, secret) {
  const timestamp = req.headers['x-mailcove-timestamp']
  const expected = 'sha256=' + crypto.createHmac('sha256', secret).update(\`\${timestamp}.\${rawBody}\`).digest('hex')
  const given = req.headers['x-mailcove-signature'] ?? ''
  const fresh = Math.abs(Date.now() / 1000 - Number(timestamp)) < 300
  return fresh && given.length === expected.length && crypto.timingSafeEqual(Buffer.from(given), Buffer.from(expected))
}`,
  }

  return (
    <div className="mx-auto max-w-5xl space-y-6 p-4 sm:p-6">
      <PageHeader icon={<IconRobot size={20} />} title={t('automation.title')} description={t('automation.description')} />
      <div className="grid gap-4 md:grid-cols-3">
        {[
          { icon: <IconClock size={18} />, key: 'wait' },
          { icon: <IconWebhook size={18} />, key: 'webhooks' },
          { icon: <IconCode size={18} />, key: 'extract' },
        ].map((c) => (
          <div key={c.key} className="card p-4">
            <div className="mb-2 flex size-8 items-center justify-center rounded-lg bg-brand-50 text-brand-600 dark:bg-brand-950 dark:text-brand-300">{c.icon}</div>
            <h3 className="font-semibold">{t(`automation.features.${c.key}.title`)}</h3>
            <p className="mt-1 text-xs muted">{t(`automation.features.${c.key}.description`)}</p>
          </div>
        ))}
      </div>
      <Section title={t('automation.smtpTitle')} description={t('automation.smtpDescription')}>
        <SmtpSettings />
      </Section>
      <Section title={t('automation.recipesTitle')} description={t('automation.recipesDescription')}>
        <Tabs
          className="-mx-5 -mt-5 mb-4 px-3"
          value={tool}
          onChange={setTool}
          items={[
            { key: 'curl', label: 'curl', icon: <IconTerminal2 size={15} /> },
            { key: 'cli', label: t('automation.cli'), icon: <IconTerminal2 size={15} /> },
            { key: 'playwright', label: 'Playwright', icon: <IconBrandJavascript size={15} /> },
            { key: 'actions', label: 'GitHub Actions', icon: <IconBrandGithub size={15} /> },
            { key: 'webhook', label: t('automation.webhookReceiver'), icon: <IconWebhook size={15} /> },
          ]}
        />
        <Snippet code={snippets[tool]} />
        <p className="hint mt-3">{t(`automation.hints.${tool}`)}</p>
      </Section>
      <Section title={t('automation.tipsTitle')}>
        <ul className="list-disc space-y-1.5 pl-5 text-sm">
          {(['unique', 'since', 'temporary', 'header', 'tags'] as const).map((k) => (
            <li key={k}>{t(`automation.tips.${k}`)}</li>
          ))}
        </ul>
      </Section>
    </div>
  )
}
