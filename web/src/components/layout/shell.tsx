import { useCallback, useEffect, useState, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { Link, useLocation } from 'wouter-preact'
import {
  IconAdjustmentsHorizontal, IconBook, IconCheck, IconBuildingWarehouse, IconChartBar, IconChevronDown, IconDeviceDesktop, IconExternalLink, IconGitCompare,
  IconHistory, IconInbox, IconLanguage, IconLayoutSidebar, IconLogout, IconMenu2, IconMoon, IconRobot, IconSettings, IconSun, IconUser, IconUsers,
  IconWebhook, IconFolders,
} from '@tabler/icons-react'
import { useApp, useLiveEvents, type LiveEvent } from '../../lib/app'
import { useCurrentProject, projectPath } from '../../lib/project'
import { api } from '../../lib/api'
import { currentLocale, LOCALES, setLocale, type Locale } from '../../i18n'
import type { MessageSummary } from '../../lib/types'
import { Avatar, cx, Wordmark } from '../ui/basic'
import { Menu, MenuDivider, MenuItem, MenuLabel } from '../ui/menu'
import { useFeedback } from '../ui/feedback'
import { QuickActionsLauncher } from '../quick-actions/launcher'

export function Shell({ children }: { children: ReactNode }) {
  const { mode, projects } = useApp()
  const project = useCurrentProject()
  const { t } = useTranslation()
  const { toast } = useFeedback()
  const [location] = useLocation()
  const [navOpen, setNavOpen] = useState(false)
  useEffect(() => setNavOpen(false), [location])

  const onEvent = useCallback(
    (e: LiveEvent) => {
      if (e.type !== 'message_received') return
      const summary = e.data as MessageSummary | undefined
      const where = projects.find((p) => p.id === e.project_id)
      toast(t('live.newMessage', { subject: summary?.subject || t('message.noSubject'), project: where?.name ?? '' }), 'info')
    },
    [projects, toast, t],
  )
  const connected = useLiveEvents(true, onEvent)

  const unread = projects.reduce((sum, p) => sum + p.unread_count, 0)
  useEffect(() => {
    document.title = unread > 0 ? `(${unread}) Mailcove` : 'Mailcove'
  }, [unread])

  const advanced = mode === 'advanced'
  return (
    <div className="flex h-dvh flex-col">
      <Header connected={connected} onToggleNav={() => setNavOpen(!navOpen)} />
      <div className="flex min-h-0 flex-1">
        {advanced && (
          <>
            <aside
              className={cx(
                'scroll-thin z-30 w-60 shrink-0 overflow-y-auto border-e bg-zinc-50/80 divider dark:bg-zinc-900/40',
                'max-lg:fixed max-lg:inset-y-14 max-lg:start-0 max-lg:bg-white max-lg:shadow-xl max-lg:transition-transform max-lg:dark:bg-zinc-900',
                navOpen ? 'max-lg:translate-x-0' : 'max-lg:-translate-x-full max-lg:rtl:translate-x-full',
              )}
            >
              <Sidebar />
            </aside>
            {navOpen && <div className="fixed inset-0 top-14 z-20 bg-black/30 lg:hidden" onClick={() => setNavOpen(false)} />}
          </>
        )}
        <main className="min-w-0 flex-1 overflow-y-auto" key={project?.id}>
          {children}
        </main>
      </div>
    </div>
  )
}

function Header({ connected, onToggleNav }: { connected: boolean; onToggleNav: () => void }) {
  const { t } = useTranslation()
  const { mode, setMode, system } = useApp()
  const project = useCurrentProject()
  return (
    <header className="flex h-14 shrink-0 items-center gap-2 border-b bg-white/90 px-3 backdrop-blur divider dark:bg-zinc-950/90 sm:px-4">
      {mode === 'advanced' && (
        <button type="button" className="btn btn-icon btn-ghost lg:hidden" onClick={onToggleNav} aria-label={t('nav.toggle')}>
          <IconMenu2 size={18} />
        </button>
      )}
      <Link href={projectPath(project)} className="me-1 shrink-0" aria-label="Mailcove">
        <Wordmark />
      </Link>
      <ProjectSwitcher />
      <div className="flex-1" />
      {mode === 'advanced' && <QuickActionsLauncher />}
      <ModeToggle mode={mode} onChange={setMode} />
      <span
        className={cx('mx-1 hidden size-2 rounded-full sm:inline-block', connected ? 'bg-emerald-500 shadow-[0_0_0_3px] shadow-emerald-500/20' : 'bg-zinc-400')}
        title={connected ? t('live.connected') : t('live.disconnected')}
        role="status"
        aria-label={connected ? t('live.connected') : t('live.disconnected')}
      />
      <LanguageMenu />
      <ThemeMenu />
      <a href={system.ui.docs_url} target="_blank" rel="noreferrer" className="btn btn-icon btn-ghost max-sm:hidden" title={t('nav.documentation')} aria-label={t('nav.documentation')}>
        <IconBook size={18} />
      </a>
      <UserMenu />
    </header>
  )
}

function ModeToggle({ mode, onChange }: { mode: 'simple' | 'advanced'; onChange: (m: 'simple' | 'advanced') => void }) {
  const { t } = useTranslation()
  return (
    <div className="flex rounded-lg bg-zinc-100 p-0.5 dark:bg-zinc-800" role="radiogroup" aria-label={t('mode.label')}>
      {(['simple', 'advanced'] as const).map((m) => (
        <button
          key={m}
          type="button"
          role="radio"
          aria-checked={mode === m}
          onClick={() => onChange(m)}
          title={t(`mode.${m}Hint`)}
          className={cx(
            'flex h-7 cursor-pointer items-center gap-1 rounded-md px-2 text-xs font-medium transition',
            mode === m ? 'bg-white text-zinc-900 shadow-sm dark:bg-zinc-950 dark:text-white' : 'text-zinc-500 hover:text-zinc-900 dark:hover:text-zinc-100',
          )}
        >
          {m === 'simple' ? <IconInbox size={14} /> : <IconLayoutSidebar size={14} />}
          <span className="max-sm:hidden">{t(`mode.${m}`)}</span>
        </button>
      ))}
    </div>
  )
}

function ProjectSwitcher() {
  const { projects, mode } = useApp()
  const project = useCurrentProject()
  const [, navigate] = useLocation()
  const { t } = useTranslation()
  if (projects.length <= 1 && mode === 'simple') return null
  return (
    <Menu
      align="start"
      label={t('nav.switchProject')}
      trigger={
        <span className="btn btn-sm btn-ghost max-w-52">
          <span className="size-2.5 shrink-0 rounded-full" style={{ background: project?.color ?? '#1565d8' }} />
          <span className="truncate">{project?.name ?? t('nav.projects')}</span>
          <IconChevronDown size={14} />
        </span>
      }
    >
      <MenuLabel>{t('nav.projects')}</MenuLabel>
      {projects.map((p) => (
        <MenuItem key={p.id} onClick={() => navigate(`/p/${p.slug}`)} icon={<span className="size-2.5 rounded-full" style={{ background: p.color }} />}>
          <span className="flex-1 truncate">{p.name}</span>
          {p.unread_count > 0 && <span className="badge badge-brand">{p.unread_count}</span>}
        </MenuItem>
      ))}
      <MenuDivider />
      <MenuItem icon={<IconFolders size={16} />} onClick={() => navigate('/projects')}>
        {t('nav.allProjects')}
      </MenuItem>
    </Menu>
  )
}

function LanguageMenu() {
  const { t } = useTranslation()
  const active = currentLocale()
  return (
    <Menu label={t('nav.language')} trigger={<span className="btn btn-icon btn-ghost" title={t('nav.language')}><IconLanguage size={18} /></span>}>
      <MenuLabel>{t('nav.language')}</MenuLabel>
      <div className="scroll-thin max-h-80 overflow-y-auto">
        {(Object.entries(LOCALES) as [Locale, (typeof LOCALES)[Locale]][]).map(([code, l]) => (
          <MenuItem key={code} onClick={() => void setLocale(code)}>
            {/* <bdi> isolates each name's own direction while the row keeps the page's alignment. */}
            <span className="flex-1 text-start">
              <bdi lang={code} dir={l.dir}>
                {l.label}
              </bdi>
            </span>
            {active === code && <IconCheck size={14} className="text-brand-600 dark:text-brand-300" />}
          </MenuItem>
        ))}
      </div>
    </Menu>
  )
}

function ThemeMenu() {
  const { theme, setTheme } = useApp()
  const { t } = useTranslation()
  const icon = theme === 'dark' ? <IconMoon size={18} /> : theme === 'light' ? <IconSun size={18} /> : <IconDeviceDesktop size={18} />
  return (
    <Menu label={t('theme.label')} trigger={<span className="btn btn-icon btn-ghost">{icon}</span>}>
      <MenuItem icon={<IconSun size={16} />} onClick={() => setTheme('light')}>
        {t('theme.light')}
      </MenuItem>
      <MenuItem icon={<IconMoon size={16} />} onClick={() => setTheme('dark')}>
        {t('theme.dark')}
      </MenuItem>
      <MenuItem icon={<IconDeviceDesktop size={16} />} onClick={() => setTheme('system')}>
        {t('theme.system')}
      </MenuItem>
    </Menu>
  )
}

function UserMenu() {
  const { me, system } = useApp()
  const { t } = useTranslation()
  if (!me) return null
  const logout = async () => {
    await api('/auth/logout', { method: 'POST' }).catch(() => undefined)
    window.location.href = '/login'
  }
  return (
    <Menu label={t('nav.account')} trigger={<span className="btn btn-sm btn-ghost px-1">{<Avatar value={me.name || me.email} size={28} />}</span>}>
      <MenuLabel>
        <span className="block font-medium text-zinc-900 dark:text-zinc-100">{me.name || me.email}</span>
        {me.name && me.email}
      </MenuLabel>
      {me.kind === 'local' && <MenuLabel>{t('nav.localMode')}</MenuLabel>}
      <MenuDivider />
      {me.user && (
        <MenuItem href="/account" icon={<IconUser size={16} />}>
          {t('nav.account')}
        </MenuItem>
      )}
      <MenuItem href={system.ui.docs_url} external icon={<IconBook size={16} />}>
        <span className="flex-1">{t('nav.documentation')}</span>
        <IconExternalLink size={12} />
      </MenuItem>
      <MenuLabel>{t('nav.version', { version: system.version })}</MenuLabel>
      {me.kind === 'session' && (
        <>
          <MenuDivider />
          <MenuItem danger icon={<IconLogout size={16} />} onClick={logout}>
            {t('nav.logout')}
          </MenuItem>
        </>
      )}
    </Menu>
  )
}

function NavLink({ href, icon, label, badge, exact }: { href: string; icon: ReactNode; label: string; badge?: number; exact?: boolean }) {
  const [location] = useLocation()
  const active = exact ? location === href || location.startsWith(`${href}/m/`) : location === href || location.startsWith(`${href}/`)
  return (
    <Link
      href={href}
      className={cx(
        'flex items-center gap-2.5 rounded-lg px-2.5 py-1.5 text-sm font-medium transition',
        active ? 'bg-brand-50 text-brand-700 dark:bg-brand-950 dark:text-brand-300' : 'text-zinc-600 hover:bg-zinc-100 hover:text-zinc-900 dark:text-zinc-400 dark:hover:bg-zinc-800 dark:hover:text-zinc-100',
      )}
    >
      {icon}
      <span className="flex-1 truncate">{label}</span>
      {badge ? <span className="badge badge-brand">{badge}</span> : null}
    </Link>
  )
}

function Sidebar() {
  const { t } = useTranslation()
  const { me, system } = useApp()
  const project = useCurrentProject()
  const base = projectPath(project)
  return (
    <nav className="flex min-h-full flex-col gap-5 p-3" aria-label={t('nav.main')}>
      {project && (
        <div className="flex flex-col gap-0.5">
          <p className="mb-1 flex items-center gap-2 px-2.5 text-[11px] font-semibold tracking-wide uppercase muted">
            <span className="size-2 rounded-full" style={{ background: project.color }} />
            <span className="truncate">{project.name}</span>
          </p>
          <NavLink href={base} exact icon={<IconInbox size={18} stroke={1.7} />} label={t('nav.inbox')} badge={project.unread_count} />
          <NavLink href={`${base}/overview`} icon={<IconChartBar size={18} stroke={1.7} />} label={t('nav.overview')} />
          <NavLink href={`${base}/inboxes`} icon={<IconBuildingWarehouse size={18} stroke={1.7} />} label={t('nav.inboxes')} />
          <NavLink href={`${base}/automation`} icon={<IconRobot size={18} stroke={1.7} />} label={t('nav.automation')} />
          {project.role === 'admin' && <NavLink href={`${base}/webhooks`} icon={<IconWebhook size={18} stroke={1.7} />} label={t('nav.webhooks')} />}
          <NavLink href={`${base}/compare`} icon={<IconGitCompare size={18} stroke={1.7} />} label={t('nav.compare')} />
          <NavLink href={`${base}/settings`} icon={<IconAdjustmentsHorizontal size={18} stroke={1.7} />} label={t('nav.projectSettings')} />
        </div>
      )}
      <div className="flex flex-col gap-0.5">
        <p className="mb-1 px-2.5 text-[11px] font-semibold tracking-wide uppercase muted">{t('nav.instance')}</p>
        <NavLink href="/projects" icon={<IconFolders size={18} stroke={1.7} />} label={t('nav.projects')} />
        {me?.instance_admin && system.auth.enabled && <NavLink href="/admin/users" icon={<IconUsers size={18} stroke={1.7} />} label={t('nav.users')} />}
        {me?.instance_admin && <NavLink href="/admin/audit" icon={<IconHistory size={18} stroke={1.7} />} label={t('nav.audit')} />}
        {me?.user && <NavLink href="/account" icon={<IconSettings size={18} stroke={1.7} />} label={t('nav.account')} />}
      </div>
      <div className="mt-auto px-2.5 text-xs muted">
        {t(system.mode === 'local' ? 'nav.modeLocal' : 'nav.modeStaging')} · v{system.version}
      </div>
    </nav>
  )
}
