import { useState, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { IconCheck, IconCopy, IconLoader2 } from '@tabler/icons-react'
import { colorFor, initials } from '../../lib/format'

export function cx(...classes: (string | false | null | undefined)[]): string {
  return classes.filter(Boolean).join(' ')
}

export function Spinner({ size = 18, className }: { size?: number; className?: string }) {
  return <IconLoader2 size={size} className={cx('animate-spin text-brand-600', className)} aria-hidden="true" />
}

export function PageLoader() {
  const { t } = useTranslation()
  return (
    <div className="flex h-full min-h-40 items-center justify-center gap-2 muted" role="status">
      <Spinner /> {t('common.loading')}
    </div>
  )
}

export function Logo({ size = 28 }: { size?: number }) {
  return <img src="/logo.png" width={size} height={size} alt="" aria-hidden="true" />
}

export function Wordmark() {
  return (
    <span className="flex items-center gap-2 text-[17px] font-bold tracking-tight">
      <Logo />
      <span>
        Mail<span className="text-brand-600 dark:text-brand-400">cove</span>
      </span>
    </span>
  )
}

export function Avatar({ value, size = 32 }: { value: string; size?: number }) {
  return (
    <span
      className="inline-flex shrink-0 items-center justify-center rounded-full font-semibold text-white"
      style={{ width: size, height: size, background: colorFor(value), fontSize: size * 0.38 }}
      aria-hidden="true"
    >
      {initials(value)}
    </span>
  )
}

export function EmptyState({ icon, title, description, action }: { icon?: ReactNode; title: string; description?: ReactNode; action?: ReactNode }) {
  return (
    <div className="flex flex-col items-center justify-center px-6 py-14 text-center">
      {icon && <div className="mb-3 flex size-12 items-center justify-center rounded-2xl bg-brand-50 text-brand-600 dark:bg-brand-950 dark:text-brand-300">{icon}</div>}
      <h3 className="text-base font-semibold">{title}</h3>
      {description && <div className="mt-1 max-w-md muted">{description}</div>}
      {action && <div className="mt-4">{action}</div>}
    </div>
  )
}

export function CopyButton({ value, label, className }: { value: string; label?: string; className?: string }) {
  const { t } = useTranslation()
  const [copied, setCopied] = useState(false)
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(value)
    } catch {
      const area = document.createElement('textarea')
      area.value = value
      document.body.appendChild(area)
      area.select()
      document.execCommand('copy')
      area.remove()
    }
    setCopied(true)
    setTimeout(() => setCopied(false), 1500)
  }
  return (
    <button type="button" className={cx('btn btn-sm btn-ghost', !label && 'btn-icon', className)} onClick={copy} title={t('common.copy')} aria-label={label ?? t('common.copy')}>
      {copied ? <IconCheck size={14} className="text-emerald-600" /> : <IconCopy size={14} />}
      {label && <span>{copied ? t('common.copied') : label}</span>}
    </button>
  )
}

/** Monospace value with a copy button. */
export function CopyField({ value, secret }: { value: string; secret?: boolean }) {
  const [shown, setShown] = useState(!secret)
  const { t } = useTranslation()
  return (
    <div className="flex items-center gap-1 rounded-lg border border-zinc-200 bg-zinc-50 py-0.5 pe-0.5 ps-3 dark:border-zinc-700 dark:bg-zinc-800/60">
      <code className="min-w-0 flex-1 truncate font-mono text-xs">{shown ? value : '•'.repeat(Math.min(value.length, 24))}</code>
      {secret && (
        <button type="button" className="btn btn-sm btn-ghost" onClick={() => setShown(!shown)}>
          {shown ? t('common.hide') : t('common.show')}
        </button>
      )}
      <CopyButton value={value} />
    </div>
  )
}

export function Field({ label, hint, error, children, htmlFor }: { label: string; hint?: ReactNode; error?: string; children: ReactNode; htmlFor?: string }) {
  return (
    <div>
      <label className="label" htmlFor={htmlFor}>
        {label}
      </label>
      {children}
      {error ? <p className="mt-1 text-xs text-red-600">{error}</p> : hint ? <p className="hint">{hint}</p> : null}
    </div>
  )
}

export function Switch({ checked, onChange, label, description, disabled }: { checked: boolean; onChange: (v: boolean) => void; label: string; description?: string; disabled?: boolean }) {
  return (
    <label className={cx('flex cursor-pointer items-start gap-3', disabled && 'cursor-not-allowed opacity-60')}>
      <button
        type="button"
        role="switch"
        aria-checked={checked}
        disabled={disabled}
        onClick={() => onChange(!checked)}
        className={cx('relative mt-0.5 inline-flex h-5 w-9 shrink-0 rounded-full transition', checked ? 'bg-brand-600' : 'bg-zinc-300 dark:bg-zinc-700')}
      >
        <span className={cx('absolute top-0.5 size-4 rounded-full bg-white shadow transition', checked ? 'start-[18px]' : 'start-0.5')} />
      </button>
      <span>
        <span className="block text-sm font-medium">{label}</span>
        {description && <span className="block text-xs muted">{description}</span>}
      </span>
    </label>
  )
}

export interface TabItem<K extends string> {
  key: K
  label: string
  icon?: ReactNode
  badge?: number | string
}

export function Tabs<K extends string>({ items, value, onChange, className }: { items: TabItem<K>[]; value: K; onChange: (k: K) => void; className?: string }) {
  return (
    <div role="tablist" className={cx('no-scrollbar flex gap-1 overflow-x-auto border-b divider', className)}>
      {items.map((item) => (
        <button
          key={item.key}
          role="tab"
          type="button"
          aria-selected={value === item.key}
          onClick={() => onChange(item.key)}
          className={cx(
            '-mb-px flex shrink-0 cursor-pointer items-center gap-1.5 border-b-2 px-3 py-2 text-sm font-medium transition',
            value === item.key ? 'border-brand-600 text-brand-700 dark:text-brand-300' : 'border-transparent muted hover:text-zinc-900 dark:hover:text-zinc-100',
          )}
        >
          {item.icon}
          {item.label}
          {item.badge !== undefined && item.badge !== 0 && <span className="badge badge-gray">{item.badge}</span>}
        </button>
      ))}
    </div>
  )
}

export function Section({ title, description, actions, children }: { title: string; description?: ReactNode; actions?: ReactNode; children: ReactNode }) {
  return (
    <section className="card">
      <header className="flex flex-wrap items-start justify-between gap-3 border-b px-5 py-4 divider">
        <div>
          <h2 className="font-semibold">{title}</h2>
          {description && <p className="mt-0.5 text-xs muted">{description}</p>}
        </div>
        {actions && <div className="flex items-center gap-2">{actions}</div>}
      </header>
      <div className="p-5">{children}</div>
    </section>
  )
}

export function PageHeader({ title, description, actions, icon }: { title: string; description?: ReactNode; actions?: ReactNode; icon?: ReactNode }) {
  return (
    <div className="mb-6 flex flex-wrap items-start justify-between gap-4">
      <div className="flex items-start gap-3">
        {icon && <div className="flex size-10 items-center justify-center rounded-xl bg-brand-50 text-brand-600 dark:bg-brand-950 dark:text-brand-300">{icon}</div>}
        <div>
          <h1 className="text-xl font-semibold tracking-tight">{title}</h1>
          {description && <p className="mt-0.5 muted">{description}</p>}
        </div>
      </div>
      {actions && <div className="flex flex-wrap items-center gap-2">{actions}</div>}
    </div>
  )
}

export function ErrorNote({ message }: { message: string }) {
  return <div className="rounded-lg border border-red-200 bg-red-50 px-3 py-2 text-sm text-red-700 dark:border-red-900 dark:bg-red-950/50 dark:text-red-300">{message}</div>
}

export function InfoNote({ children, tone = 'brand' }: { children: ReactNode; tone?: 'brand' | 'amber' }) {
  return (
    <div
      className={cx(
        'rounded-lg border px-3 py-2 text-sm',
        tone === 'brand' ? 'border-brand-200 bg-brand-50 text-brand-800 dark:border-brand-900 dark:bg-brand-950/50 dark:text-brand-200' : 'border-amber-200 bg-amber-50 text-amber-800 dark:border-amber-900 dark:bg-amber-950/40 dark:text-amber-200',
      )}
    >
      {children}
    </div>
  )
}
