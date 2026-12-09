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

type Tree = { [key: string]: string | Tree }

function flatten(tree: Tree, prefix = ''): Map<string, string> {
  const out = new Map<string, string>()
  for (const [key, value] of Object.entries(tree)) {
    const path = prefix ? `${prefix}.${key}` : key
    if (typeof value === 'string') out.set(path, value)
    else for (const [k, v] of flatten(value, path)) out.set(k, v)
  }
  return out
}

const PLURAL = /_(zero|one|two|few|many|other)$/
const vars = (s: string) => new Set([...s.matchAll(/\{\{\s*(\w+)/g)].map((m) => m[1]))
const localeDir = join(import.meta.dirname, 'locales')
const reference = flatten(en as Tree)
const pluralBases = new Set([...reference.keys()].filter((k) => PLURAL.test(k)).map((k) => k.replace(PLURAL, '')))

describe.each(readdirSync(localeDir).filter((f) => f !== 'en.json'))('locale %s', (file) => {
  const code = file.replace(/\.json$/, '')
  const messages = flatten(JSON.parse(readFileSync(join(localeDir, file), 'utf8')) as Tree)
  const categories = new Intl.PluralRules(code).resolvedOptions().pluralCategories

  it('is registered in i18n.ts', () => {
    expect(readFileSync(join(import.meta.dirname, 'i18n.ts'), 'utf8')).toMatch(new RegExp(`^\\s*'?${code}'?: \\{ label:`, 'm'))
  })

  it('has exactly the keys of en.json, with the plural forms of the language', () => {
    const expected = new Set<string>()
    for (const key of reference.keys()) {
      const base = key.replace(PLURAL, '')
      if (pluralBases.has(base)) for (const c of categories) expected.add(`${base}_${c}`)
      else expected.add(key)
    }
    expect([...expected].filter((k) => !messages.has(k))).toEqual([])
    expect([...messages.keys()].filter((k) => !expected.has(k))).toEqual([])
  })

  it('keeps the interpolation variables and translates every message', () => {
    const problems: string[] = []
    for (const [key, value] of messages) {
      if (!value.trim()) problems.push(`${key}: empty`)
      const base = key.replace(PLURAL, '')
      const source = pluralBases.has(base) ? new Set([...reference].filter(([k]) => k.replace(PLURAL, '') === base).flatMap(([, v]) => [...vars(v)])) : vars(reference.get(key) ?? '')
      const used = vars(value)
      for (const v of used) if (!source.has(v)) problems.push(`${key}: unknown {{${v}}}`)
      // Every source variable must appear, except `count` in singular-like forms ("one message").
      const optional = pluralBases.has(base) && !key.endsWith('_other') ? new Set(['count']) : new Set<string>()
      for (const v of source) if (!used.has(v) && !optional.has(v)) problems.push(`${key}: missing {{${v}}}`)
    }
    expect(problems).toEqual([])
  })
})
