import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useLocation } from 'wouter-preact'
import { IconAdjustmentsHorizontal, IconDownload, IconKey, IconPlus, IconTrash, IconUpload, IconUsers } from '@tabler/icons-react'
import { api, API_BASE } from '../lib/api'
import { hasRole, useApp } from '../lib/app'
import { useCurrentProject } from '../lib/project'
import { invalidate, useQuery } from '../lib/query'
import { formatDateTime } from '../lib/format'
import type { Member, Project, ProjectRole, Token, User } from '../lib/types'
import { ErrorNote, Field, PageHeader, PageLoader, Section, Tabs } from '../components/ui/basic'
import { useErrorMessage, useFeedback } from '../components/ui/feedback'
import { CreateTokenModal, ImportModal } from '../components/forms/forms'
import { NotFoundPage } from './not-found'

type Tab = 'general' | 'members' | 'tokens' | 'data'

export function ProjectSettingsPage() {
  const { t } = useTranslation()
  const project = useCurrentProject()
  const [tab, setTab] = useState<Tab>('general')
  if (!project) return <NotFoundPage />
  const admin = hasRole(project, 'admin')
  const tabs = [
    { key: 'general' as Tab, label: t('settings.tabs.general'), icon: <IconAdjustmentsHorizontal size={15} /> },
    { key: 'members' as Tab, label: t('settings.tabs.members'), icon: <IconUsers size={15} /> },
    ...(admin ? [{ key: 'tokens' as Tab, label: t('settings.tabs.tokens'), icon: <IconKey size={15} /> }] : []),
    { key: 'data' as Tab, label: t('settings.tabs.data'), icon: <IconDownload size={15} /> },
  ]
  return (
    <div className="mx-auto max-w-4xl p-4 sm:p-6">
      <PageHeader icon={<IconAdjustmentsHorizontal size={20} />} title={t('settings.title')} description={project.name} />
      <Tabs items={tabs} value={tab} onChange={setTab} className="mb-6" />
      {tab === 'general' && <General project={project} />}
      {tab === 'members' && <Members project={project} />}
      {tab === 'tokens' && admin && <ProjectTokens project={project} />}
      {tab === 'data' && <DataTab project={project} />}
    </div>
  )
}

function General({ project }: { project: Project }) {
  const { t } = useTranslation()
  const { me, refreshMe } = useApp()
  const { toast, confirm, error: showError } = useFeedback()
  const message = useErrorMessage()
  const [, navigate] = useLocation()
  const admin = hasRole(project, 'admin')
  const [form, setForm] = useState({ name: project.name, slug: project.slug, description: project.description, color: project.color, retention: project.retention_hours?.toString() ?? '', max: project.max_messages?.toString() ?? '' })
  const [error, setError] = useState<string | null>(null)
  useEffect(() => setError(null), [form])
  const save = async (e: Event) => {
    e.preventDefault()
    try {
      const updated = await api<Project>(`/projects/${project.id}`, {
        method: 'PATCH',
        body: {
          name: form.name,
          slug: form.slug,
          description: form.description,
          color: form.color,
          retention_hours: form.retention === '' ? null : Number(form.retention),
          max_messages: form.max === '' ? null : Number(form.max),
        },
      })
      await refreshMe()
      toast(t('settings.saved'))
      if (updated.slug !== project.slug) navigate(`/p/${updated.slug}/settings`, { replace: true })
    } catch (err) {
      setError(message(err))
    }
  }
  const remove = async () => {
    if (!(await confirm({ title: t('settings.deleteTitle'), message: t('settings.deleteMessage', { name: project.name }), danger: true, confirmLabel: t('common.delete') }))) return
    try {
      await api(`/projects/${project.id}`, { method: 'DELETE' })
      await refreshMe()
      navigate('/')
    } catch (e) {
      showError(e)
    }
  }
  const set = (k: keyof typeof form) => (e: Event) => setForm({ ...form, [k]: (e.currentTarget as HTMLInputElement).value })
  return (
    <div className="space-y-6">
      <Section title={t('settings.generalTitle')}>
        <form onSubmit={save} className="space-y-4">
          {error && <ErrorNote message={error} />}
          <fieldset disabled={!admin} className="grid gap-4 sm:grid-cols-2">
            <Field label={t('projects.name')}>
              <input className="input" value={form.name} onInput={set('name')} required />
            </Field>
            <Field label={t('projects.slug')} hint={t('projects.slugHint')}>
              <input className="input font-mono" value={form.slug} onInput={set('slug')} pattern="[a-z0-9-]+" required />
            </Field>
            <div className="sm:col-span-2">
              <Field label={t('projects.description')}>
                <textarea className="input" rows={2} value={form.description} onInput={set('description')} />
              </Field>
            </div>
            <Field label={t('projects.color')}>
              <input type="color" className="h-9 w-16 cursor-pointer rounded-lg border divider" value={form.color} onInput={set('color')} />
            </Field>
            <div />
            <Field label={t('settings.retention')} hint={t('settings.retentionHint')}>
              <input type="number" min={0} className="input" value={form.retention} onInput={set('retention')} placeholder={t('settings.instanceDefault')} />
            </Field>
            <Field label={t('settings.maxMessages')} hint={t('settings.maxMessagesHint')}>
              <input type="number" min={0} className="input" value={form.max} onInput={set('max')} placeholder={t('settings.instanceDefault')} />
            </Field>
          </fieldset>
          {admin && (
            <button type="submit" className="btn btn-primary">
              {t('common.save')}
            </button>
          )}
        </form>
      </Section>
      {me?.instance_admin && (
        <Section title={t('settings.dangerTitle')} description={t('settings.dangerDescription')}>
          <button type="button" className="btn btn-danger" onClick={remove}>
            <IconTrash size={16} /> {t('settings.deleteProject')}
          </button>
        </Section>
      )}
    </div>
  )
}

function Members({ project }: { project: Project }) {
  const { t } = useTranslation()
  const { me, system } = useApp()
  const { error } = useFeedback()
  const admin = hasRole(project, 'admin')
  const members = useQuery<Member[]>(`/projects/${project.id}/members`)
  const users = useQuery<User[]>(admin && me?.instance_admin && system.auth.enabled ? '/users' : null)
  const [email, setEmail] = useState('')
  const [role, setRole] = useState<ProjectRole>('member')
  if (!system.auth.enabled) return <Section title={t('settings.membersTitle')}><p className="muted">{t('settings.membersLocal')}</p></Section>
  const add = async (e: Event) => {
    e.preventDefault()
    try {
      await api(`/projects/${project.id}/members/${encodeURIComponent(email)}`, { method: 'PUT', body: { role } })
      setEmail('')
      invalidate(`/projects/${project.id}/members`)
    } catch (err) {
      error(err)
    }
  }
  const change = async (userId: string, r: ProjectRole) => {
    await api(`/projects/${project.id}/members/${userId}`, { method: 'PUT', body: { role: r } }).catch(error)
    invalidate(`/projects/${project.id}/members`)
  }
  const remove = async (userId: string) => {
    await api(`/projects/${project.id}/members/${userId}`, { method: 'DELETE' }).catch(error)
    invalidate(`/projects/${project.id}/members`)
  }
  return (
    <Section title={t('settings.membersTitle')} description={t('settings.membersDescription')}>
      {admin && (
        <form onSubmit={add} className="mb-4 flex flex-wrap gap-2">
          <input className="input min-w-48 flex-1" type="email" list="mc-users" value={email} onInput={(e) => setEmail(e.currentTarget.value)} placeholder={t('settings.memberEmail')} required />
          <datalist id="mc-users">{users.data?.map((u) => <option key={u.id} value={u.email} />)}</datalist>
          <select className="input w-36" value={role} onChange={(e) => setRole(e.currentTarget.value as ProjectRole)}>
            {(['viewer', 'member', 'admin'] as const).map((r) => (
              <option key={r} value={r}>
                {t(`roles.${r}`)}
              </option>
            ))}
          </select>
          <button type="submit" className="btn btn-primary">
            <IconPlus size={16} /> {t('settings.addMember')}
          </button>
        </form>
      )}
      {!members.data ? (
        <PageLoader />
      ) : members.data.length === 0 ? (
        <p className="muted">{t('settings.noMembers')}</p>
      ) : (
        <table className="table">
          <tbody>
            {members.data.map((m) => (
              <tr key={m.user_id}>
                <td>
                  <p className="font-medium">{m.name || m.email}</p>
                  {m.name && <p className="text-xs muted">{m.email}</p>}
                </td>
                <td className="w-40">
                  {admin ? (
                    <select className="input h-8" value={m.role} onChange={(e) => change(m.user_id, e.currentTarget.value as ProjectRole)}>
                      {(['viewer', 'member', 'admin'] as const).map((r) => (
                        <option key={r} value={r}>
                          {t(`roles.${r}`)}
                        </option>
                      ))}
                    </select>
                  ) : (
                    t(`roles.${m.role}`)
                  )}
                </td>
                <td className="w-12 text-right">
                  {admin && (
                    <button type="button" className="btn btn-sm btn-icon btn-danger-ghost" onClick={() => remove(m.user_id)} aria-label={t('common.remove')}>
                      <IconTrash size={14} />
                    </button>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      <p className="hint mt-3">{t('settings.rolesHelp')}</p>
    </Section>
  )
}

export function TokenTable({ tokens, onRevoke }: { tokens: Token[]; onRevoke: (t: Token) => void }) {
  const { t } = useTranslation()
  if (!tokens.length) return <p className="muted">{t('tokens.none')}</p>
  return (
    <div className="overflow-x-auto">
      <table className="table">
        <thead>
          <tr>
            <th>{t('tokens.name')}</th>
            <th>{t('tokens.role')}</th>
            <th>{t('tokens.lastUsed')}</th>
            <th>{t('tokens.expires')}</th>
            <th />
          </tr>
        </thead>
        <tbody>
          {tokens.map((tok) => (
            <tr key={tok.id}>
              <td>
                <p className="font-medium">{tok.name}</p>
                <p className="font-mono text-xs muted">{tok.prefix}…</p>
              </td>
              <td>{t(`roles.${tok.role}`)}</td>
              <td className="text-xs">{tok.last_used_at ? formatDateTime(tok.last_used_at) : t('tokens.neverUsed')}</td>
              <td className="text-xs">{tok.expires_at ? formatDateTime(tok.expires_at) : t('tokens.never')}</td>
              <td className="text-right">
                <button type="button" className="btn btn-sm btn-danger-ghost" onClick={() => onRevoke(tok)}>
                  {t('tokens.revoke')}
                </button>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  )
}

function ProjectTokens({ project }: { project: Project }) {
  const { t } = useTranslation()
  const { confirm, error } = useFeedback()
  const tokens = useQuery<Token[]>(`/projects/${project.id}/tokens`)
  const [create, setCreate] = useState(false)
  const revoke = async (tok: Token) => {
    if (!(await confirm({ title: t('tokens.revokeTitle'), message: t('tokens.revokeMessage', { name: tok.name }), danger: true, confirmLabel: t('tokens.revoke') }))) return
    await api(`/projects/${project.id}/tokens/${tok.id}`, { method: 'DELETE' }).catch(error)
    invalidate(`/projects/${project.id}/tokens`)
  }
  return (
    <Section
      title={t('settings.tokensTitle')}
      description={t('settings.tokensDescription')}
      actions={
        <button type="button" className="btn btn-primary btn-sm" onClick={() => setCreate(true)}>
          <IconPlus size={14} /> {t('tokens.new')}
        </button>
      }
    >
      {tokens.data ? <TokenTable tokens={tokens.data} onRevoke={revoke} /> : <PageLoader />}
      <CreateTokenModal open={create} onClose={() => setCreate(false)} project={project} />
    </Section>
  )
}

function DataTab({ project }: { project: Project }) {
  const { t } = useTranslation()
  const [importing, setImporting] = useState(false)
  return (
    <div className="space-y-6">
      <Section title={t('settings.exportTitle')} description={t('settings.exportDescription')}>
        <a className="btn btn-default" href={`${API_BASE}/projects/${project.id}/export`}>
          <IconDownload size={16} /> {t('settings.exportMbox')}
        </a>
      </Section>
      {hasRole(project, 'member') && (
        <Section title={t('settings.importTitle')} description={t('settings.importDescription')}>
          <button type="button" className="btn btn-default" onClick={() => setImporting(true)}>
            <IconUpload size={16} /> {t('settings.importButton')}
          </button>
          <ImportModal open={importing} onClose={() => setImporting(false)} project={project} />
        </Section>
      )}
    </div>
  )
}
