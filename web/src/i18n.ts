// Language names, each written in its own language. cspell:ignore Bahasa Español Français Italiano Nederlands Polski Português Tiếng Türkçe Việt Русский Українська العربية हिन्दी
import i18n from 'i18next'
import { initReactI18next } from 'react-i18next'
import en from './locales/en.json'

/**
 * Registered locales with their native name and writing direction. Adding a language = adding
 * `locales/<code>.json` and one entry here. English is bundled (it is the fallback); every other
 * locale is a separate chunk downloaded only when selected.
 * Messages use i18next interpolation (`{{name}}`) and the plural suffixes of each language
 * (`_zero`, `_one`, `_two`, `_few`, `_many`, `_other`, as `Intl.PluralRules` defines them).
 */
export const LOCALES = {
  en: { label: 'English', dir: 'ltr' },
  ar: { label: 'العربية', dir: 'rtl' },
  de: { label: 'Deutsch', dir: 'ltr' },
  es: { label: 'Español', dir: 'ltr' },
  fr: { label: 'Français', dir: 'ltr' },
  hi: { label: 'हिन्दी', dir: 'ltr' },
  id: { label: 'Bahasa Indonesia', dir: 'ltr' },
  it: { label: 'Italiano', dir: 'ltr' },
  ja: { label: '日本語', dir: 'ltr' },
  ko: { label: '한국어', dir: 'ltr' },
  nl: { label: 'Nederlands', dir: 'ltr' },
  pl: { label: 'Polski', dir: 'ltr' },
  'pt-BR': { label: 'Português (Brasil)', dir: 'ltr' },
  ru: { label: 'Русский', dir: 'ltr' },
  tr: { label: 'Türkçe', dir: 'ltr' },
  uk: { label: 'Українська', dir: 'ltr' },
  vi: { label: 'Tiếng Việt', dir: 'ltr' },
  'zh-CN': { label: '简体中文', dir: 'ltr' },
} as const satisfies Record<string, { label: string; dir: 'ltr' | 'rtl' }>
export type Locale = keyof typeof LOCALES

const STORAGE_KEY = 'mailcove.locale'
const CODES = Object.keys(LOCALES) as Locale[]
const loaders = import.meta.glob<{ default: Record<string, unknown> }>(['./locales/*.json', '!./locales/en.json'])

/** Best supported locale for a BCP 47 tag: exact match (`pt-BR`), then same language (`pt-PT` → `pt-BR`). */
export function matchLocale(tag: string | null | undefined): Locale | null {
  if (!tag) return null
  const lower = tag.toLowerCase()
  const exact = CODES.find((c) => c.toLowerCase() === lower)
  if (exact) return exact
  const base = lower.split('-')[0]
  return CODES.find((c) => c.toLowerCase().split('-')[0] === base) ?? null
}

function detect(): Locale {
  const saved = matchLocale(localStorage.getItem(STORAGE_KEY))
  if (saved) return saved
  for (const tag of navigator.languages ?? [navigator.language]) {
    const match = matchLocale(tag)
    if (match) return match
  }
  return 'en'
}

async function load(locale: Locale) {
  if (i18n.hasResourceBundle(locale, 'translation')) return
  const loader = loaders[`./locales/${locale}.json`]
  if (loader) i18n.addResourceBundle(locale, 'translation', (await loader()).default)
}

function applyDocument(locale: Locale) {
  document.documentElement.lang = locale
  document.documentElement.dir = LOCALES[locale].dir
}

const initial = detect()

void i18n.use(initReactI18next).init({
  resources: { en: { translation: en } },
  partialBundledLanguages: true,
  lng: 'en',
  fallbackLng: 'en',
  load: 'currentOnly',
  interpolation: { escapeValue: false },
  returnNull: false,
})

/** Resolves once the detected locale is loaded and active; the app renders after it. */
export const ready: Promise<void> = load(initial)
  .then(() => i18n.changeLanguage(initial))
  .then(() => applyDocument(initial))
  .catch(() => applyDocument('en'))

export async function setLocale(locale: Locale) {
  localStorage.setItem(STORAGE_KEY, locale)
  await load(locale)
  await i18n.changeLanguage(locale)
  applyDocument(locale)
}

/** The active registered locale (for `Intl` formatting and the language menu). */
export function currentLocale(): Locale {
  return matchLocale(i18n.language) ?? 'en'
}

export default i18n
