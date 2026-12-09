import i18n from '../i18n'
import type { EmailAddress } from './types'

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return i18n.t('units.bytes', { count: bytes })
  const units = ['KB', 'MB', 'GB']
  let value = bytes / 1024
  let unit = 0
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024
    unit++
  }
  return `${new Intl.NumberFormat(i18n.language, { maximumFractionDigits: value < 10 ? 1 : 0 }).format(value)} ${units[unit]}`
}

export function formatNumber(value: number): string {
  return new Intl.NumberFormat(i18n.language).format(value)
}

/** "14:32" today, "Mon 14:32" this week, otherwise a short date. */
export function formatShortDate(iso: string): string {
  const d = new Date(iso)
  const now = new Date()
  const sameDay = d.toDateString() === now.toDateString()
  const lang = i18n.language
  if (sameDay) return d.toLocaleTimeString(lang, { hour: '2-digit', minute: '2-digit' })
  if (now.getTime() - d.getTime() < 6 * 86_400_000) return d.toLocaleString(lang, { weekday: 'short', hour: '2-digit', minute: '2-digit' })
  return d.toLocaleDateString(lang, { day: 'numeric', month: 'short', year: d.getFullYear() === now.getFullYear() ? undefined : 'numeric' })
}

export function formatDateTime(iso: string | null | undefined): string {
  if (!iso) return '—'
  return new Date(iso).toLocaleString(i18n.language, { dateStyle: 'medium', timeStyle: 'medium' })
}

export function formatRelative(iso: string): string {
  const diff = new Date(iso).getTime() - Date.now()
  const rtf = new Intl.RelativeTimeFormat(i18n.language, { numeric: 'auto' })
  const abs = Math.abs(diff)
  if (abs < 60_000) return rtf.format(Math.round(diff / 1000), 'second')
  if (abs < 3_600_000) return rtf.format(Math.round(diff / 60_000), 'minute')
  if (abs < 86_400_000) return rtf.format(Math.round(diff / 3_600_000), 'hour')
  return rtf.format(Math.round(diff / 86_400_000), 'day')
}

export function formatAddress(a: EmailAddress | null | undefined): string {
  if (!a) return ''
  return a.name ? `${a.name} <${a.address}>` : a.address
}

export function displayName(a: EmailAddress | null | undefined): string {
  if (!a) return ''
  return a.name || a.address
}

export function initials(value: string): string {
  const clean = value.replace(/[<>"]/g, '').trim()
  const parts = clean.split(/[\s@._-]+/).filter(Boolean)
  return ((parts[0]?.[0] ?? '?') + (parts[1]?.[0] ?? '')).toUpperCase()
}

/** Stable pastel color for an avatar. */
export function colorFor(value: string): string {
  let hash = 0
  for (const ch of value) hash = (hash * 31 + ch.charCodeAt(0)) | 0
  const hue = Math.abs(hash) % 360
  return `hsl(${hue} 65% 52%)`
}
