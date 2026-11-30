import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { IconPencil, IconPlus, IconRefresh, IconRotate, IconSend, IconTrash, IconWebhook } from '@tabler/icons-react'
import { api } from '../lib/api'
import { hasRole } from '../lib/app'
import { useCurrentProject } from '../lib/project'
import { invalidate, useQuery } from '../lib/query'
import { formatDateTime } from '../lib/format'
import type { Delivery, Project, Webhook } from '../lib/types'
import { CopyField, cx, EmptyState, PageHeader, PageLoader } from '../components/ui/basic'
import { useFeedback } from '../components/ui/feedback'
import { WebhookModal } from '../components/forms/webhook-form'
import { NotFoundPage } from './not-found'

export function WebhooksPage() {
  const { t } = useTranslation()
  const project = useCurrentProject()
  const hooks = useQuery<Webhook[]>(project && hasRole(project, 'admin') ? `/projects/${project.id}/webhooks` : null)
  const [editing, setEditing] = useState<Webhook | 'new' | null>(null)
  const [selected, setSelected] = useState<string | null>(null)
  if (!project || !hasRole(project, 'admin')) return <NotFoundPage />
  const current = hooks.data?.find((h) => h.id === selected) ?? hooks.data?.[0]
  return (
    <div className="mx-auto max-w-6xl p-4 sm:p-6">
      <PageHeader
        icon={<IconWebhook size={20} />}
        title={t('webhooks.title')}
        description={t('webhooks.description')}
        actions={
          <button type="button" className="btn btn-primary" onClick={() => setEditing('new')}>
            <IconPlus size={16} /> {t('webhooks.new')}
          </button>
        }
      />
      {!hooks.data ? (
        <PageLoader />
      ) : hooks.data.length === 0 ? (
        <div className="card">
          <EmptyState
            icon={<IconWebhook size={22} />}
            title={t('webhooks.emptyTitle')}
            description={t('webhooks.emptyDescription')}
            action={
              <button type="button" className="btn btn-primary" onClick={() => setEditing('new')}>
                <IconPlus size={16} /> {t('webhooks.new')}
              </button>
            }
          />
        </div>
      ) : (
        <div className="grid gap-5 lg:grid-cols-[320px_1fr]">
          <ul className="space-y-2">
            {hooks.data.map((h) => (
              <li key={h.id}>
                <button type="button" onClick={() => setSelected(h.id)} className={cx('card card-interactive w-full p-3 text-left', current?.id === h.id && 'border-brand-500 ring-2 ring-brand-500/20')}>
                  <div className="flex items-center gap-2">
                    <span className={cx('size-2 rounded-full', h.enabled ? 'bg-emerald-500' : 'bg-zinc-400')} />
                    <span className="flex-1 truncate font-medium">{h.name}</span>
                    {h.batch_size > 1 && <span className="badge badge-brand">×{h.batch_size}</span>}
                  </div>
                  <p className="mt-1 truncate font-mono text-xs muted">{h.url}</p>
                </button>
              </li>
            ))}
          </ul>
          {current && <WebhookDetails project={project} hook={current} onEdit={() => setEditing(current)} />}
        </div>
      )}
      <WebhookModal open={editing !== null} onClose={() => setEditing(null)} project={project} webhook={editing && editing !== 'new' ? editing : undefined} />
    </div>
  )
}

function WebhookDetails({ project, hook, onEdit }: { project: Project; hook: Webhook; onEdit: () => void }) {
  const { t } = useTranslation()
  const { confirm, toast, error } = useFeedback()
  const deliveries = useQuery<Delivery[]>(`/projects/${project.id}/webhooks/${hook.id}/deliveries?limit=50`)
  const [payload, setPayload] = useState<string | null>(null)
  const base = `/projects/${project.id}/webhooks/${hook.id}`
  const refresh = () => invalidate(`${base}/deliveries`)

  const test = async () => {
    try {
      const res = await api<{ payload: unknown }>(`${base}/test`, { method: 'POST' })
      setPayload(JSON.stringify(res.payload, null, 2))
      toast(t('webhooks.testSent'))
      setTimeout(refresh, 1500)
    } catch (e) {
      error(e)
    }
  }
  const rotate = async () => {
    if (!(await confirm({ title: t('webhooks.rotateTitle'), message: t('webhooks.rotateMessage'), confirmLabel: t('webhooks.rotate') }))) return
    await api(`${base}/rotate-secret`, { method: 'POST' }).catch(error)
    invalidate(`/projects/${project.id}/webhooks`)
  }
  const remove = async () => {
    if (!(await confirm({ title: t('webhooks.deleteTitle'), message: t('webhooks.deleteMessage', { name: hook.name }), danger: true, confirmLabel: t('common.delete') }))) return
    await api(base, { method: 'DELETE' }).catch(error)
    invalidate(`/projects/${project.id}/webhooks`)
  }
  const retry = async (id: string) => {
    await api(`${base}/deliveries/${id}/retry`, { method: 'POST' }).catch(error)
    setTimeout(refresh, 1000)
  }
  const statusClass = { success: 'badge-green', failed: 'badge-red', pending: 'badge-amber' } as const

  return (
    <div className="space-y-5">
      <div className="card p-5">
        <div className="flex flex-wrap items-start gap-3">
          <div className="min-w-0 flex-1">
            <h2 className="font-semibold">{hook.name}</h2>
            <p className="font-mono text-xs break-all muted">{hook.url}</p>
          </div>
          <div className="flex flex-wrap gap-1.5">
            <button type="button" className="btn btn-sm btn-light" onClick={test}>
              <IconSend size={14} /> {t('webhooks.test')}
            </button>
            <button type="button" className="btn btn-sm btn-ghost" onClick={onEdit}>
              <IconPencil size={14} /> {t('common.edit')}
            </button>
            <button type="button" className="btn btn-sm btn-danger-ghost" onClick={remove}>
              <IconTrash size={14} />
            </button>
          </div>
        </div>
        <div className="mt-4 grid gap-4 text-xs sm:grid-cols-2">
          <div>
            <p className="label">{t('webhooks.secret')}</p>
            <div className="flex items-center gap-1">
              <div className="flex-1">
                <CopyField value={hook.secret} secret />
              </div>
              <button type="button" className="btn btn-sm btn-ghost" onClick={rotate} title={t('webhooks.rotate')}>
                <IconRotate size={14} />
              </button>
            </div>
          </div>
          <div>
            <p className="label">{t('webhooks.behaviour')}</p>
            <p>
              {hook.batch_size > 1 ? t('webhooks.batchSummary', { count: hook.batch_size }) : t('webhooks.eachMessage')}
              {hook.batch_window_ms > 0 && ` ${t('webhooks.windowSummary', { seconds: hook.batch_window_ms / 1000 })}`}
            </p>
            <p className="muted">
              {[hook.filter.to && `to: ${hook.filter.to}`, hook.filter.from && `from: ${hook.filter.from}`, hook.filter.subject_contains && `subject ∋ ${hook.filter.subject_contains}`, hook.filter.tags.length > 0 && `tags: ${hook.filter.tags.join(', ')}`]
                .filter(Boolean)
                .join(' · ') || t('webhooks.noFilter')}
            </p>
          </div>
        </div>
        {payload && (
          <details className="mt-4" open>
            <summary className="cursor-pointer text-xs font-medium">{t('webhooks.lastTestPayload')}</summary>
            <pre className="code mt-2 max-h-80 overflow-auto">{payload}</pre>
          </details>
        )}
      </div>
      <div className="card overflow-hidden">
        <div className="flex items-center justify-between border-b px-4 py-3 divider">
          <h3 className="font-semibold">{t('webhooks.deliveries')}</h3>
          <button type="button" className="btn btn-sm btn-ghost" onClick={refresh}>
            <IconRefresh size={14} /> {t('common.refresh')}
          </button>
        </div>
        {!deliveries.data ? (
          <PageLoader />
        ) : deliveries.data.length === 0 ? (
          <p className="p-4 muted">{t('webhooks.noDeliveries')}</p>
        ) : (
          <div className="overflow-x-auto">
            <table className="table">
              <thead>
                <tr>
                  <th>{t('webhooks.when')}</th>
                  <th>{t('webhooks.event')}</th>
                  <th>{t('webhooks.status')}</th>
                  <th>{t('webhooks.attempts')}</th>
                  <th>{t('webhooks.response')}</th>
                  <th />
                </tr>
              </thead>
              <tbody>
                {deliveries.data.map((d) => (
                  <tr key={d.id}>
                    <td className="text-xs whitespace-nowrap">{formatDateTime(d.created_at)}</td>
                    <td className="font-mono text-xs">
                      {d.event} <span className="muted">({d.message_ids.length})</span>
                    </td>
                    <td>
                      <span className={`badge ${statusClass[d.status]}`}>{t(`webhooks.statuses.${d.status}`)}</span>
                    </td>
                    <td className="text-xs">{d.attempts}</td>
                    <td className="text-xs">
                      {d.response_status ?? '—'} {d.duration_ms !== null && <span className="muted">· {d.duration_ms} ms</span>}
                      {d.error && <p className="max-w-64 truncate text-red-600" title={d.error}>{d.error}</p>}
                    </td>
                    <td className="text-right">
                      {d.status !== 'pending' && (
                        <button type="button" className="btn btn-sm btn-ghost" onClick={() => retry(d.id)}>
                          {t('webhooks.redeliver')}
                        </button>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </div>
    </div>
  )
}
