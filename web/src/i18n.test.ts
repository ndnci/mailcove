import { readdirSync, readFileSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import en from './locales/en.json'

function files(dir: string): string[] {
  return readdirSync(dir).flatMap((name: string) => {
    const path = join(dir, name)
    return statSync(path).isDirectory() ? files(path) : /\.tsx?$/.test(name) && !name.endsWith('.test.ts') ? [path] : []
  })
}

function has(key: string): boolean {
  const resolve = (k: string) => k.split('.').reduce<unknown>((node, part) => (node && typeof node === 'object' ? (node as Record<string, unknown>)[part] : undefined), en)
  return typeof resolve(key) === 'string' || typeof resolve(`${key}_other`) === 'string'
}

describe('i18n', () => {
  it('defines every static key used in the source', () => {
    const missing = new Set<string>()
    for (const file of files(import.meta.dirname)) {
      for (const match of readFileSync(file, 'utf8').matchAll(/\bt\('([^']+)'/g)) {
        if (!has(match[1])) missing.add(`${match[1]} (${file})`)
      }
    }
    expect([...missing]).toEqual([])
  })

  it('defines the enumerated keys built at runtime', () => {
    const dynamic = [
      ...['viewer', 'member', 'admin'].flatMap((r) => [`roles.${r}`, `roles.${r}Hint`]),
      ...['simple', 'advanced'].flatMap((m) => [`mode.${m}`, `mode.${m}Hint`]),
      ...['unread', 'starred', 'attachments'].map((f) => `inbox.filters.${f}`),
      ...['desktop', 'tablet', 'mobile'].map((d) => `message.devices.${d}`),
      ...['default', 'standard', 'temporary'].map((k) => `inboxes.kinds.${k}`),
      ...['pending', 'success', 'failed'].map((s) => `webhooks.statuses.${s}`),
      ...['30m', '1h', '6h', '24h', '3d', '7d', '30d'].map((d) => `durations.${d}`),
      ...[421, 450, 451, 452, 550, 552, 553, 554].map((c) => `simulation.codes.${c}`),
      ...['testing', 'capture', 'data', 'access'].map((g) => `quickActions.groups.${g}`),
      ...['tempInbox', 'sendTest', 'automation', 'webhook', 'simulate', 'smtpSettings', 'inbox', 'compare', 'import', 'export', 'clear', 'token', 'project', 'user'].flatMap((a) => [
        `quickActions.items.${a}.title`,
        `quickActions.items.${a}.description`,
      ]),
      ...['wait', 'webhooks', 'extract'].flatMap((f) => [`automation.features.${f}.title`, `automation.features.${f}.description`]),
      ...['curl', 'cli', 'playwright', 'actions', 'webhook'].map((h) => `automation.hints.${h}`),
      ...['unique', 'since', 'temporary', 'header', 'tags'].map((k) => `automation.tips.${k}`),
      ...['general', 'members', 'tokens', 'data'].map((k) => `settings.tabs.${k}`),
    ]
    expect(dynamic.filter((k) => !has(k))).toEqual([])
  })
})
