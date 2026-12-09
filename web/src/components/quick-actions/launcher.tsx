import { useEffect, useMemo, useState, type ComponentType } from 'react'
import { useTranslation } from 'react-i18next'
import { useLocation } from 'wouter-preact'
import {
  IconArrowsDiff, IconBolt, IconBuildingWarehouse, IconChevronRight, IconClock, IconDownload, IconFolderPlus, IconKey, IconPlugConnected, IconRobot,
  IconSearch, IconSend, IconTrash, IconUpload, IconUserPlus, IconWebhook, IconZoomExclamation, type Icon,
} from '@tabler/icons-react'
import { api, API_BASE } from '../../lib/api'
import { hasRole, useApp } from '../../lib/app'
import { useCurrentProject, projectPath } from '../../lib/project'
import { invalidate } from '../../lib/query'
import type { Project, ProjectRole } from '../../lib/types'
import { Modal } from '../ui/modal'
import { useFeedback } from '../ui/feedback'
import { CreateInboxModal, CreateProjectModal, CreateTokenModal, CreateUserModal, ImportModal, SendTestModal } from '../forms/forms'
import { WebhookModal } from '../forms/webhook-form'
import { SmtpSettings } from '../forms/smtp-settings'

type Group = 'testing' | 'capture' | 'access' | 'data'
interface ActionProps {
  open: boolean
  onClose: () => void
  project: Project
}
interface QuickAction {
  id: string
  group: Group
  icon: Icon
  color: string
  /** Project role needed; `instance` = instance admin. */
  needs: ProjectRole | 'instance'
  component?: ComponentType<ActionProps>
  href?: (p: Project) => string
  run?: (p: Project) => Promise<void> | void
}

function SmtpSettingsAction({ open, onClose }: ActionProps) {
  const { t } = useTranslation()
  return (
    <Modal open={open} onClose={onClose} title={t('quickActions.items.smtpSettings.title')} icon={<IconPlugConnected size={18} />} size="lg">
      <SmtpSettings />
    </Modal>
  )
}

const GROUPS: Group[] = ['testing', 'capture', 'data', 'access']

/** Header button (Ctrl/Cmd+K) opening guided actions, filtered by the caller's permissions. */
export function QuickActionsLauncher() {
  const { t } = useTranslation()
  const { me } = useApp()
  const project = useCurrentProject()
  const [, navigate] = useLocation()
  const { confirm, toast, error } = useFeedback()
  const [open, setOpen] = useState(false)
  const [search, setSearch] = useState('')
  const [running, setRunning] = useState<QuickAction | null>(null)

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault()
        setOpen((o) => !o)
      }
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])

  const actions: QuickAction[] = useMemo(
    () => [
      { id: 'tempInbox', group: 'testing', icon: IconClock, color: 'text-amber-600 bg-amber-50 dark:bg-amber-950 dark:text-amber-300', needs: 'member', component: (p) => <CreateInboxModal {...p} temporary /> },
      { id: 'sendTest', group: 'testing', icon: IconSend, color: 'text-emerald-600 bg-emerald-50 dark:bg-emerald-950 dark:text-emerald-300', needs: 'member', component: SendTestModal },
      { id: 'automation', group: 'testing', icon: IconRobot, color: 'text-brand-600 bg-brand-50 dark:bg-brand-950 dark:text-brand-300', needs: 'viewer', href: (p) => projectPath(p, '/automation') },
      { id: 'webhook', group: 'testing', icon: IconWebhook, color: 'text-violet-600 bg-violet-50 dark:bg-violet-950 dark:text-violet-300', needs: 'admin', component: WebhookModal },
      { id: 'simulate', group: 'testing', icon: IconZoomExclamation, color: 'text-red-600 bg-red-50 dark:bg-red-950 dark:text-red-300', needs: 'admin', href: (p) => projectPath(p, '/inboxes?simulate=1') },
      { id: 'smtpSettings', group: 'capture', icon: IconPlugConnected, color: 'text-brand-600 bg-brand-50 dark:bg-brand-950 dark:text-brand-300', needs: 'viewer', component: SmtpSettingsAction },
      { id: 'inbox', group: 'capture', icon: IconBuildingWarehouse, color: 'text-teal-600 bg-teal-50 dark:bg-teal-950 dark:text-teal-300', needs: 'admin', component: CreateInboxModal },
      { id: 'compare', group: 'data', icon: IconArrowsDiff, color: 'text-cyan-600 bg-cyan-50 dark:bg-cyan-950 dark:text-cyan-300', needs: 'viewer', href: (p) => projectPath(p, '/compare') },
      { id: 'import', group: 'data', icon: IconUpload, color: 'text-zinc-600 bg-zinc-100 dark:bg-zinc-800 dark:text-zinc-300', needs: 'member', component: ImportModal },
      { id: 'export', group: 'data', icon: IconDownload, color: 'text-zinc-600 bg-zinc-100 dark:bg-zinc-800 dark:text-zinc-300', needs: 'viewer', run: (p) => void (window.location.href = `${API_BASE}/projects/${p.id}/export`) },
      {
        id: 'clear', group: 'data', icon: IconTrash, color: 'text-red-600 bg-red-50 dark:bg-red-950 dark:text-red-300', needs: 'member',
        run: async (p) => {
          const ok = await confirm({ title: t('inbox.clearTitle'), message: t('inbox.clearMessage', { project: p.name }), confirmLabel: t('inbox.clear'), danger: true })
          if (!ok) return
          try {
            const res = await api<{ deleted: number }>(`/projects/${p.id}/messages`, { method: 'DELETE' })
            invalidate(`/projects/${p.id}`)
            toast(t('inbox.cleared', { count: res.deleted }))
          } catch (e) {
            error(e)
          }
        },
      },
      { id: 'token', group: 'access', icon: IconKey, color: 'text-yellow-600 bg-yellow-50 dark:bg-yellow-950 dark:text-yellow-300', needs: 'admin', component: CreateTokenModal },
      { id: 'project', group: 'access', icon: IconFolderPlus, color: 'text-brand-600 bg-brand-50 dark:bg-brand-950 dark:text-brand-300', needs: 'instance', component: ({ open, onClose }) => <CreateProjectModal open={open} onClose={onClose} /> },
      { id: 'user', group: 'access', icon: IconUserPlus, color: 'text-pink-600 bg-pink-50 dark:bg-pink-950 dark:text-pink-300', needs: 'instance', component: ({ open, onClose }) => <CreateUserModal open={open} onClose={onClose} /> },
    ],
    [confirm, toast, error, t],
  )

  if (!project) return null
  const available = actions.filter((a) => (a.needs === 'instance' ? me?.instance_admin && (a.id !== 'user' || me.kind !== 'local') : hasRole(project, a.needs)))
  const query = search.trim().toLowerCase()
  const matches = available.filter((a) => !query || `${t(`quickActions.items.${a.id}.title`)} ${t(`quickActions.items.${a.id}.description`)}`.toLowerCase().includes(query))

  const launch = (a: QuickAction) => {
    setOpen(false)
    setSearch('')
    if (a.href) navigate(a.href(project))
    else if (a.run) void a.run(project)
    else setRunning(a)
  }
  const Running = running?.component
  return (
    <>
      <button type="button" className="btn btn-sm btn-light h-8 max-md:btn-icon" onClick={() => setOpen(true)} title={t('quickActions.button')}>
        <IconBolt size={16} />
        <span className="max-md:hidden">{t('quickActions.button')}</span>
        <kbd className="kbd max-md:hidden">{t('quickActions.shortcut')}</kbd>
      </button>
      <Modal open={open} onClose={() => setOpen(false)} size="xl" icon={<IconBolt size={18} />} title={t('quickActions.title')}>
        <div className="space-y-5">
          <p className="muted">{t('quickActions.subtitle')}</p>
          <div className="relative">
            <IconSearch size={16} className="absolute top-2.5 start-3 muted" />
            <input className="input ps-9" value={search} onInput={(e) => setSearch(e.currentTarget.value)} placeholder={t('quickActions.search')} aria-label={t('quickActions.search')} autoFocus />
          </div>
          {matches.length === 0 && <p className="py-6 text-center muted">{t('quickActions.noMatch')}</p>}
          {GROUPS.map((group) => {
            const items = matches.filter((a) => a.group === group)
            if (!items.length) return null
            return (
              <div key={group}>
                <h3 className="mb-2 text-[11px] font-semibold tracking-wide uppercase muted">{t(`quickActions.groups.${group}`)}</h3>
                <div className="grid gap-2 sm:grid-cols-2 lg:grid-cols-3">
                  {items.map((a) => (
                    <button key={a.id} type="button" className="card card-interactive flex items-start gap-3 p-3 text-start" onClick={() => launch(a)}>
                      <span className={`flex size-9 shrink-0 items-center justify-center rounded-lg ${a.color}`}>
                        <a.icon size={19} />
                      </span>
                      <span className="min-w-0 flex-1">
                        <span className="block text-sm font-semibold">{t(`quickActions.items.${a.id}.title`)}</span>
                        <span className="line-clamp-2 text-xs muted">{t(`quickActions.items.${a.id}.description`)}</span>
                      </span>
                      <IconChevronRight size={16} className="mt-2 shrink-0 opacity-40 rtl:-scale-x-100" />
                    </button>
                  ))}
                </div>
              </div>
            )
          })}
        </div>
      </Modal>
      {Running && <Running open={Boolean(running)} onClose={() => setRunning(null)} project={project} />}
    </>
  )
}
