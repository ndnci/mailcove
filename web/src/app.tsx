import { lazy, Suspense, useEffect } from 'react'
import { useTranslation } from 'react-i18next'
import { Redirect, Route, Switch, useLocation } from 'wouter-preact'
import { AppProvider, useApp } from './lib/app'
import { useQuery } from './lib/query'
import type { MessageSummary, SystemInfo } from './lib/types'
import { FeedbackProvider } from './components/ui/feedback'
import { ErrorNote, PageLoader } from './components/ui/basic'
import { Shell } from './components/layout/shell'
import { LoginPage } from './pages/login'
import { SetupPage } from './pages/setup'
import { SharePage } from './pages/share'
import { InboxPage } from './pages/inbox'
import { ProjectsPage } from './pages/projects'
import { NotFoundPage } from './pages/not-found'

// Advanced pages are loaded on demand so the simple inbox stays as light as possible.
const ComparePage = lazy(() => import('./pages/compare').then((m) => ({ default: m.ComparePage })))
const InboxesPage = lazy(() => import('./pages/inboxes').then((m) => ({ default: m.InboxesPage })))
const WebhooksPage = lazy(() => import('./pages/webhooks').then((m) => ({ default: m.WebhooksPage })))
const AutomationPage = lazy(() => import('./pages/automation').then((m) => ({ default: m.AutomationPage })))
const ProjectSettingsPage = lazy(() => import('./pages/project-settings').then((m) => ({ default: m.ProjectSettingsPage })))
const OverviewPage = lazy(() => import('./pages/overview').then((m) => ({ default: m.OverviewPage })))
const UsersPage = lazy(() => import('./pages/users').then((m) => ({ default: m.UsersPage })))
const AuditPage = lazy(() => import('./pages/audit').then((m) => ({ default: m.AuditPage })))
const AccountPage = lazy(() => import('./pages/account').then((m) => ({ default: m.AccountPage })))

export function App() {
  const system = useQuery<SystemInfo>('/system')
  const { t } = useTranslation()
  if (system.error)
    return (
      <div className="mx-auto max-w-md p-10">
        <ErrorNote message={t('errors.server_unreachable')} />
      </div>
    )
  if (!system.data) return <PageLoader />
  return (
    <AppProvider system={system.data}>
      <FeedbackProvider>
        <Switch>
          <Route path="/share/:token">{(p) => <SharePage token={p.token} />}</Route>
          <Route path="/login" component={LoginPage} />
          <Route path="/setup" component={SetupPage} />
          <Route>
            <AuthGate />
          </Route>
        </Switch>
      </FeedbackProvider>
    </AppProvider>
  )
}

function AuthGate() {
  const { me, meError, system, projects } = useApp()
  const [location] = useLocation()
  if (meError === 401) {
    const next = encodeURIComponent(location)
    return <Redirect to={system.auth.needs_setup ? '/setup' : `/login?next=${next}`} />
  }
  if (!me) return <PageLoader />
  const first = projects[0]
  return (
    <Shell>
      <Suspense fallback={<PageLoader />}>
      <Switch>
        <Route path="/">{first ? <Redirect to={`/p/${first.slug}`} replace /> : <ProjectsPage />}</Route>
        <Route path="/messages/:id">{(p) => <MessageRedirect id={p.id} />}</Route>
        <Route path="/p/:project" component={InboxPage} />
        <Route path="/p/:project/m/:message" component={InboxPage} />
        <Route path="/p/:project/overview" component={OverviewPage} />
        <Route path="/p/:project/compare" component={ComparePage} />
        <Route path="/p/:project/inboxes" component={InboxesPage} />
        <Route path="/p/:project/webhooks" component={WebhooksPage} />
        <Route path="/p/:project/automation" component={AutomationPage} />
        <Route path="/p/:project/settings" component={ProjectSettingsPage} />
        <Route path="/projects" component={ProjectsPage} />
        <Route path="/admin/users" component={UsersPage} />
        <Route path="/admin/audit" component={AuditPage} />
        <Route path="/account" component={AccountPage} />
        <Route component={NotFoundPage} />
      </Switch>
      </Suspense>
    </Shell>
  )
}

/** `/messages/:id` (links in API responses and webhooks) → the message inside its project. */
function MessageRedirect({ id }: { id: string }) {
  const message = useQuery<MessageSummary>(`/messages/${id}`)
  const { projects } = useApp()
  const [, navigate] = useLocation()
  useEffect(() => {
    const project = projects.find((p) => p.id === message.data?.project_id)
    if (project) navigate(`/p/${project.slug}/m/${id}`, { replace: true })
  }, [message.data, projects, id, navigate])
  if (message.error) return <NotFoundPage />
  return <PageLoader />
}
