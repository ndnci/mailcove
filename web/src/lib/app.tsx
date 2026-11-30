import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from 'react'
import { api } from './api'
import { invalidate, useQuery } from './query'
import type { Me, Project, ProjectRole, SystemInfo, UiMode } from './types'

type Theme = 'light' | 'dark' | 'system'

interface AppContextValue {
  system: SystemInfo
  me: Me | undefined
  meError: number | undefined
  mode: UiMode
  setMode: (m: UiMode) => void
  theme: Theme
  setTheme: (t: Theme) => void
  projects: Project[]
  refreshMe: () => Promise<void>
}

const AppContext = createContext<AppContextValue | null>(null)

export function useApp(): AppContextValue {
  const ctx = useContext(AppContext)
  if (!ctx) throw new Error('AppProvider missing')
  return ctx
}

const ROLE_RANK: Record<ProjectRole, number> = { viewer: 0, member: 1, admin: 2 }

export function hasRole(project: Project | undefined, needed: ProjectRole): boolean {
  return Boolean(project?.role && ROLE_RANK[project.role] >= ROLE_RANK[needed])
}

function readStorage(key: string): string | null {
  try {
    return localStorage.getItem(key)
  } catch {
    return null
  }
}

function applyTheme(theme: Theme) {
  const dark = theme === 'dark' || (theme === 'system' && window.matchMedia('(prefers-color-scheme: dark)').matches)
  document.documentElement.classList.toggle('dark', dark)
}

export function AppProvider({ system, children }: { system: SystemInfo; children: ReactNode }) {
  const meQuery = useQuery<Me>('/auth/me')
  const [theme, setThemeState] = useState<Theme>(() => (readStorage('mailcove.theme') as Theme) ?? 'system')
  const [localMode, setLocalMode] = useState<UiMode | null>(() => readStorage('mailcove.mode') as UiMode | null)

  useEffect(() => {
    applyTheme(theme)
    if (theme !== 'system') return
    const media = window.matchMedia('(prefers-color-scheme: dark)')
    const onChange = () => applyTheme('system')
    media.addEventListener('change', onChange)
    return () => media.removeEventListener('change', onChange)
  }, [theme])

  const setTheme = useCallback((t: Theme) => {
    localStorage.setItem('mailcove.theme', t)
    setThemeState(t)
  }, [])

  const me = meQuery.data
  const mode: UiMode = localMode ?? me?.ui_mode ?? system.ui.default_mode
  const setMode = useCallback(
    (m: UiMode) => {
      localStorage.setItem('mailcove.mode', m)
      setLocalMode(m)
      if (me?.user) void api('/auth/me', { method: 'PATCH', body: { ui_mode: m } }).catch(() => undefined)
    },
    [me?.user],
  )

  const value = useMemo<AppContextValue>(
    () => ({
      system,
      me,
      meError: meQuery.error?.status,
      mode,
      setMode,
      theme,
      setTheme,
      projects: me?.projects ?? [],
      refreshMe: meQuery.refetch,
    }),
    [system, me, meQuery.error, meQuery.refetch, mode, setMode, theme, setTheme],
  )
  return <AppContext.Provider value={value}>{children}</AppContext.Provider>
}

export interface LiveEvent {
  type: 'message_received' | 'message_updated' | 'message_deleted' | 'messages_cleared' | 'inbox_changed' | 'project_changed'
  project_id: string
  inbox_id?: string
  message_id?: string
  data?: unknown
}

/** Subscribes to the server event stream and refreshes cached queries accordingly. */
export function useLiveEvents(enabled: boolean, onEvent: (e: LiveEvent) => void) {
  const [connected, setConnected] = useState(false)
  useEffect(() => {
    if (!enabled) return
    let source: EventSource | null = null
    let retry: ReturnType<typeof setTimeout> | undefined
    const connect = () => {
      source = new EventSource('/api/v1/events')
      source.addEventListener('ready', () => setConnected(true))
      source.addEventListener('message', (msg) => {
        try {
          const event = JSON.parse((msg as MessageEvent).data) as LiveEvent
          invalidate(`/projects/${event.project_id}`)
          if (event.message_id) invalidate(`/messages/${event.message_id}`)
          if (event.type !== 'message_updated') invalidate('/auth/me')
          if (event.type === 'project_changed') invalidate('/projects')
          onEvent(event)
        } catch {
          /* ignore malformed events */
        }
      })
      source.addEventListener('resync', () => invalidate('/'))
      source.onerror = () => {
        setConnected(false)
        source?.close()
        retry = setTimeout(connect, 3000)
      }
    }
    connect()
    return () => {
      clearTimeout(retry)
      source?.close()
    }
  }, [enabled, onEvent])
  return connected
}
