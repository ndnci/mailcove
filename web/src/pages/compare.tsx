import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useLocation, useSearch } from 'wouter-preact'
import { IconArrowsDiff, IconCircleCheck } from '@tabler/icons-react'
import { useCurrentProject, projectPath } from '../lib/project'
import { useQuery } from '../lib/query'
import { formatShortDate } from '../lib/format'
import type { Comparison, DiffLine, FieldChange, MessagePage } from '../lib/types'
import { cx, EmptyState, ErrorNote, PageHeader, PageLoader, Tabs } from '../components/ui/basic'
import { useErrorMessage } from '../components/ui/feedback'
import { NotFoundPage } from './not-found'

export function ComparePage() {
  const { t } = useTranslation()
  const project = useCurrentProject()
  const search = new URLSearchParams(useSearch())
  const [, navigate] = useLocation()
  const a = search.get('a') ?? ''
  const b = search.get('b') ?? ''
  const recent = useQuery<MessagePage>(project ? `/projects/${project.id}/messages?limit=100` : null)
  if (!project) return <NotFoundPage />
  const pick = (side: 'a' | 'b', id: string) => {
    const next = new URLSearchParams({ a, b, [side]: id })
    navigate(projectPath(project, `/compare?${next}`))
  }
  const options = recent.data?.items ?? []
  return (
    <div className="mx-auto max-w-6xl p-4 sm:p-6">
      <PageHeader icon={<IconArrowsDiff size={20} />} title={t('compare.title')} description={t('compare.description')} />
      <div className="mb-6 grid gap-3 md:grid-cols-2">
        {(['a', 'b'] as const).map((side) => (
          <div key={side}>
            <label className="label">{side === 'a' ? t('compare.left') : t('compare.right')}</label>
            <select className="input" value={side === 'a' ? a : b} onChange={(e) => pick(side, e.currentTarget.value)}>
              <option value="">{t('compare.pick')}</option>
              {options.map((m) => (
                <option key={m.id} value={m.id}>
                  {formatShortDate(m.received_at)} · {m.subject || t('message.noSubject')} · {m.to[0]?.address ?? ''}
                </option>
              ))}
            </select>
          </div>
        ))}
      </div>
      {a && b ? <Result a={a} b={b} /> : <EmptyState icon={<IconArrowsDiff size={22} />} title={t('compare.emptyTitle')} description={t('compare.emptyDescription')} />}
    </div>
  )
}

function Result({ a, b }: { a: string; b: string }) {
  const { t } = useTranslation()
  const message = useErrorMessage()
  const query = useQuery<Comparison>(`/compare?a=${a}&b=${b}`)
  const [tab, setTab] = useState<'text' | 'html' | 'headers'>('text')
  if (query.error) return <ErrorNote message={message(query.error)} />
  if (!query.data) return <PageLoader />
  const r = query.data.result
  return (
    <div className="space-y-5">
      <div className="card flex flex-wrap items-center gap-4 p-4">
        {r.identical ? (
          <span className="flex items-center gap-2 font-medium text-emerald-600">
            <IconCircleCheck size={18} /> {t('compare.identical')}
          </span>
        ) : (
          <span className="font-medium">{t('compare.similarity', { value: Math.round(r.similarity * 100) })}</span>
        )}
        <div className="h-2 min-w-40 flex-1 overflow-hidden rounded-full bg-zinc-100 dark:bg-zinc-800">
          <div className="h-full rounded-full bg-brand-600" style={{ width: `${Math.round(r.similarity * 100)}%` }} />
        </div>
      </div>
      {r.fields.length > 0 && <Changes title={t('compare.fields')} changes={r.fields} />}
      {(r.links_added.length > 0 || r.links_removed.length > 0) && (
        <div className="card p-4 text-sm">
          <h3 className="mb-2 font-semibold">{t('compare.links')}</h3>
          {r.links_removed.map((l) => (
            <p key={`-${l}`} className="truncate font-mono text-xs text-red-600">− {l}</p>
          ))}
          {r.links_added.map((l) => (
            <p key={`+${l}`} className="truncate font-mono text-xs text-emerald-600">+ {l}</p>
          ))}
        </div>
      )}
      <div className="card overflow-hidden">
        <Tabs
          className="px-3"
          value={tab}
          onChange={setTab}
          items={[
            { key: 'text', label: t('compare.text'), badge: r.text.filter((l) => l.tag !== 'equal').length },
            { key: 'html', label: t('compare.html'), badge: r.html.filter((l) => l.tag !== 'equal').length },
            { key: 'headers', label: t('compare.headers'), badge: r.headers.length },
          ]}
        />
        {tab === 'headers' ? (
          r.headers.length ? <Changes changes={r.headers} /> : <p className="p-4 muted">{t('compare.noChange')}</p>
        ) : (
          <Diff lines={tab === 'text' ? r.text : r.html} />
        )}
      </div>
    </div>
  )
}

function Changes({ title, changes }: { title?: string; changes: FieldChange[] }) {
  const { t } = useTranslation()
  return (
    <div className={cx(title && 'card', 'overflow-x-auto')}>
      {title && <h3 className="border-b px-4 py-3 font-semibold divider">{title}</h3>}
      <table className="table">
        <thead>
          <tr>
            <th className="w-40">{t('compare.field')}</th>
            <th>{t('compare.left')}</th>
            <th>{t('compare.right')}</th>
          </tr>
        </thead>
        <tbody>
          {changes.map((c) => (
            <tr key={c.field}>
              <td className="font-mono text-xs font-medium">{c.field}</td>
              <td className="bg-red-50/60 font-mono text-xs break-all dark:bg-red-950/20">{c.left || '—'}</td>
              <td className="bg-emerald-50/60 font-mono text-xs break-all dark:bg-emerald-950/20">{c.right || '—'}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  )
}

function Diff({ lines }: { lines: DiffLine[] }) {
  const { t } = useTranslation()
  const [onlyChanges, setOnlyChanges] = useState(false)
  if (!lines.length) return <p className="p-4 muted">{t('compare.empty')}</p>
  const shown = onlyChanges ? lines.filter((l) => l.tag !== 'equal') : lines
  return (
    <div>
      <label className="flex items-center gap-2 border-b px-4 py-2 text-xs divider">
        <input type="checkbox" checked={onlyChanges} onChange={(e) => setOnlyChanges(e.currentTarget.checked)} className="accent-brand-600" />
        {t('compare.onlyChanges')}
      </label>
      <div className="scroll-thin max-h-[60vh] overflow-auto font-mono text-xs">
        {shown.map((l, i) => (
          <div key={i} className={cx('flex', l.tag === 'insert' && 'bg-emerald-50 dark:bg-emerald-950/30', l.tag === 'delete' && 'bg-red-50 dark:bg-red-950/30')}>
            <span className="w-10 shrink-0 px-2 text-right select-none muted">{l.old_line ?? ''}</span>
            <span className="w-10 shrink-0 px-2 text-right select-none muted">{l.new_line ?? ''}</span>
            <span className={cx('w-4 shrink-0 select-none', l.tag === 'insert' && 'text-emerald-600', l.tag === 'delete' && 'text-red-600')}>{l.tag === 'insert' ? '+' : l.tag === 'delete' ? '−' : ' '}</span>
            <span className="flex-1 pr-3 break-all whitespace-pre-wrap">{l.value}</span>
          </div>
        ))}
      </div>
    </div>
  )
}
