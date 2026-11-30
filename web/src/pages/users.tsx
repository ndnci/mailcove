import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { IconUserPlus, IconUsers } from '@tabler/icons-react'
import { api } from '../lib/api'
import { useApp } from '../lib/app'
import { invalidate, useQuery } from '../lib/query'
import { formatDateTime } from '../lib/format'
import type { User } from '../lib/types'
import { Avatar, Field, PageHeader, PageLoader } from '../components/ui/basic'
import { Modal } from '../components/ui/modal'
import { Menu, MenuItem } from '../components/ui/menu'
import { useFeedback } from '../components/ui/feedback'
import { CreateUserModal } from '../components/forms/forms'
import { NotFoundPage } from './not-found'

export function UsersPage() {
  const { t } = useTranslation()
  const { me, system } = useApp()
  const { confirm, toast, error } = useFeedback()
  const users = useQuery<User[]>(me?.instance_admin && system.auth.enabled ? '/users' : null)
  const [create, setCreate] = useState(false)
  const [resetting, setResetting] = useState<User | null>(null)
  const [newPassword, setNewPassword] = useState('')
  if (!me?.instance_admin || !system.auth.enabled) return <NotFoundPage />

  const update = async (u: User, body: Record<string, unknown>, done: string) => {
    try {
      await api(`/users/${u.id}`, { method: 'PATCH', body })
      invalidate('/users')
      toast(done)
    } catch (e) {
      error(e)
    }
  }
  const resetPassword = (u: User) => {
    setNewPassword('')
    setResetting(u)
  }
  const submitPassword = async (e: Event) => {
    e.preventDefault()
    if (!resetting) return
    await update(resetting, { password: newPassword }, t('users.passwordReset'))
    setResetting(null)
  }
  const remove = async (u: User) => {
    if (!(await confirm({ title: t('users.deleteTitle'), message: t('users.deleteMessage', { email: u.email }), danger: true, confirmLabel: t('common.delete') }))) return
    try {
      await api(`/users/${u.id}`, { method: 'DELETE' })
      invalidate('/users')
    } catch (e) {
      error(e)
    }
  }

  return (
    <div className="mx-auto max-w-6xl p-4 sm:p-6">
      <PageHeader
        icon={<IconUsers size={20} />}
        title={t('users.title')}
        description={t('users.description')}
        actions={
          <button type="button" className="btn btn-primary" onClick={() => setCreate(true)}>
            <IconUserPlus size={16} /> {t('users.new')}
          </button>
        }
      />
      {!users.data ? (
        <PageLoader />
      ) : (
        <div className="card overflow-x-auto">
          <table className="table">
            <thead>
              <tr>
                <th>{t('users.user')}</th>
                <th>{t('users.role')}</th>
                <th>{t('users.signIn')}</th>
                <th>{t('users.lastLogin')}</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {users.data.map((u) => (
                <tr key={u.id} className={u.disabled ? 'opacity-60' : undefined}>
                  <td>
                    <div className="flex items-center gap-3">
                      <Avatar value={u.name || u.email} size={30} />
                      <div>
                        <p className="font-medium">{u.name || u.email}</p>
                        {u.name && <p className="text-xs muted">{u.email}</p>}
                      </div>
                    </div>
                  </td>
                  <td>
                    <span className={u.role === 'admin' ? 'badge badge-brand' : 'badge badge-gray'}>{u.role === 'admin' ? t('users.roleAdmin') : t('users.roleMember')}</span>
                    {u.disabled && <span className="ml-1 badge badge-red">{t('users.disabled')}</span>}
                  </td>
                  <td className="text-xs">{[u.has_password && t('users.password'), u.sso && 'SSO'].filter(Boolean).join(' · ') || '—'}</td>
                  <td className="text-xs">{formatDateTime(u.last_login_at)}</td>
                  <td className="text-right">
                    <Menu label={t('common.actions')} trigger={<span className="btn btn-sm btn-ghost">{t('common.actions')}</span>}>
                      <MenuItem onClick={() => update(u, { role: u.role === 'admin' ? 'member' : 'admin' }, t('users.updated'))}>{u.role === 'admin' ? t('users.makeMember') : t('users.makeAdmin')}</MenuItem>
                      <MenuItem onClick={() => update(u, { disabled: !u.disabled }, t('users.updated'))}>{u.disabled ? t('users.enable') : t('users.disable')}</MenuItem>
                      <MenuItem onClick={() => resetPassword(u)}>{t('users.resetPassword')}</MenuItem>
                      {u.id !== me.user?.id && (
                        <MenuItem danger onClick={() => remove(u)}>
                          {t('common.delete')}
                        </MenuItem>
                      )}
                    </Menu>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      <CreateUserModal open={create} onClose={() => setCreate(false)} />
      <Modal
        open={resetting !== null}
        onClose={() => setResetting(null)}
        size="sm"
        title={t('users.resetPassword')}
        footer={
          <button type="submit" form="reset-password" className="btn btn-primary">
            {t('common.save')}
          </button>
        }
      >
        <form id="reset-password" onSubmit={submitPassword}>
          <Field label={t('users.newPasswordPrompt', { email: resetting?.email ?? '' })}>
            <input type="password" className="input" value={newPassword} onInput={(e) => setNewPassword(e.currentTarget.value)} minLength={10} autoComplete="new-password" required autoFocus />
          </Field>
        </form>
      </Modal>
    </div>
  )
}
