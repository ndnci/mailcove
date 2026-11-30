import i18n from 'i18next'
import { initReactI18next } from 'react-i18next'
import en from './locales/en.json'

/**
 * Registered locales. Adding a language = adding `locales/<code>.json` and one entry here.
 * Messages use i18next interpolation (`{{name}}`) and plural suffixes (`_one` / `_other`).
 */
export const LOCALES = { en: { label: 'English', messages: en } } as const
export type Locale = keyof typeof LOCALES

const STORAGE_KEY = 'mailcove.locale'

function detect(): Locale {
  const saved = localStorage.getItem(STORAGE_KEY)
  if (saved && saved in LOCALES) return saved as Locale
  const browser = navigator.language.split('-')[0]
  return (browser in LOCALES ? browser : 'en') as Locale
}

void i18n.use(initReactI18next).init({
  resources: Object.fromEntries(Object.entries(LOCALES).map(([code, l]) => [code, { translation: l.messages }])),
  lng: detect(),
  fallbackLng: 'en',
  interpolation: { escapeValue: false },
  returnNull: false,
})

export function setLocale(locale: Locale) {
  localStorage.setItem(STORAGE_KEY, locale)
  void i18n.changeLanguage(locale)
  document.documentElement.lang = locale
}

export default i18n
