import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Redirect } from 'wouter-preact'
import { api } from '../lib/api'
import { useApp } from '../lib/app'
import { ErrorNote, Field } from '../components/ui/basic'
import { useErrorMessage } from '../components/ui/feedback'
import { AuthLayout } from './login'

/** First run on a server with authentication: create the first admin. */
export function SetupPage() {
  const { t } = useTranslation()
  const { system } = useApp()
  const message = useErrorMessage()
  const [email, setEmail] = useState('')
  const [name, setName] = useState('')
  const [password, setPassword] = useState('')
  const [confirm, setConfirm] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  if (!system.auth.enabled || !system.auth.needs_setup) return <Redirect to="/" />
  const submit = async (e: Event) => {
    e.preventDefault()
    if (password !== confirm) {
      setError(t('auth.passwordMismatch'))
      return
    }
    setBusy(true)
    setError(null)
    try {
      await api('/auth/setup', { method: 'POST', body: { email, name, password } })
      window.location.href = '/'
    } catch (err) {
      setError(message(err))
      setBusy(false)
    }
  }
  return (
    <AuthLayout title={t('auth.setupTitle')} subtitle={t('auth.setupSubtitle')}>
      <form onSubmit={submit} className="space-y-4">
        {error && <ErrorNote message={error} />}
        <Field label={t('auth.name')}>
          <input className="input" value={name} onInput={(e) => setName(e.currentTarget.value)} autoComplete="name" />
        </Field>
        <Field label={t('auth.email')}>
          <input type="email" className="input" value={email} onInput={(e) => setEmail(e.currentTarget.value)} autoComplete="username" required autoFocus />
        </Field>
        <Field label={t('auth.password')} hint={t('auth.passwordHint')}>
          <input type="password" className="input" value={password} onInput={(e) => setPassword(e.currentTarget.value)} minLength={10} autoComplete="new-password" required />
        </Field>
        <Field label={t('auth.confirmPassword')}>
          <input type="password" className="input" value={confirm} onInput={(e) => setConfirm(e.currentTarget.value)} minLength={10} autoComplete="new-password" required />
        </Field>
        <button type="submit" className="btn btn-primary w-full" disabled={busy}>
          {t('auth.createAdmin')}
        </button>
      </form>
    </AuthLayout>
  )
}
