import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { IconPlus, IconUser } from '@tabler/icons-react'
import { api } from '../lib/api'
import { useApp } from '../lib/app'
import { invalidate, useQuery } from '../lib/query'
import type { Token } from '../lib/types'
import { ErrorNote, Field, PageHeader, PageLoader, Section } from '../components/ui/basic'
import { useErrorMessage, useFeedback } from '../components/ui/feedback'
import { CreateTokenModal } from '../components/forms/forms'
import { TokenTable } from './project-settings'
import { NotFoundPage } from './not-found'

export function AccountPage() {
  const { t } = useTranslation()
  const { me, refreshMe, mode, setMode } = useApp()
  const { toast, confirm, error: showError } = useFeedback()
  const message = useErrorMessage()
  const tokens = useQuery<Token[]>(me?.user ? '/tokens' : null)
  const [name, setName] = useState(me?.user?.name ?? '')
  const [current, setCurrent] = useState('')
  const [next, setNext] = useState('')
  const [pwError, setPwError] = useState<string | null>(null)
  const [create, setCreate] = useState(false)
  if (!me?.user) return <NotFoundPage />

  const saveProfile = async (e: Event) => {
    e.preventDefault()
    try {
      await api('/auth/me', { method: 'PATCH', body: { name } })
      await refreshMe()
      toast(t('account.saved'))
    } catch (err) {
      showError(err)
    }
  }
  const changePassword = async (e: Event) => {
    e.preventDefault()
    setPwError(null)
    try {
      await api('/auth/password', { method: 'POST', body: { current_password: current, new_password: next } })
      setCurrent('')
      setNext('')
      toast(t('account.passwordChanged'))
    } catch (err) {
      setPwError(message(err))
    }
  }
  const revoke = async (tok: Token) => {
    if (!(await confirm({ title: t('tokens.revokeTitle'), message: t('tokens.revokeMessage', { name: tok.name }), danger: true, confirmLabel: t('tokens.revoke') }))) return
    await api(`/tokens/${tok.id}`, { method: 'DELETE' }).catch(showError)
    invalidate('/tokens')
  }

  return (
    <div className="mx-auto max-w-4xl space-y-6 p-4 sm:p-6">
      <PageHeader icon={<IconUser size={20} />} title={t('account.title')} description={me.email} />
      <Section title={t('account.profile')}>
        <form onSubmit={saveProfile} className="flex flex-wrap items-end gap-3">
          <div className="min-w-60 flex-1">
            <Field label={t('account.name')}>
              <input className="input" value={name} onInput={(e) => setName(e.currentTarget.value)} />
            </Field>
          </div>
          <button type="submit" className="btn btn-primary">
            {t('common.save')}
          </button>
        </form>
        <div className="mt-5">
          <p className="label">{t('mode.label')}</p>
          <div className="flex gap-2">
            {(['simple', 'advanced'] as const).map((m) => (
              <button key={m} type="button" className={`btn ${mode === m ? 'btn-light' : 'btn-default'}`} onClick={() => setMode(m)} aria-pressed={mode === m}>
                {t(`mode.${m}`)}
              </button>
            ))}
          </div>
          <p className="hint">{t(`mode.${mode}Hint`)}</p>
        </div>
      </Section>
      {me.user.has_password && (
        <Section title={t('account.password')}>
          <form onSubmit={changePassword} className="grid gap-4 sm:grid-cols-2">
            {pwError && (
              <div className="sm:col-span-2">
                <ErrorNote message={pwError} />
              </div>
            )}
            <Field label={t('account.currentPassword')}>
              <input type="password" className="input" value={current} onInput={(e) => setCurrent(e.currentTarget.value)} autoComplete="current-password" required />
            </Field>
            <Field label={t('account.newPassword')} hint={t('auth.passwordHint')}>
              <input type="password" className="input" value={next} onInput={(e) => setNext(e.currentTarget.value)} autoComplete="new-password" minLength={10} required />
            </Field>
            <div>
              <button type="submit" className="btn btn-primary">
                {t('account.changePassword')}
              </button>
            </div>
          </form>
        </Section>
      )}
      <Section
        title={t('account.tokens')}
        description={t('account.tokensDescription')}
        actions={
          me.kind === 'session' && (
            <button type="button" className="btn btn-primary btn-sm" onClick={() => setCreate(true)}>
              <IconPlus size={14} /> {t('tokens.new')}
            </button>
          )
        }
      >
        {tokens.data ? <TokenTable tokens={tokens.data} onRevoke={revoke} /> : <PageLoader />}
      </Section>
      <CreateTokenModal open={create} onClose={() => setCreate(false)} personal />
    </div>
  )
}
