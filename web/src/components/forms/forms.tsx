import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useLocation } from 'wouter-preact'
import { IconBuildingWarehouse, IconClock, IconFolderPlus, IconKey, IconSend, IconUpload, IconUserPlus } from '@tabler/icons-react'
import { api } from '../../lib/api'
import { useApp } from '../../lib/app'
import { invalidate } from '../../lib/query'
import { formatDateTime } from '../../lib/format'
import type { Credentials, Inbox, Project, ProjectRole, Token } from '../../lib/types'
import { CopyField, ErrorNote, Field, InfoNote, Switch } from '../ui/basic'
import { Modal } from '../ui/modal'
import { useErrorMessage, useFeedback } from '../ui/feedback'
import { SmtpSettings } from './smtp-settings'

export interface ModalProps {
  open: boolean
  onClose: () => void
}

function useSubmit() {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const message = useErrorMessage()
  const run = async (fn: () => Promise<void>) => {
    setBusy(true)
    setError(null)
    try {
      await fn()
    } catch (e) {
      setError(message(e))
    } finally {
      setBusy(false)
    }
  }
  return { busy, error, run, setError }
}

function Footer({ onClose, busy, label, form }: { onClose: () => void; busy: boolean; label: string; form: string }) {
  const { t } = useTranslation()
  return (
    <>
      <button type="button" className="btn btn-default" onClick={onClose}>
        {t('common.cancel')}
      </button>
      <button type="submit" form={form} className="btn btn-primary" disabled={busy}>
        {label}
      </button>
    </>
  )
}

function parseList(value: string): string[] {
  return value
    .split(/[\n,]/)
    .map((s) => s.trim())
    .filter(Boolean)
}

/** Creates a permanent or temporary inbox and shows its SMTP credentials once. */
export function CreateInboxModal({ open, onClose, project, temporary: initialTemporary = false }: ModalProps & { project: Project; temporary?: boolean }) {
  const { t } = useTranslation()
  const [name, setName] = useState('')
  const [temporary, setTemporary] = useState(initialTemporary)
  const [ttl, setTtl] = useState('24h')
  const [patterns, setPatterns] = useState('')
  const [withCredentials, setWithCredentials] = useState(true)
  const [result, setResult] = useState<{ inbox: Inbox; credentials: Credentials | null } | null>(null)
  const { busy, error, run } = useSubmit()
  const canPermanent = project.role === 'admin'
  const close = () => {
    setResult(null)
    setName('')
    setPatterns('')
    onClose()
  }
  const submit = (e: Event) => {
    e.preventDefault()
    void run(async () => {
      const res = await api<{ inbox: Inbox; credentials: Credentials | null }>(`/projects/${project.id}/inboxes`, {
        method: 'POST',
        body: { name: name || undefined, temporary: temporary || !canPermanent, ttl: temporary || !canPermanent ? ttl : undefined, recipient_patterns: parseList(patterns), with_credentials: withCredentials },
      })
      invalidate(`/projects/${project.id}`)
      setResult(res)
    })
  }
  return (
    <Modal open={open} onClose={close} title={result ? t('inboxes.created', { name: result.inbox.name }) : t('inboxes.createTitle')} icon={temporary ? <IconClock size={18} /> : <IconBuildingWarehouse size={18} />} size="lg"
      footer={result ? <button type="button" className="btn btn-primary" onClick={close}>{t('common.done')}</button> : <Footer onClose={close} busy={busy} label={t('common.create')} form="create-inbox" />}>
      {result ? (
        <div className="space-y-4">
          {result.inbox.expires_at && <InfoNote>{t('inboxes.expiresNote', { date: formatDateTime(result.inbox.expires_at) })}</InfoNote>}
          <SmtpSettings credentials={result.credentials} />
          {result.inbox.recipient_patterns.length > 0 && <p className="hint">{t('inboxes.patternsNote', { patterns: result.inbox.recipient_patterns.join(', ') })}</p>}
        </div>
      ) : (
        <form id="create-inbox" onSubmit={submit} className="space-y-4">
          {error && <ErrorNote message={error} />}
          <Field label={t('inboxes.name')} hint={temporary ? t('inboxes.nameOptional') : undefined}>
            <input className="input" value={name} onInput={(e) => setName(e.currentTarget.value)} placeholder={t('inboxes.namePlaceholder')} required={!temporary} autoFocus />
          </Field>
          {canPermanent && <Switch checked={temporary} onChange={setTemporary} label={t('inboxes.temporary')} description={t('inboxes.temporaryHint')} />}
          {(temporary || !canPermanent) && (
            <Field label={t('inboxes.ttl')}>
              <select className="input" value={ttl} onChange={(e) => setTtl(e.currentTarget.value)}>
                {['30m', '1h', '6h', '24h', '3d', '7d', '30d'].map((v) => (
                  <option key={v} value={v}>
                    {t(`durations.${v}`)}
                  </option>
                ))}
              </select>
            </Field>
          )}
          <Field label={t('inboxes.patterns')} hint={t('inboxes.patternsHint')}>
            <textarea className="input font-mono text-xs" rows={2} value={patterns} onInput={(e) => setPatterns(e.currentTarget.value)} placeholder="*@ci-42.test" />
          </Field>
          <Switch checked={withCredentials} onChange={setWithCredentials} label={t('inboxes.withCredentials')} description={t('inboxes.withCredentialsHint')} />
        </form>
      )}
    </Modal>
  )
}

/** Project token (no user) or personal token (signed-in user). The secret is shown once. */
export function CreateTokenModal({ open, onClose, project, personal = false }: ModalProps & { project?: Project; personal?: boolean }) {
  const { t } = useTranslation()
  const { projects } = useApp()
  const [name, setName] = useState('')
  const [role, setRole] = useState<ProjectRole>(personal ? 'admin' : 'member')
  const [scope, setScope] = useState(project?.id ?? '')
  const [expires, setExpires] = useState('0')
  const [secret, setSecret] = useState<string | null>(null)
  const { busy, error, run } = useSubmit()
  const close = () => {
    setSecret(null)
    setName('')
    onClose()
  }
  const submit = (e: Event) => {
    e.preventDefault()
    void run(async () => {
      const body = { name, role, expires_in_days: Number(expires) || undefined, project: personal ? scope || undefined : undefined }
      const path = personal ? '/tokens' : `/projects/${project!.id}/tokens`
      const res = await api<{ token: Token; secret: string }>(path, { method: 'POST', body })
      invalidate(personal ? '/tokens' : `/projects/${project!.id}/tokens`)
      setSecret(res.secret)
    })
  }
  return (
    <Modal open={open} onClose={close} title={t('tokens.createTitle')} icon={<IconKey size={18} />}
      footer={secret ? <button type="button" className="btn btn-primary" onClick={close}>{t('common.done')}</button> : <Footer onClose={close} busy={busy} label={t('common.create')} form="create-token" />}>
      {secret ? (
        <div className="space-y-3">
          <InfoNote tone="amber">{t('tokens.secretOnce')}</InfoNote>
          <CopyField value={secret} />
          <pre className="code">{`curl -H "Authorization: Bearer ${secret}" ${window.location.origin}/api/v1/projects`}</pre>
        </div>
      ) : (
        <form id="create-token" onSubmit={submit} className="space-y-4">
          {error && <ErrorNote message={error} />}
          <Field label={t('tokens.name')}>
            <input className="input" value={name} onInput={(e) => setName(e.currentTarget.value)} placeholder="github-actions" required autoFocus />
          </Field>
          {personal && (
            <Field label={t('tokens.scope')} hint={t('tokens.scopeHint')}>
              <select className="input" value={scope} onChange={(e) => setScope(e.currentTarget.value)}>
                <option value="">{t('tokens.allProjects')}</option>
                {projects.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.name}
                  </option>
                ))}
              </select>
            </Field>
          )}
          <Field label={t('tokens.role')} hint={t(`roles.${role}Hint`)}>
            <select className="input" value={role} onChange={(e) => setRole(e.currentTarget.value as ProjectRole)}>
              {(['viewer', 'member', 'admin'] as const).map((r) => (
                <option key={r} value={r}>
                  {t(`roles.${r}`)}
                </option>
              ))}
            </select>
          </Field>
          <Field label={t('tokens.expires')}>
            <select className="input" value={expires} onChange={(e) => setExpires(e.currentTarget.value)}>
              {['0', '7', '30', '90', '365'].map((d) => (
                <option key={d} value={d}>
                  {d === '0' ? t('tokens.never') : t('tokens.days', { count: Number(d) })}
                </option>
              ))}
            </select>
          </Field>
        </form>
      )}
    </Modal>
  )
}

export function CreateProjectModal({ open, onClose }: ModalProps) {
  const { t } = useTranslation()
  const { refreshMe } = useApp()
  const [, navigate] = useLocation()
  const [name, setName] = useState('')
  const [slug, setSlug] = useState('')
  const [color, setColor] = useState('#1565d8')
  const { busy, error, run } = useSubmit()
  const submit = (e: Event) => {
    e.preventDefault()
    void run(async () => {
      const project = await api<Project>('/projects', { method: 'POST', body: { name, slug: slug || undefined, color } })
      await refreshMe()
      invalidate('/projects')
      onClose()
      setName('')
      setSlug('')
      navigate(`/p/${project.slug}`)
    })
  }
  return (
    <Modal open={open} onClose={onClose} title={t('projects.createTitle')} icon={<IconFolderPlus size={18} />} footer={<Footer onClose={onClose} busy={busy} label={t('common.create')} form="create-project" />}>
      <form id="create-project" onSubmit={submit} className="space-y-4">
        {error && <ErrorNote message={error} />}
        <Field label={t('projects.name')}>
          <input className="input" value={name} onInput={(e) => setName(e.currentTarget.value)} placeholder="Acme Shop" required autoFocus />
        </Field>
        <Field label={t('projects.slug')} hint={t('projects.slugHint')}>
          <input className="input font-mono" value={slug} onInput={(e) => setSlug(e.currentTarget.value.toLowerCase())} placeholder="acme-shop" pattern="[a-z0-9-]*" />
        </Field>
        <Field label={t('projects.color')}>
          <input type="color" className="h-9 w-16 cursor-pointer rounded-lg border divider" value={color} onInput={(e) => setColor(e.currentTarget.value)} />
        </Field>
      </form>
    </Modal>
  )
}

export function CreateUserModal({ open, onClose }: ModalProps) {
  const { t } = useTranslation()
  const { projects } = useApp()
  const { toast } = useFeedback()
  const [email, setEmail] = useState('')
  const [name, setName] = useState('')
  const [password, setPassword] = useState('')
  const [role, setRole] = useState<'member' | 'admin'>('member')
  const [project, setProject] = useState('')
  const [projectRole, setProjectRole] = useState<ProjectRole>('member')
  const { busy, error, run } = useSubmit()
  const submit = (e: Event) => {
    e.preventDefault()
    void run(async () => {
      await api('/users', {
        method: 'POST',
        body: { email, name, password: password || undefined, role, projects: project ? [{ project, role: projectRole }] : [] },
      })
      invalidate('/users')
      toast(t('users.created', { email }))
      setEmail('')
      setName('')
      setPassword('')
      onClose()
    })
  }
  return (
    <Modal open={open} onClose={onClose} title={t('users.createTitle')} icon={<IconUserPlus size={18} />} footer={<Footer onClose={onClose} busy={busy} label={t('common.create')} form="create-user" />}>
      <form id="create-user" onSubmit={submit} className="space-y-4">
        {error && <ErrorNote message={error} />}
        <div className="grid gap-4 sm:grid-cols-2">
          <Field label={t('users.email')}>
            <input type="email" className="input" value={email} onInput={(e) => setEmail(e.currentTarget.value)} required autoFocus />
          </Field>
          <Field label={t('users.name')}>
            <input className="input" value={name} onInput={(e) => setName(e.currentTarget.value)} />
          </Field>
        </div>
        <Field label={t('users.password')} hint={t('users.passwordHint')}>
          <input type="password" className="input" value={password} onInput={(e) => setPassword(e.currentTarget.value)} minLength={10} autoComplete="new-password" />
        </Field>
        <Field label={t('users.role')}>
          <select className="input" value={role} onChange={(e) => setRole(e.currentTarget.value as 'member' | 'admin')}>
            <option value="member">{t('users.roleMember')}</option>
            <option value="admin">{t('users.roleAdmin')}</option>
          </select>
        </Field>
        {role === 'member' && (
          <div className="grid gap-4 sm:grid-cols-2">
            <Field label={t('users.project')}>
              <select className="input" value={project} onChange={(e) => setProject(e.currentTarget.value)}>
                <option value="">{t('users.noProject')}</option>
                {projects.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.name}
                  </option>
                ))}
              </select>
            </Field>
            <Field label={t('users.projectRole')}>
              <select className="input" value={projectRole} onChange={(e) => setProjectRole(e.currentTarget.value as ProjectRole)} disabled={!project}>
                {(['viewer', 'member', 'admin'] as const).map((r) => (
                  <option key={r} value={r}>
                    {t(`roles.${r}`)}
                  </option>
                ))}
              </select>
            </Field>
          </div>
        )}
      </form>
    </Modal>
  )
}

function buildEml(from: string, to: string, subject: string, body: string, html: boolean): string {
  const date = new Date().toUTCString()
  const id = `${Date.now()}.${Math.random().toString(36).slice(2)}@mailcove.local`
  const type = html ? 'text/html' : 'text/plain'
  return `From: ${from}\r\nTo: ${to}\r\nSubject: ${subject}\r\nDate: ${date}\r\nMessage-ID: <${id}>\r\nMIME-Version: 1.0\r\nContent-Type: ${type}; charset=utf-8\r\n\r\n${body.replace(/\r?\n/g, '\r\n')}\r\n`
}

/** Injects a sample message into an inbox (through the import API, nothing is sent). */
export function SendTestModal({ open, onClose, project }: ModalProps & { project: Project }) {
  const { t } = useTranslation()
  const { toast } = useFeedback()
  const [to, setTo] = useState('test@example.com')
  const [subject, setSubject] = useState(() => t('sendTest.defaultSubject'))
  const [body, setBody] = useState(() => t('sendTest.defaultBody'))
  const [html, setHtml] = useState(false)
  const { busy, error, run } = useSubmit()
  const submit = (e: Event) => {
    e.preventDefault()
    void run(async () => {
      const eml = buildEml('Mailcove <test@mailcove.local>', to, subject, body, html)
      await api(`/projects/${project.id}/import`, { method: 'POST', raw: eml, contentType: 'message/rfc822' })
      toast(t('sendTest.done'))
      onClose()
    })
  }
  return (
    <Modal open={open} onClose={onClose} title={t('sendTest.title')} icon={<IconSend size={18} />} footer={<Footer onClose={onClose} busy={busy} label={t('sendTest.submit')} form="send-test" />}>
      <form id="send-test" onSubmit={submit} className="space-y-4">
        {error && <ErrorNote message={error} />}
        <p className="muted">{t('sendTest.description')}</p>
        <Field label={t('sendTest.to')}>
          <input type="email" className="input" value={to} onInput={(e) => setTo(e.currentTarget.value)} required />
        </Field>
        <Field label={t('sendTest.subject')}>
          <input className="input" value={subject} onInput={(e) => setSubject(e.currentTarget.value)} required />
        </Field>
        <Field label={t('sendTest.body')}>
          <textarea className="input" rows={5} value={body} onInput={(e) => setBody(e.currentTarget.value)} />
        </Field>
        <Switch checked={html} onChange={setHtml} label={t('sendTest.html')} />
      </form>
    </Modal>
  )
}

export function ImportModal({ open, onClose, project }: ModalProps & { project: Project }) {
  const { t } = useTranslation()
  const { toast } = useFeedback()
  const [file, setFile] = useState<File | null>(null)
  const { busy, error, run } = useSubmit()
  const submit = (e: Event) => {
    e.preventDefault()
    if (!file) return
    void run(async () => {
      const mbox = file.name.endsWith('.mbox') || file.type.includes('mbox')
      const res = await api<{ imported: number }>(`/projects/${project.id}/import`, { method: 'POST', raw: file, contentType: mbox ? 'application/mbox' : 'message/rfc822' })
      toast(t('import.done', { count: res.imported }))
      setFile(null)
      onClose()
    })
  }
  return (
    <Modal open={open} onClose={onClose} title={t('import.title')} icon={<IconUpload size={18} />} footer={<Footer onClose={onClose} busy={busy || !file} label={t('import.submit')} form="import-form" />}>
      <form id="import-form" onSubmit={submit} className="space-y-4">
        {error && <ErrorNote message={error} />}
        <p className="muted">{t('import.description')}</p>
        <input type="file" accept=".eml,.mbox,message/rfc822,application/mbox" className="input pt-1.5" onChange={(e) => setFile(e.currentTarget.files?.[0] ?? null)} required />
      </form>
    </Modal>
  )
}
