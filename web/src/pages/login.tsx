import { useState, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { Redirect } from 'wouter-preact'
import { IconLock, IconLogin } from '@tabler/icons-react'
import { api } from '../lib/api'
import { useApp } from '../lib/app'
import { ErrorNote, Field, Wordmark } from '../components/ui/basic'
import { useErrorMessage } from '../components/ui/feedback'

export function AuthLayout({ title, subtitle, children }: { title: string; subtitle?: string; children: ReactNode }) {
  return (
    <div className="flex min-h-dvh items-center justify-center bg-gradient-to-br from-brand-50 via-white to-sky-50 p-4 dark:from-zinc-950 dark:via-zinc-950 dark:to-brand-950/40">
      <div className="w-full max-w-sm">
        <div className="mb-6 flex justify-center">
          <Wordmark />
        </div>
        <div className="card p-6 shadow-xl shadow-brand-900/5">
          <h1 className="text-lg font-semibold">{title}</h1>
          {subtitle && <p className="mt-1 text-sm muted">{subtitle}</p>}
          <div className="mt-5">{children}</div>
        </div>
      </div>
    </div>
  )
}

export function LoginPage() {
  const { t } = useTranslation()
  const { system } = useApp()
  const message = useErrorMessage()
  const params = new URLSearchParams(window.location.search)
  const next = params.get('next')
  const target = next && next.startsWith('/') && !next.startsWith('//') ? next : '/'
  const oidcError = params.get('error')
  const [email, setEmail] = useState('')
  const [password, setPassword] = useState('')
  const [error, setError] = useState<string | null>(oidcError ? t(`errors.${oidcError}`, { defaultValue: t('errors.unknown') }) : null)
  const [busy, setBusy] = useState(false)

  if (!system.auth.enabled) return <Redirect to="/" />
  if (system.auth.needs_setup) return <Redirect to="/setup" />

  const submit = async (e: Event) => {
    e.preventDefault()
    setBusy(true)
    setError(null)
    try {
      await api('/auth/login', { method: 'POST', body: { email, password } })
      window.location.href = target
    } catch (err) {
      setError(message(err))
      setBusy(false)
    }
  }
  return (
    <AuthLayout title={t('auth.loginTitle')} subtitle={t('auth.loginSubtitle')}>
      <div className="space-y-4">
        {error && <ErrorNote message={error} />}
        {system.auth.oidc && (
          <a className="btn btn-default w-full" href={`/api/v1/auth/oidc/login?redirect=${encodeURIComponent(target)}`}>
            <IconLock size={16} /> {t('auth.sso', { provider: system.auth.oidc.display_name })}
          </a>
        )}
        {system.auth.oidc && system.auth.password_login && (
          <div className="flex items-center gap-3 text-xs muted">
            <span className="h-px flex-1 bg-zinc-200 dark:bg-zinc-800" />
            {t('auth.or')}
            <span className="h-px flex-1 bg-zinc-200 dark:bg-zinc-800" />
          </div>
        )}
        {system.auth.password_login && (
          <form onSubmit={submit} className="space-y-4">
            <Field label={t('auth.email')} htmlFor="email">
              <input id="email" type="email" className="input" value={email} onInput={(e) => setEmail(e.currentTarget.value)} autoComplete="username" required autoFocus />
            </Field>
            <Field label={t('auth.password')} htmlFor="password">
              <input id="password" type="password" className="input" value={password} onInput={(e) => setPassword(e.currentTarget.value)} autoComplete="current-password" required />
            </Field>
            <button type="submit" className="btn btn-primary w-full" disabled={busy}>
              <IconLogin size={16} /> {t('auth.signIn')}
            </button>
          </form>
        )}
      </div>
    </AuthLayout>
  )
}
