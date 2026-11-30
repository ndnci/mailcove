import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { IconDownload, IconEye, IconFileText, IconLinkOff, IconPaperclip } from '@tabler/icons-react'
import { useQuery } from '../lib/query'
import { formatAddress, formatBytes, formatDateTime } from '../lib/format'
import type { MessageDetail } from '../lib/types'
import { EmptyState, PageLoader, Tabs, Wordmark } from '../components/ui/basic'
import { HtmlPreview } from '../components/message/message-view'

/** Public read-only view of a message shared through an expiring link. */
export function SharePage({ token }: { token: string }) {
  const { t } = useTranslation()
  const base = `/api/v1/share/${encodeURIComponent(token)}`
  const query = useQuery<MessageDetail>(`/share/${encodeURIComponent(token)}`)
  const m = query.data
  const [tab, setTab] = useState<'preview' | 'text' | 'attachments'>('preview')
  return (
    <div className="flex min-h-dvh flex-col">
      <header className="flex h-14 items-center gap-3 border-b px-4 divider">
        <Wordmark />
        <span className="badge badge-gray">{t('share.readOnly')}</span>
      </header>
      {query.error ? (
        <EmptyState icon={<IconLinkOff size={22} />} title={t('share.expiredTitle')} description={t('share.expiredDescription')} />
      ) : !m ? (
        <PageLoader />
      ) : (
        <div className="mx-auto flex w-full max-w-5xl flex-1 flex-col p-4">
          <h1 className="text-xl font-semibold">{m.subject || t('message.noSubject')}</h1>
          <p className="mt-1 text-sm muted">
            {formatAddress(m.from)} → {m.to.map(formatAddress).join(', ')} · {formatDateTime(m.received_at)}
          </p>
          <Tabs
            className="mt-4"
            value={tab}
            onChange={setTab}
            items={[
              ...(m.has_html ? [{ key: 'preview' as const, label: t('message.tabs.preview'), icon: <IconEye size={15} /> }] : []),
              { key: 'text' as const, label: t('message.tabs.text'), icon: <IconFileText size={15} /> },
              { key: 'attachments' as const, label: t('message.tabs.attachments'), icon: <IconPaperclip size={15} />, badge: m.attachments.length },
            ]}
          />
          <div className="card mt-3 min-h-[480px] flex-1 overflow-hidden">
            {tab === 'preview' && m.has_html && <HtmlPreview id={m.id} base={base} />}
            {(tab === 'text' || (tab === 'preview' && !m.has_html)) && <pre className="p-5 font-mono text-[13px] whitespace-pre-wrap">{m.text}</pre>}
            {tab === 'attachments' && (
              <ul className="divide-y divider">
                {m.attachments.map((a) => (
                  <li key={a.index} className="flex items-center gap-3 px-4 py-3">
                    <span className="flex-1">
                      {a.filename} <span className="text-xs muted">· {formatBytes(a.size)}</span>
                    </span>
                    <a className="btn btn-sm btn-ghost" href={a.url}>
                      <IconDownload size={15} /> {t('message.download')}
                    </a>
                  </li>
                ))}
              </ul>
            )}
          </div>
        </div>
      )}
    </div>
  )
}
