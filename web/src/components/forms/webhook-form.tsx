import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { IconWebhook } from '@tabler/icons-react'
import { api } from '../../lib/api'
import { invalidate, useQuery } from '../../lib/query'
import type { Inbox, Project, Webhook } from '../../lib/types'
import { ErrorNote, Field, Switch } from '../ui/basic'
import { Modal } from '../ui/modal'
import { useErrorMessage, useFeedback } from '../ui/feedback'

interface FormState {
  name: string
  url: string
  inbox_id: string
  to: string
  from: string
  subject_contains: string
  tags: string
  batch_size: number
  batch_window_s: number
  include_attachments: boolean
  include_raw: boolean
  enabled: boolean
}

function fromWebhook(w?: Webhook): FormState {
  return {
    name: w?.name ?? '',
    url: w?.url ?? '',
    inbox_id: w?.inbox_id ?? '',
    to: w?.filter.to ?? '',
    from: w?.filter.from ?? '',
    subject_contains: w?.filter.subject_contains ?? '',
    tags: w?.filter.tags.join(', ') ?? '',
    batch_size: w?.batch_size ?? 1,
    batch_window_s: (w?.batch_window_ms ?? 0) / 1000,
    include_attachments: w?.include_attachments ?? true,
    include_raw: w?.include_raw ?? false,
    enabled: w?.enabled ?? true,
  }
}

/** Create or edit a webhook: target, filters, batching ("notify me when N messages arrived") and payload options. */
export function WebhookModal({ open, onClose, project, webhook }: { open: boolean; onClose: () => void; project: Project; webhook?: Webhook }) {
  const { t } = useTranslation()
  const { toast } = useFeedback()
  const message = useErrorMessage()
  const inboxes = useQuery<Inbox[]>(open ? `/projects/${project.id}/inboxes` : null)
  const [form, setForm] = useState<FormState>(fromWebhook(webhook))
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  useEffect(() => {
    if (open) {
      setForm(fromWebhook(webhook))
      setError(null)
    }
  }, [open, webhook])
  const set = <K extends keyof FormState>(key: K, value: FormState[K]) => setForm((f) => ({ ...f, [key]: value }))

  const submit = async (e: Event) => {
    e.preventDefault()
    setBusy(true)
    setError(null)
    const body = {
      name: form.name,
      url: form.url,
      inbox_id: form.inbox_id || null,
      filter: {
        to: form.to || null,
        from: form.from || null,
        subject_contains: form.subject_contains || null,
        tags: form.tags.split(',').map((s) => s.trim()).filter(Boolean),
      },
      batch_size: form.batch_size,
      batch_window_ms: Math.round(form.batch_window_s * 1000),
      include_attachments: form.include_attachments,
      include_raw: form.include_raw,
      enabled: form.enabled,
    }
    try {
      if (webhook) await api(`/projects/${project.id}/webhooks/${webhook.id}`, { method: 'PUT', body })
      else await api(`/projects/${project.id}/webhooks`, { method: 'POST', body })
      invalidate(`/projects/${project.id}/webhooks`)
      toast(webhook ? t('webhooks.updated') : t('webhooks.created'))
      onClose()
    } catch (err) {
      setError(message(err))
    } finally {
      setBusy(false)
    }
  }

  return (
    <Modal
      open={open}
      onClose={onClose}
      size="lg"
      icon={<IconWebhook size={18} />}
      title={webhook ? t('webhooks.editTitle') : t('webhooks.createTitle')}
      footer={
        <>
          <button type="button" className="btn btn-default" onClick={onClose}>
            {t('common.cancel')}
          </button>
          <button type="submit" form="webhook-form" className="btn btn-primary" disabled={busy}>
            {webhook ? t('common.save') : t('common.create')}
          </button>
        </>
      }
    >
      <form id="webhook-form" onSubmit={submit} className="space-y-5">
        {error && <ErrorNote message={error} />}
        <div className="grid gap-4 sm:grid-cols-2">
          <Field label={t('webhooks.name')}>
            <input className="input" value={form.name} onInput={(e) => set('name', e.currentTarget.value)} placeholder="CI notifier" required autoFocus />
          </Field>
          <Field label={t('webhooks.inbox')}>
            <select className="input" value={form.inbox_id} onChange={(e) => set('inbox_id', e.currentTarget.value)}>
              <option value="">{t('webhooks.allInboxes')}</option>
              {inboxes.data?.map((i) => (
                <option key={i.id} value={i.id}>
                  {i.name}
                </option>
              ))}
            </select>
          </Field>
        </div>
        <Field label={t('webhooks.url')} hint={t('webhooks.urlHint')}>
          <input type="url" className="input font-mono text-xs" value={form.url} onInput={(e) => set('url', e.currentTarget.value)} placeholder="https://ci.example.com/hooks/mailcove" required />
        </Field>
        <fieldset className="space-y-3 rounded-xl border p-4 divider">
          <legend className="px-1 text-xs font-semibold muted">{t('webhooks.filters')}</legend>
          <div className="grid gap-3 sm:grid-cols-2">
            <Field label={t('webhooks.filterTo')}>
              <input className="input font-mono text-xs" value={form.to} onInput={(e) => set('to', e.currentTarget.value)} placeholder="*@ci-42.test" />
            </Field>
            <Field label={t('webhooks.filterFrom')}>
              <input className="input font-mono text-xs" value={form.from} onInput={(e) => set('from', e.currentTarget.value)} placeholder="no-reply@*" />
            </Field>
            <Field label={t('webhooks.filterSubject')}>
              <input className="input" value={form.subject_contains} onInput={(e) => set('subject_contains', e.currentTarget.value)} placeholder="Welcome" />
            </Field>
            <Field label={t('webhooks.filterTags')}>
              <input className="input" value={form.tags} onInput={(e) => set('tags', e.currentTarget.value)} placeholder="signup, billing" />
            </Field>
          </div>
        </fieldset>
        <fieldset className="space-y-3 rounded-xl border p-4 divider">
          <legend className="px-1 text-xs font-semibold muted">{t('webhooks.batching')}</legend>
          <p className="text-xs muted">{t('webhooks.batchingHint')}</p>
          <div className="grid gap-3 sm:grid-cols-2">
            <Field label={t('webhooks.batchSize')}>
              <input type="number" min={1} max={100} className="input" value={form.batch_size} onInput={(e) => set('batch_size', Number(e.currentTarget.value) || 1)} />
            </Field>
            <Field label={t('webhooks.batchWindow')}>
              <input type="number" min={0} max={600} className="input" value={form.batch_window_s} onInput={(e) => set('batch_window_s', Number(e.currentTarget.value) || 0)} />
            </Field>
          </div>
        </fieldset>
        <div className="space-y-3">
          <Switch checked={form.include_attachments} onChange={(v) => set('include_attachments', v)} label={t('webhooks.includeAttachments')} description={t('webhooks.includeAttachmentsHint')} />
          <Switch checked={form.include_raw} onChange={(v) => set('include_raw', v)} label={t('webhooks.includeRaw')} description={t('webhooks.includeRawHint')} />
          <Switch checked={form.enabled} onChange={(v) => set('enabled', v)} label={t('webhooks.enabled')} />
        </div>
      </form>
    </Modal>
  )
}
