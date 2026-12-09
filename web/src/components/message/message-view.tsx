import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import {
  IconArrowLeft, IconCode, IconDeviceDesktop, IconDeviceMobile, IconDeviceTablet, IconDownload, IconEye, IconFileText, IconLink, IconList,
  IconMail, IconMailOpened, IconPaperclip, IconPhoto, IconPhotoOff, IconShare, IconStar, IconStarFilled, IconTag, IconTrash, IconKey, IconFile,
} from '@tabler/icons-react'
import { api, API_BASE, apiText } from '../../lib/api'
import { hasRole, useApp } from '../../lib/app'
import { invalidate, useQuery } from '../../lib/query'
import { formatAddress, formatBytes, formatDateTime, displayName } from '../../lib/format'
import type { EmailAddress, MessageDetail, Project } from '../../lib/types'
import { Avatar, CopyButton, cx, EmptyState, ErrorNote, PageLoader, Tabs } from '../ui/basic'
import { useErrorMessage, useFeedback } from '../ui/feedback'
import { ShareModal } from './share-modal'

type Tab = 'preview' | 'text' | 'headers' | 'source' | 'attachments' | 'testing'
type Device = 'desktop' | 'tablet' | 'mobile'

export function MessageView({ id, project, onDeleted, onBack }: { id: string; project: Project; onDeleted: () => void; onBack: () => void }) {
  const { t } = useTranslation()
  const { mode } = useApp()
  const { error } = useFeedback()
  const errorMessage = useErrorMessage()
  const query = useQuery<MessageDetail>(`/messages/${id}`)
  const m = query.data
  const canWrite = hasRole(project, 'member')
  const [tab, setTab] = useState<Tab>('preview')
  const [share, setShare] = useState(false)
  const [editingTags, setEditingTags] = useState(false)

  useEffect(() => {
    if (m && !m.has_html && tab === 'preview') setTab('text')
  }, [m, tab])

  // Opening a message marks it as read.
  useEffect(() => {
    if (m && !m.is_read && canWrite) {
      void api(`/messages/${id}`, { method: 'PATCH', body: { is_read: true } })
        .then(() => {
          invalidate(`/messages/${id}`)
          invalidate(`/projects/${project.id}/messages`)
          invalidate('/auth/me')
        })
        .catch(() => undefined)
    }
  }, [m, id, canWrite, project.id])

  if (query.error) return <div className="p-6"><ErrorNote message={errorMessage(query.error)} /></div>
  if (!m) return <PageLoader />

  const patch = async (body: Record<string, unknown>) => {
    try {
      await api(`/messages/${id}`, { method: 'PATCH', body })
      invalidate(`/messages/${id}`)
      invalidate(`/projects/${project.id}/messages`)
      invalidate('/auth/me')
    } catch (e) {
      error(e)
    }
  }

  const tabs = [
    ...(m.has_html ? [{ key: 'preview' as Tab, label: t('message.tabs.preview'), icon: <IconEye size={15} /> }] : []),
    { key: 'text' as Tab, label: t('message.tabs.text'), icon: <IconFileText size={15} /> },
    { key: 'headers' as Tab, label: t('message.tabs.headers'), icon: <IconList size={15} />, badge: mode === 'advanced' ? m.headers.length : undefined },
    { key: 'source' as Tab, label: t('message.tabs.source'), icon: <IconCode size={15} /> },
    { key: 'attachments' as Tab, label: t('message.tabs.attachments'), icon: <IconPaperclip size={15} />, badge: m.attachments.length },
    { key: 'testing' as Tab, label: t('message.tabs.testing'), icon: <IconKey size={15} />, badge: m.links.length + m.codes.length },
  ]

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="border-b px-4 pt-3 pb-2 divider sm:px-6">
        <div className="mb-2 flex items-center gap-1">
          <button type="button" className="btn btn-sm btn-ghost lg:hidden" onClick={onBack}>
            <IconArrowLeft size={16} className="rtl:-scale-x-100" /> {t('common.back')}
          </button>
          <div className="flex-1" />
          {canWrite && (
            <>
              <button type="button" className="btn btn-sm btn-icon btn-ghost" onClick={() => patch({ is_starred: !m.is_starred })} title={m.is_starred ? t('message.unstar') : t('message.star')} aria-label={m.is_starred ? t('message.unstar') : t('message.star')}>
                {m.is_starred ? <IconStarFilled size={16} className="text-amber-500" /> : <IconStar size={16} />}
              </button>
              <button type="button" className="btn btn-sm btn-icon btn-ghost" onClick={() => patch({ is_read: !m.is_read })} title={m.is_read ? t('message.markUnread') : t('message.markRead')} aria-label={m.is_read ? t('message.markUnread') : t('message.markRead')}>
                {m.is_read ? <IconMail size={16} /> : <IconMailOpened size={16} />}
              </button>
              <button type="button" className="btn btn-sm btn-icon btn-ghost" onClick={() => setEditingTags(!editingTags)} title={t('message.tags')} aria-label={t('message.tags')}>
                <IconTag size={16} />
              </button>
              <button type="button" className="btn btn-sm btn-ghost" onClick={() => setShare(true)}>
                <IconShare size={16} /> <span className="max-sm:hidden">{t('message.share')}</span>
              </button>
            </>
          )}
          <a className="btn btn-sm btn-ghost" href={`${API_BASE}/messages/${id}/raw?download=true`} title={t('message.download')}>
            <IconDownload size={16} /> <span className="max-sm:hidden">.eml</span>
          </a>
          {canWrite && (
            <button type="button" className="btn btn-sm btn-icon btn-danger-ghost" onClick={onDeleted} title={t('common.delete')} aria-label={t('common.delete')}>
              <IconTrash size={16} />
            </button>
          )}
        </div>
        <h1 className="text-lg leading-snug font-semibold break-words">{m.subject || <em className="muted">{t('message.noSubject')}</em>}</h1>
        <div className="mt-3 flex gap-3">
          <Avatar value={displayName(m.from) || m.envelope_from || '?'} size={38} />
          <div className="min-w-0 flex-1 text-sm">
            <div className="flex flex-wrap items-baseline justify-between gap-x-3">
              <span className="font-medium break-all">{formatAddress(m.from) || m.envelope_from}</span>
              <time className="text-xs muted" dateTime={m.received_at}>
                {formatDateTime(m.received_at)}
              </time>
            </div>
            <AddressLine label={t('message.to')} list={m.to} fallback={m.envelope_to} />
            {m.cc.length > 0 && <AddressLine label={t('message.cc')} list={m.cc} />}
            {m.bcc.length > 0 && <AddressLine label={t('message.bcc')} list={m.bcc} />}
            {mode === 'advanced' && (
              <p className="mt-0.5 text-xs muted">
                {formatBytes(m.size)} · {t('message.envelope', { from: m.envelope_from || '—', to: m.envelope_to.join(', ') || '—' })}
                {m.smtp_username && ` · ${t('message.via', { user: m.smtp_username })}`}
              </p>
            )}
          </div>
        </div>
        {(m.tags.length > 0 || editingTags) && <TagEditor tags={m.tags} editing={editingTags} onSave={(tags) => { setEditingTags(false); void patch({ tags }) }} />}
      </div>
      <Tabs items={tabs} value={tab} onChange={setTab} className="px-3 sm:px-5" />
      <div className="min-h-0 flex-1 overflow-auto bg-zinc-50/60 dark:bg-zinc-900/30">
        {tab === 'preview' && <HtmlPreview id={id} />}
        {tab === 'text' && <pre className="p-5 font-mono text-[13px] leading-relaxed break-words whitespace-pre-wrap">{m.text || <span className="muted">{t('message.noText')}</span>}</pre>}
        {tab === 'headers' && <HeadersTable headers={m.headers} />}
        {tab === 'source' && <Source id={id} />}
        {tab === 'attachments' && <Attachments message={m} />}
        {tab === 'testing' && <TestingData message={m} />}
      </div>
      <ShareModal open={share} onClose={() => setShare(false)} messageId={id} />
    </div>
  )
}

function AddressLine({ label, list, fallback }: { label: string; list: EmailAddress[]; fallback?: string[] }) {
  const values = list.length ? list.map(formatAddress) : (fallback ?? [])
  return (
    <p className="truncate text-xs muted" title={values.join(', ')}>
      <span className="font-medium">{label}</span> {values.join(', ') || '—'}
    </p>
  )
}

function TagEditor({ tags, editing, onSave }: { tags: string[]; editing: boolean; onSave: (tags: string[]) => void }) {
  const { t } = useTranslation()
  const [value, setValue] = useState(tags.join(', '))
  if (!editing)
    return (
      <div className="mt-2 flex flex-wrap gap-1">
        {tags.map((tag) => (
          <span key={tag} className="badge badge-brand">
            <IconTag size={11} />
            {tag}
          </span>
        ))}
      </div>
    )
  return (
    <form
      className="mt-2 flex gap-2"
      onSubmit={(e) => {
        e.preventDefault()
        onSave(value.split(',').map((s) => s.trim()).filter(Boolean))
      }}
    >
      <input className="input h-8" value={value} onInput={(e) => setValue(e.currentTarget.value)} placeholder={t('message.tagsPlaceholder')} autoFocus />
      <button type="submit" className="btn btn-sm btn-primary h-8">
        {t('common.save')}
      </button>
    </form>
  )
}

function HtmlPreview({ id, base = `${API_BASE}/messages/${id}` }: { id: string; base?: string }) {
  const { t } = useTranslation()
  const [device, setDevice] = useState<Device>('desktop')
  const [remote, setRemote] = useState(true)
  const width = { desktop: '100%', tablet: '768px', mobile: '375px' }[device]
  return (
    <div className="flex h-full min-h-[420px] flex-col">
      <div className="flex items-center gap-1 border-b bg-white px-3 py-1.5 divider dark:bg-zinc-950">
        {(['desktop', 'tablet', 'mobile'] as Device[]).map((d) => (
          <button key={d} type="button" className={cx('btn btn-sm btn-icon', device === d ? 'btn-light' : 'btn-ghost')} onClick={() => setDevice(d)} title={t(`message.devices.${d}`)} aria-label={t(`message.devices.${d}`)} aria-pressed={device === d}>
            {d === 'desktop' ? <IconDeviceDesktop size={16} /> : d === 'tablet' ? <IconDeviceTablet size={16} /> : <IconDeviceMobile size={16} />}
          </button>
        ))}
        <div className="flex-1" />
        <button type="button" className="btn btn-sm btn-ghost" onClick={() => setRemote(!remote)} aria-pressed={!remote}>
          {remote ? <IconPhoto size={15} /> : <IconPhotoOff size={15} />}
          {remote ? t('message.remoteOn') : t('message.remoteOff')}
        </button>
      </div>
      <div className="flex flex-1 justify-center overflow-auto p-3">
        <iframe
          key={`${remote}`}
          title={t('message.tabs.preview')}
          src={`${base}/html?remote=${remote}`}
          sandbox="allow-popups allow-popups-to-escape-sandbox"
          referrerPolicy="no-referrer"
          className="h-full min-h-[400px] rounded-lg border bg-white shadow-sm transition-[width] divider"
          style={{ width, maxWidth: '100%' }}
        />
      </div>
    </div>
  )
}

export { HtmlPreview }

function HeadersTable({ headers }: { headers: { name: string; value: string }[] }) {
  const { t } = useTranslation()
  return (
    <table className="table">
      <thead>
        <tr>
          <th className="w-48">{t('message.headerName')}</th>
          <th>{t('message.headerValue')}</th>
        </tr>
      </thead>
      <tbody>
        {headers.map((h, i) => (
          <tr key={i}>
            <td className="font-mono text-xs font-medium">{h.name}</td>
            <td className="font-mono text-xs break-all">{h.value}</td>
          </tr>
        ))}
      </tbody>
    </table>
  )
}

function Source({ id }: { id: string }) {
  const [raw, setRaw] = useState<string | null>(null)
  const { t } = useTranslation()
  useEffect(() => {
    void apiText(`/messages/${id}/raw`).then(setRaw).catch(() => setRaw(''))
  }, [id])
  if (raw === null) return <PageLoader />
  return (
    <div className="relative">
      <div className="absolute top-2 end-3">
        <CopyButton value={raw} label={t('common.copy')} />
      </div>
      <pre className="p-5 font-mono text-xs leading-relaxed break-all whitespace-pre-wrap">{raw}</pre>
    </div>
  )
}

function Attachments({ message: m }: { message: MessageDetail }) {
  const { t } = useTranslation()
  if (!m.attachments.length) return <EmptyState icon={<IconPaperclip size={22} />} title={t('message.noAttachments')} />
  return (
    <ul className="grid gap-3 p-5 sm:grid-cols-2 xl:grid-cols-3">
      {m.attachments.map((a) => {
        const image = a.content_type.startsWith('image/') && a.content_type !== 'image/svg+xml'
        return (
          <li key={a.index} className="card overflow-hidden">
            {image ? (
              <img src={`${a.url}?inline=true`} alt={a.filename} className="h-32 w-full bg-zinc-100 object-contain dark:bg-zinc-800" loading="lazy" />
            ) : (
              <div className="flex h-32 items-center justify-center bg-zinc-100 dark:bg-zinc-800">
                <IconFile size={36} className="muted" />
              </div>
            )}
            <div className="flex items-center gap-2 p-3">
              <div className="min-w-0 flex-1">
                <p className="truncate font-medium" title={a.filename}>
                  {a.filename}
                </p>
                <p className="text-xs muted">
                  {a.content_type} · {formatBytes(a.size)}
                  {a.inline && ` · ${t('message.inline')}`}
                </p>
              </div>
              <a className="btn btn-sm btn-icon btn-ghost" href={a.url} title={t('message.download')} aria-label={t('message.download')}>
                <IconDownload size={16} />
              </a>
            </div>
          </li>
        )
      })}
    </ul>
  )
}

/** Links and one-time codes extracted server-side: what end-to-end tests usually need. */
function TestingData({ message: m }: { message: MessageDetail }) {
  const { t } = useTranslation()
  return (
    <div className="grid gap-5 p-5 xl:grid-cols-2">
      <div className="card">
        <h3 className="flex items-center gap-2 border-b px-4 py-3 font-semibold divider">
          <IconKey size={16} /> {t('message.codes')}
        </h3>
        {m.codes.length ? (
          <ul className="divide-y divider">
            {m.codes.map((c, i) => (
              <li key={c} className="flex items-center gap-2 px-4 py-2">
                <code className="flex-1 font-mono text-base font-semibold tracking-wider">{c}</code>
                {i === 0 && <span className="badge badge-brand">{t('message.bestMatch')}</span>}
                <CopyButton value={c} />
              </li>
            ))}
          </ul>
        ) : (
          <p className="px-4 py-3 muted">{t('message.noCodes')}</p>
        )}
      </div>
      <div className="card">
        <h3 className="flex items-center gap-2 border-b px-4 py-3 font-semibold divider">
          <IconLink size={16} /> {t('message.links')}
        </h3>
        {m.links.length ? (
          <ul className="divide-y divider">
            {m.links.map((l) => (
              <li key={l} className="flex items-center gap-2 px-4 py-2">
                <a href={l} target="_blank" rel="noreferrer noopener" className="min-w-0 flex-1 truncate font-mono text-xs text-brand-700 hover:underline dark:text-brand-300" title={l}>
                  {l}
                </a>
                <CopyButton value={l} />
              </li>
            ))}
          </ul>
        ) : (
          <p className="px-4 py-3 muted">{t('message.noLinks')}</p>
        )}
      </div>
      <p className="text-xs muted xl:col-span-2">{t('message.testingHint')}</p>
    </div>
  )
}
