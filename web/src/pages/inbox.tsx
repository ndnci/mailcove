import { useEffect, useMemo, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useLocation } from 'wouter-preact'
import {
  IconArrowsDiff, IconChecks, IconFilter, IconInbox, IconPaperclip, IconSearch, IconSend, IconStar, IconStarFilled, IconTrash, IconX, IconMailOpened,
  IconHelpCircle,
} from '@tabler/icons-react'
import { api } from '../lib/api'
import { hasRole, useApp } from '../lib/app'
import { useCurrentProject, projectPath } from '../lib/project'
import { invalidate, useQuery } from '../lib/query'
import { displayName, formatShortDate } from '../lib/format'
import type { Folder, Inbox, MessagePage, MessageSummary, Project } from '../lib/types'
import { Avatar, cx, EmptyState, PageLoader } from '../components/ui/basic'
import { Menu } from '../components/ui/menu'
import { useFeedback } from '../components/ui/feedback'
import { MessageView } from '../components/message/message-view'
import { SmtpSettings } from '../components/forms/smtp-settings'
import { SendTestModal } from '../components/forms/forms'
import { NotFoundPage } from './not-found'

type Flag = 'unread' | 'starred' | 'attachments'

function useDebounced<T>(value: T, ms: number): T {
  const [v, setV] = useState(value)
  useEffect(() => {
    const id = setTimeout(() => setV(value), ms)
    return () => clearTimeout(id)
  }, [value, ms])
  return v
}

export function InboxPage({ params }: { params: { project: string; message?: string } }) {
  const project = useCurrentProject()
  if (!project) return <NotFoundPage />
  return <Inbox project={project} selectedId={params.message} />
}

function Inbox({ project, selectedId }: { project: Project; selectedId?: string }) {
  const { t } = useTranslation()
  const { mode } = useApp()
  const [, navigate] = useLocation()
  const { confirm, toast, error } = useFeedback()
  const [search, setSearch] = useState('')
  const [flags, setFlags] = useState<Set<Flag>>(new Set())
  const [inbox, setInbox] = useState('')
  const [chosenFolder, setChosenFolder] = useState('')
  const [limit, setLimit] = useState(50)
  const [selected, setSelected] = useState<Set<string>>(new Set())
  const [sendTest, setSendTest] = useState(false)
  const searchRef = useRef<HTMLInputElement>(null)
  const debounced = useDebounced(search, 250)
  const canWrite = hasRole(project, 'member')
  const advanced = mode === 'advanced'

  const inboxes = useQuery<Inbox[]>(`/projects/${project.id}/inboxes`)
  // Folders other than INBOX only exist once an IMAP client stored something in them.
  const folders = useQuery<Folder[]>(`/projects/${project.id}/folders${inbox ? `?inbox=${encodeURIComponent(inbox)}` : ''}`)
  const folderChoices = advanced ? (folders.data ?? []) : []
  const folder = folderChoices.some((f) => f.name === chosenFolder) ? chosenFolder : ''
  const query = useMemo(() => {
    const parts = [debounced.trim()]
    if (flags.has('unread')) parts.push('is:unread')
    if (flags.has('starred')) parts.push('is:starred')
    if (flags.has('attachments')) parts.push('has:attachment')
    const params = new URLSearchParams({ limit: String(limit) })
    const q = parts.filter(Boolean).join(' ')
    if (q) params.set('q', q)
    if (inbox) params.set('inbox', inbox)
    if (folder) params.set('folder', folder)
    return `/projects/${project.id}/messages?${params}`
  }, [debounced, flags, limit, inbox, folder, project.id])
  const scope = useMemo(() => {
    const params = new URLSearchParams()
    if (inbox) params.set('inbox', inbox)
    if (folder) params.set('folder', folder)
    const text = params.toString()
    return text ? `?${text}` : ''
  }, [inbox, folder])
  const page = useQuery<MessagePage>(query)
  const items = page.data?.items ?? []

  const open = (id: string) => navigate(projectPath(project, `/m/${id}`))
  const toggleFlag = (f: Flag) =>
    setFlags((old) => {
      const next = new Set(old)
      if (next.has(f)) next.delete(f)
      else next.add(f)
      return next
    })
  const toggleSelected = (id: string) =>
    setSelected((old) => {
      const next = new Set(old)
      if (next.has(id)) next.delete(id)
      else next.add(id)
      return next
    })

  const remove = async (id: string) => {
    try {
      await api(`/messages/${id}`, { method: 'DELETE' })
      const index = items.findIndex((m) => m.id === id)
      const next = items[index + 1] ?? items[index - 1]
      invalidate(`/projects/${project.id}`)
      if (selectedId === id) navigate(next ? projectPath(project, `/m/${next.id}`) : projectPath(project))
    } catch (e) {
      error(e)
    }
  }

  const removeSelected = async () => {
    if (!(await confirm({ title: t('inbox.deleteSelectedTitle'), message: t('inbox.deleteSelectedMessage', { count: selected.size }), danger: true, confirmLabel: t('common.delete') }))) return
    for (const id of selected) await api(`/messages/${id}`, { method: 'DELETE' }).catch(() => undefined)
    setSelected(new Set())
    invalidate(`/projects/${project.id}`)
  }

  const clearAll = async () => {
    if (!(await confirm({ title: t('inbox.clearTitle'), message: t('inbox.clearMessage', { project: project.name }), danger: true, confirmLabel: t('inbox.clear') }))) return
    try {
      const res = await api<{ deleted: number }>(`/projects/${project.id}/messages${scope}`, { method: 'DELETE' })
      toast(t('inbox.cleared', { count: res.deleted }))
      invalidate(`/projects/${project.id}`)
      navigate(projectPath(project))
    } catch (e) {
      error(e)
    }
  }

  const markAllRead = async () => {
    await api(`/projects/${project.id}/messages/read${scope}`, { method: 'POST' }).catch(error)
    invalidate(`/projects/${project.id}`)
    invalidate('/auth/me')
  }

  // Keyboard navigation: j/k or arrows, "/" to search, Delete to remove.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement
      if (['INPUT', 'TEXTAREA', 'SELECT'].includes(target.tagName) || target.isContentEditable || document.querySelector('dialog[open]')) return
      const index = items.findIndex((m) => m.id === selectedId)
      if (e.key === '/') {
        e.preventDefault()
        searchRef.current?.focus()
      } else if ((e.key === 'j' || e.key === 'ArrowDown') && items.length) {
        e.preventDefault()
        open(items[Math.min(index + 1, items.length - 1)].id)
      } else if ((e.key === 'k' || e.key === 'ArrowUp') && items.length) {
        e.preventDefault()
        open(items[Math.max(index - 1, 0)].id)
      } else if ((e.key === 'Delete' || e.key === '#') && selectedId && canWrite) {
        void remove(selectedId)
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  })

  const hasFilters = Boolean(debounced || flags.size || inbox || folder)
  const list = (
    <div className="flex h-full min-h-0 flex-col">
      <div className="space-y-2 border-b p-3 divider">
        <div className="flex gap-2">
          <div className="relative flex-1">
            <IconSearch size={16} className="absolute top-2.5 start-3 muted" />
            <input ref={searchRef} className="input pe-8 ps-9" value={search} onInput={(e) => setSearch(e.currentTarget.value)} placeholder={t('inbox.searchPlaceholder')} aria-label={t('inbox.search')} />
            {search && (
              <button type="button" className="absolute top-2 end-2 muted" onClick={() => setSearch('')} aria-label={t('common.clear')}>
                <IconX size={16} />
              </button>
            )}
          </div>
          <SearchHelp />
        </div>
        <div className="flex flex-wrap items-center gap-1.5">
          {(['unread', 'starred', 'attachments'] as Flag[]).map((f) => (
            <button key={f} type="button" onClick={() => toggleFlag(f)} className={cx('btn btn-sm', flags.has(f) ? 'btn-light' : 'btn-ghost')} aria-pressed={flags.has(f)}>
              {f === 'unread' ? <IconMailOpened size={14} /> : f === 'starred' ? <IconStar size={14} /> : <IconPaperclip size={14} />}
              {t(`inbox.filters.${f}`)}
            </button>
          ))}
          {(inboxes.data?.length ?? 0) > 1 && (
            <select className="input h-7 w-auto py-0 text-xs" value={inbox} onChange={(e) => setInbox(e.currentTarget.value)} aria-label={t('inbox.filterInbox')}>
              <option value="">{t('inbox.allInboxes')}</option>
              {inboxes.data!.map((i) => (
                <option key={i.id} value={i.slug}>
                  {i.name}
                  {i.kind === 'temporary' ? ` · ${t('inboxes.kinds.temporary')}` : ''}
                </option>
              ))}
            </select>
          )}
          {folderChoices.length > 1 && (
            <select className="input h-7 w-auto py-0 text-xs" value={folder} onChange={(e) => setChosenFolder(e.currentTarget.value)} aria-label={t('inbox.filterFolder')} title={t('inbox.filterFolder')}>
              {folderChoices.map((f) => (
                <option key={f.name} value={f.name === 'INBOX' ? '' : f.name}>
                  {t('inbox.folderOption', { name: f.name, count: f.message_count })}
                </option>
              ))}
            </select>
          )}
        </div>
      </div>
      <div className="flex flex-wrap items-center justify-between gap-x-2 gap-y-1 border-b px-3 py-1.5 text-xs muted divider">
        <span className="whitespace-nowrap">{page.data ? t('inbox.count', { count: page.data.total, unread: page.data.unread }) : ' '}</span>
        <div className="ms-auto flex shrink-0 items-center gap-1">
          {advanced && selected.size > 0 && (
            <>
              {selected.size === 2 && (
                <button type="button" className="btn btn-sm btn-light" onClick={() => navigate(projectPath(project, `/compare?a=${[...selected][0]}&b=${[...selected][1]}`))}>
                  <IconArrowsDiff size={14} /> {t('inbox.compare')}
                </button>
              )}
              {canWrite && (
                <button type="button" className="btn btn-sm btn-danger-ghost" onClick={removeSelected}>
                  <IconTrash size={14} /> {t('inbox.deleteSelected', { count: selected.size })}
                </button>
              )}
              <button type="button" className="btn btn-sm btn-ghost" onClick={() => setSelected(new Set())}>
                {t('common.clear')}
              </button>
            </>
          )}
          {selected.size === 0 && canWrite && items.length > 0 && (
            <>
              <button type="button" className="btn btn-sm btn-ghost" onClick={markAllRead} title={t('inbox.markAllRead')}>
                <IconChecks size={14} />
                <span className="max-xl:hidden">{t('inbox.markAllRead')}</span>
              </button>
              <button type="button" className="btn btn-sm btn-danger-ghost" onClick={clearAll} title={t('inbox.clear')}>
                <IconTrash size={14} />
                <span className="max-xl:hidden">{t('inbox.clear')}</span>
              </button>
            </>
          )}
        </div>
      </div>
      <div className="scroll-thin min-h-0 flex-1 overflow-y-auto">
        {page.loading && <PageLoader />}
        {page.data && items.length === 0 &&
          (hasFilters ? (
            <EmptyState icon={<IconFilter size={22} />} title={t('inbox.noMatchTitle')} description={t('inbox.noMatchDescription')} />
          ) : (
            <div className="p-4 lg:hidden">
              <WaitingForMail project={project} onSendTest={() => setSendTest(true)} />
            </div>
          ))}
        <ul>
          {items.map((m) => (
            <MessageRow key={m.id} message={m} active={m.id === selectedId} selectable={advanced} selected={selected.has(m.id)} onSelect={() => toggleSelected(m.id)} href={projectPath(project, `/m/${m.id}`)} />
          ))}
        </ul>
        {page.data?.next_cursor && limit < 500 && (
          <div className="p-3 text-center">
            <button type="button" className="btn btn-default btn-sm" onClick={() => setLimit(Math.min(limit + 50, 500))}>
              {t('inbox.loadMore')}
            </button>
          </div>
        )}
      </div>
    </div>
  )

  return (
    <div className="flex h-full min-h-0">
      <div className={cx('w-full shrink-0 border-e divider lg:w-[400px] xl:w-[440px]', selectedId && 'max-lg:hidden')}>{list}</div>
      <div className={cx('min-w-0 flex-1', !selectedId && 'max-lg:hidden')}>
        {selectedId ? (
          <MessageView key={selectedId} id={selectedId} project={project} onDeleted={() => remove(selectedId)} onBack={() => navigate(projectPath(project))} />
        ) : items.length === 0 && page.data && !hasFilters ? (
          <div className="mx-auto max-w-2xl p-8">
            <WaitingForMail project={project} onSendTest={() => setSendTest(true)} />
          </div>
        ) : (
          <EmptyState icon={<IconInbox size={22} />} title={t('inbox.selectTitle')} description={t('inbox.selectDescription')} />
        )}
      </div>
      <SendTestModal open={sendTest} onClose={() => setSendTest(false)} project={project} />
    </div>
  )
}

function MessageRow({ message: m, active, href, selectable, selected, onSelect }: { message: MessageSummary; active: boolean; href: string; selectable: boolean; selected: boolean; onSelect: () => void }) {
  const { t } = useTranslation()
  const [, navigate] = useLocation()
  const from = displayName(m.from) || m.envelope_from || t('message.unknownSender')
  const to = m.to.map((a) => a.address).join(', ') || m.envelope_to.join(', ')
  return (
    <li>
      <a
        href={href}
        onClick={(e) => {
          if (e.metaKey || e.ctrlKey || e.shiftKey) return
          e.preventDefault()
          navigate(href)
        }}
        className={cx(
          'group flex gap-3 border-b px-3 py-2.5 divider transition',
          active ? 'bg-brand-50 dark:bg-brand-950/60' : 'hover:bg-zinc-50 dark:hover:bg-zinc-900',
          !m.is_read && !active && 'bg-white dark:bg-zinc-950',
        )}
        aria-current={active ? 'true' : undefined}
      >
        {selectable ? (
          <span className="relative">
            <span className={cx(selected && 'invisible', 'group-hover:invisible')}>
              <Avatar value={from} size={34} />
            </span>
            <input
              type="checkbox"
              checked={selected}
              onClick={(e) => {
                e.stopPropagation()
                onSelect()
              }}
              onChange={() => undefined}
              className={cx('absolute inset-0 m-auto size-4 cursor-pointer accent-brand-600', !selected && 'opacity-0 group-hover:opacity-100')}
              aria-label={t('inbox.selectMessage')}
            />
          </span>
        ) : (
          <Avatar value={from} size={34} />
        )}
        <div className="min-w-0 flex-1">
          <div className="flex items-baseline gap-2">
            <span className={cx('flex-1 truncate', !m.is_read ? 'font-semibold' : 'font-medium text-zinc-700 dark:text-zinc-300')}>{from}</span>
            <time className="shrink-0 text-xs muted" dateTime={m.received_at}>
              {formatShortDate(m.received_at)}
            </time>
          </div>
          <div className="flex items-center gap-1.5">
            {!m.is_read && <span className="size-1.5 shrink-0 rounded-full bg-brand-600" aria-label={t('message.unread')} />}
            <span className={cx('flex-1 truncate', !m.is_read && 'font-medium')}>{m.subject || <em className="muted">{t('message.noSubject')}</em>}</span>
            {m.is_starred && <IconStarFilled size={13} className="shrink-0 text-amber-500" />}
            {m.attachment_count > 0 && <IconPaperclip size={13} className="shrink-0 muted" />}
          </div>
          <p className="truncate text-xs muted">
            <span className="text-zinc-500">{t('message.toShort', { to })}</span> · {m.snippet}
          </p>
          {m.tags.length > 0 && (
            <div className="mt-1 flex flex-wrap gap-1">
              {m.tags.map((tag) => (
                <span key={tag} className="badge badge-gray">
                  {tag}
                </span>
              ))}
            </div>
          )}
        </div>
      </a>
    </li>
  )
}

function WaitingForMail({ project, onSendTest }: { project: Project; onSendTest: () => void }) {
  const { t } = useTranslation()
  return (
    <div className="card p-6">
      <div className="mb-5 flex items-center gap-3">
        <span className="relative flex size-3">
          <span className="absolute inline-flex size-full animate-ping rounded-full bg-brand-400 opacity-60" />
          <span className="relative inline-flex size-3 rounded-full bg-brand-600" />
        </span>
        <div>
          <h2 className="font-semibold">{t('inbox.waitingTitle')}</h2>
          <p className="text-xs muted">{t('inbox.waitingDescription')}</p>
        </div>
      </div>
      <SmtpSettings />
      {hasRole(project, 'member') && (
        <button type="button" className="btn btn-light mt-4" onClick={onSendTest}>
          <IconSend size={16} /> {t('inbox.sendTest')}
        </button>
      )}
    </div>
  )
}

function SearchHelp() {
  const { t } = useTranslation()
  const examples = ['from:billing@acme.test', 'to:"bob@example.com"', 'subject:welcome', 'is:unread', 'has:attachment', 'tag:signup', 'inbox:ci-42', 'after:2026-01-31', 'before:1h']
  return (
    <Menu label={t('inbox.searchHelp')} trigger={<span className="btn btn-icon btn-ghost">{<IconHelpCircle size={18} />}</span>}>
      <div className="w-72 p-2">
        <p className="mb-2 text-xs muted">{t('inbox.searchHelpIntro')}</p>
        <ul className="space-y-1">
          {examples.map((e) => (
            <li key={e}>
              <code className="rounded bg-zinc-100 px-1.5 py-0.5 font-mono text-xs dark:bg-zinc-800">{e}</code>
            </li>
          ))}
        </ul>
      </div>
    </Menu>
  )
}

