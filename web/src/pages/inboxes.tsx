import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useSearch } from 'wouter-preact'
import { IconBuildingWarehouse, IconClock, IconKey, IconPlus, IconTrash, IconZoomExclamation, IconPencil } from '@tabler/icons-react'
import { api } from '../lib/api'
import { hasRole } from '../lib/app'
import { useCurrentProject } from '../lib/project'
import { invalidate, useQuery } from '../lib/query'
import { formatRelative } from '../lib/format'
import type { Credentials, Inbox, Project, Simulation } from '../lib/types'
import { ErrorNote, Field, PageHeader, PageLoader, Switch } from '../components/ui/basic'
import { Modal } from '../components/ui/modal'
import { useErrorMessage, useFeedback } from '../components/ui/feedback'
import { CreateInboxModal } from '../components/forms/forms'
import { SmtpSettings } from '../components/forms/smtp-settings'
import { NotFoundPage } from './not-found'

export function InboxesPage() {
  const { t } = useTranslation()
  const project = useCurrentProject()
  const search = new URLSearchParams(useSearch())
  const inboxes = useQuery<Inbox[]>(project ? `/projects/${project.id}/inboxes` : null)
  const [create, setCreate] = useState<'permanent' | 'temporary' | null>(null)
  const [simulate, setSimulate] = useState<Inbox | null>(null)
  const [edit, setEdit] = useState<Inbox | null>(null)
  const [credentials, setCredentials] = useState<Credentials | null>(null)
  const { confirm, error } = useFeedback()

  useEffect(() => {
    if (search.get('simulate') && inboxes.data && !simulate) setSimulate(inboxes.data[0])
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [inboxes.data])

  if (!project) return <NotFoundPage />
  const admin = hasRole(project, 'admin')
  const member = hasRole(project, 'member')

  const rotate = async (inbox: Inbox) => {
    if (inbox.has_smtp_password && !(await confirm({ title: t('inboxes.rotateTitle'), message: t('inboxes.rotateMessage'), confirmLabel: t('inboxes.rotate') }))) return
    try {
      const res = await api<Credentials>(`/projects/${project.id}/inboxes/${inbox.id}/credentials`, { method: 'POST', body: {} })
      setCredentials(res)
      invalidate(`/projects/${project.id}/inboxes`)
    } catch (e) {
      error(e)
    }
  }
  const remove = async (inbox: Inbox) => {
    if (!(await confirm({ title: t('inboxes.deleteTitle'), message: t('inboxes.deleteMessage', { name: inbox.name }), danger: true, confirmLabel: t('common.delete') }))) return
    await api(`/projects/${project.id}/inboxes/${inbox.id}`, { method: 'DELETE' }).catch(error)
    invalidate(`/projects/${project.id}`)
  }

  return (
    <div className="mx-auto max-w-6xl p-4 sm:p-6">
      <PageHeader
        icon={<IconBuildingWarehouse size={20} />}
        title={t('inboxes.title')}
        description={t('inboxes.description')}
        actions={
          <>
            {member && (
              <button type="button" className="btn btn-default" onClick={() => setCreate('temporary')}>
                <IconClock size={16} /> {t('inboxes.newTemporary')}
              </button>
            )}
            {admin && (
              <button type="button" className="btn btn-primary" onClick={() => setCreate('permanent')}>
                <IconPlus size={16} /> {t('inboxes.new')}
              </button>
            )}
          </>
        }
      />
      {!inboxes.data ? (
        <PageLoader />
      ) : (
        <div className="grid gap-4 md:grid-cols-2">
          {inboxes.data.map((inbox) => (
            <div key={inbox.id} className="card flex flex-col p-5">
              <div className="flex items-start gap-3">
                <div className="min-w-0 flex-1">
                  <div className="flex flex-wrap items-center gap-2">
                    <h3 className="truncate font-semibold">{inbox.name}</h3>
                    <span className={inbox.kind === 'temporary' ? 'badge badge-amber' : inbox.kind === 'default' ? 'badge badge-brand' : 'badge badge-gray'}>{t(`inboxes.kinds.${inbox.kind}`)}</span>
                    {inbox.simulation.enabled && <span className="badge badge-red">{t('inboxes.simulating')}</span>}
                  </div>
                  <p className="font-mono text-xs muted">{inbox.slug}</p>
                </div>
                <div className="text-right">
                  <p className="text-lg font-semibold">{inbox.message_count}</p>
                  <p className="text-xs muted">{t('inboxes.unread', { count: inbox.unread_count })}</p>
                </div>
              </div>
              <dl className="mt-4 space-y-1.5 text-xs">
                <div className="flex gap-2">
                  <dt className="w-28 shrink-0 muted">{t('inboxes.smtpUser')}</dt>
                  <dd className="font-mono break-all">{inbox.smtp_username ?? <span className="muted">{t('inboxes.noCredentials')}</span>}</dd>
                </div>
                <div className="flex gap-2">
                  <dt className="w-28 shrink-0 muted">{t('inboxes.patterns')}</dt>
                  <dd className="font-mono break-all">{inbox.recipient_patterns.join(', ') || '—'}</dd>
                </div>
                {inbox.expires_at && (
                  <div className="flex gap-2">
                    <dt className="w-28 shrink-0 muted">{t('inboxes.expires')}</dt>
                    <dd>{formatRelative(inbox.expires_at)}</dd>
                  </div>
                )}
              </dl>
              <div className="mt-4 flex flex-wrap gap-1.5 border-t pt-3 divider">
                {(admin || (member && inbox.kind === 'temporary')) && (
                  <button type="button" className="btn btn-sm btn-ghost" onClick={() => rotate(inbox)}>
                    <IconKey size={14} /> {inbox.has_smtp_password ? t('inboxes.rotate') : t('inboxes.generate')}
                  </button>
                )}
                {admin && (
                  <>
                    <button type="button" className="btn btn-sm btn-ghost" onClick={() => setEdit(inbox)}>
                      <IconPencil size={14} /> {t('common.edit')}
                    </button>
                    <button type="button" className="btn btn-sm btn-ghost" onClick={() => setSimulate(inbox)}>
                      <IconZoomExclamation size={14} /> {t('inboxes.simulation')}
                    </button>
                  </>
                )}
                {inbox.kind !== 'default' && (admin || (member && inbox.kind === 'temporary')) && (
                  <button type="button" className="btn btn-sm btn-danger-ghost ml-auto" onClick={() => remove(inbox)}>
                    <IconTrash size={14} /> {t('common.delete')}
                  </button>
                )}
              </div>
            </div>
          ))}
        </div>
      )}
      <CreateInboxModal open={create !== null} onClose={() => setCreate(null)} project={project} temporary={create === 'temporary'} />
      <Modal open={credentials !== null} onClose={() => setCredentials(null)} title={t('inboxes.credentialsTitle')} icon={<IconKey size={18} />} size="lg">
        <SmtpSettings credentials={credentials} />
      </Modal>
      {simulate && <SimulationModal project={project} inbox={simulate} onClose={() => setSimulate(null)} />}
      {edit && <EditInboxModal project={project} inbox={edit} onClose={() => setEdit(null)} />}
    </div>
  )
}

function list(value: string): string[] {
  return value.split(/[\n,]/).map((s) => s.trim()).filter(Boolean)
}

function EditInboxModal({ project, inbox, onClose }: { project: Project; inbox: Inbox; onClose: () => void }) {
  const { t } = useTranslation()
  const message = useErrorMessage()
  const [name, setName] = useState(inbox.name)
  const [patterns, setPatterns] = useState(inbox.recipient_patterns.join('\n'))
  const [error, setError] = useState<string | null>(null)
  const save = async (e: Event) => {
    e.preventDefault()
    try {
      await api(`/projects/${project.id}/inboxes/${inbox.id}`, { method: 'PATCH', body: { name, recipient_patterns: list(patterns) } })
      invalidate(`/projects/${project.id}/inboxes`)
      onClose()
    } catch (err) {
      setError(message(err))
    }
  }
  return (
    <Modal open onClose={onClose} title={t('inboxes.editTitle')} footer={<button type="submit" form="edit-inbox" className="btn btn-primary">{t('common.save')}</button>}>
      <form id="edit-inbox" onSubmit={save} className="space-y-4">
        {error && <ErrorNote message={error} />}
        <Field label={t('inboxes.name')}>
          <input className="input" value={name} onInput={(e) => setName(e.currentTarget.value)} required />
        </Field>
        <Field label={t('inboxes.patterns')} hint={t('inboxes.patternsHint')}>
          <textarea className="input font-mono text-xs" rows={4} value={patterns} onInput={(e) => setPatterns(e.currentTarget.value)} />
        </Field>
      </form>
    </Modal>
  )
}

function SimulationModal({ project, inbox, onClose }: { project: Project; inbox: Inbox; onClose: () => void }) {
  const { t } = useTranslation()
  const { toast } = useFeedback()
  const message = useErrorMessage()
  const [sim, setSim] = useState<Simulation>({ ...inbox.simulation, reject_code: inbox.simulation.reject_code || 451 })
  const [rejectList, setRejectList] = useState(inbox.simulation.reject_recipients.join('\n'))
  const [tempList, setTempList] = useState(inbox.simulation.tempfail_recipients.join('\n'))
  const [error, setError] = useState<string | null>(null)
  const set = <K extends keyof Simulation>(k: K, v: Simulation[K]) => setSim((s) => ({ ...s, [k]: v }))
  const num = (k: keyof Simulation) => (e: Event) => set(k, Number((e.currentTarget as HTMLInputElement).value) || 0)
  const save = async (e: Event) => {
    e.preventDefault()
    try {
      await api(`/projects/${project.id}/inboxes/${inbox.id}`, { method: 'PATCH', body: { simulation: { ...sim, reject_recipients: list(rejectList), tempfail_recipients: list(tempList) } } })
      invalidate(`/projects/${project.id}/inboxes`)
      toast(t('simulation.saved'))
      onClose()
    } catch (err) {
      setError(message(err))
    }
  }
  return (
    <Modal open onClose={onClose} size="lg" icon={<IconZoomExclamation size={18} />} title={t('simulation.title', { inbox: inbox.name })}
      footer={
        <>
          <button type="button" className="btn btn-default" onClick={onClose}>{t('common.cancel')}</button>
          <button type="submit" form="simulation" className="btn btn-primary">{t('common.save')}</button>
        </>
      }>
      <form id="simulation" onSubmit={save} className="space-y-5">
        {error && <ErrorNote message={error} />}
        <p className="muted">{t('simulation.description')}</p>
        <Switch checked={sim.enabled} onChange={(v) => set('enabled', v)} label={t('simulation.enabled')} description={t('simulation.enabledHint')} />
        <fieldset disabled={!sim.enabled} className="grid gap-4 disabled:opacity-50 sm:grid-cols-2">
          <Field label={t('simulation.latency')} hint={t('simulation.latencyHint')}>
            <input type="number" min={0} max={120000} className="input" value={sim.latency_ms} onInput={num('latency_ms')} />
          </Field>
          <Field label={t('simulation.jitter')}>
            <input type="number" min={0} max={120000} className="input" value={sim.latency_jitter_ms} onInput={num('latency_jitter_ms')} />
          </Field>
          <Field label={t('simulation.rejectRate')} hint={t('simulation.percent')}>
            <input type="number" min={0} max={100} className="input" value={sim.reject_rate} onInput={num('reject_rate')} />
          </Field>
          <Field label={t('simulation.rejectCode')}>
            <select className="input" value={sim.reject_code} onChange={num('reject_code')}>
              {[421, 450, 451, 452, 550, 552, 553, 554].map((c) => (
                <option key={c} value={c}>
                  {c} · {t(`simulation.codes.${c}`)}
                </option>
              ))}
            </select>
          </Field>
          <Field label={t('simulation.rejectMessage')}>
            <input className="input" value={sim.reject_message} onInput={(e) => set('reject_message', e.currentTarget.value)} placeholder={t('simulation.rejectMessagePlaceholder')} />
          </Field>
          <Field label={t('simulation.disconnectRate')} hint={t('simulation.percent')}>
            <input type="number" min={0} max={100} className="input" value={sim.disconnect_rate} onInput={num('disconnect_rate')} />
          </Field>
          <Field label={t('simulation.quota')} hint={t('simulation.quotaHint')}>
            <input type="number" min={0} className="input" value={sim.quota_per_hour} onInput={num('quota_per_hour')} />
          </Field>
          <Field label={t('simulation.maxSize')} hint={t('simulation.maxSizeHint')}>
            <input type="number" min={0} className="input" value={sim.max_size} onInput={num('max_size')} />
          </Field>
          <Field label={t('simulation.rejectRecipients')} hint={t('simulation.recipientsHint')}>
            <textarea className="input font-mono text-xs" rows={3} value={rejectList} onInput={(e) => setRejectList(e.currentTarget.value)} placeholder="bounce@*" />
          </Field>
          <Field label={t('simulation.tempfailRecipients')} hint={t('simulation.recipientsHint')}>
            <textarea className="input font-mono text-xs" rows={3} value={tempList} onInput={(e) => setTempList(e.currentTarget.value)} placeholder="greylist@*" />
          </Field>
        </fieldset>
      </form>
    </Modal>
  )
}
