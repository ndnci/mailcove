import { useTranslation } from 'react-i18next'
import { IconChartBar } from '@tabler/icons-react'
import { useCurrentProject } from '../lib/project'
import { useQuery } from '../lib/query'
import { formatBytes, formatNumber } from '../lib/format'
import type { ProjectStats } from '../lib/types'
import { PageHeader, PageLoader, Section } from '../components/ui/basic'
import { SmtpSettings } from '../components/forms/smtp-settings'
import { NotFoundPage } from './not-found'

export function OverviewPage() {
  const { t } = useTranslation()
  const project = useCurrentProject()
  const stats = useQuery<ProjectStats>(project ? `/projects/${project.id}/stats` : null)
  if (!project) return <NotFoundPage />
  const s = stats.data
  const max = Math.max(1, ...(s?.hourly ?? [1]))
  return (
    <div className="mx-auto max-w-6xl space-y-6 p-4 sm:p-6">
      <PageHeader icon={<IconChartBar size={20} />} title={t('overview.title')} description={project.name} />
      {!s ? (
        <PageLoader />
      ) : (
        <>
          <div className="grid grid-cols-2 gap-4 lg:grid-cols-4">
            {[
              { label: t('overview.total'), value: formatNumber(s.total) },
              { label: t('overview.last24h'), value: formatNumber(s.last_24h) },
              { label: t('overview.unread'), value: formatNumber(s.unread) },
              { label: t('overview.storage'), value: formatBytes(s.size_bytes) },
            ].map((tile) => (
              <div key={tile.label} className="card p-4">
                <p className="text-xs muted">{tile.label}</p>
                <p className="mt-1 text-2xl font-semibold tracking-tight">{tile.value}</p>
              </div>
            ))}
          </div>
          <Section title={t('overview.activity')} description={t('overview.activityHint')}>
            <div className="flex h-36 items-end gap-1" role="img" aria-label={t('overview.activity')}>
              {s.hourly.map((v, i) => (
                <div key={i} className="group relative flex h-full flex-1 items-end" title={t('overview.hourTooltip', { count: v, hours: 23 - i })}>
                  <div className="w-full rounded-t bg-brand-500/80 transition group-hover:bg-brand-600" style={{ height: `${v ? Math.max(4, (v / max) * 100) : 0}%` }} />
                </div>
              ))}
            </div>
            <div className="mt-1 flex justify-between text-[11px] muted">
              <span>{t('overview.hoursAgo', { count: 24 })}</span>
              <span>{t('overview.now')}</span>
            </div>
          </Section>
          <div className="grid gap-6 lg:grid-cols-2">
            <Section title={t('overview.topSenders')}>
              {s.top_senders.length === 0 ? (
                <p className="muted">{t('overview.noData')}</p>
              ) : (
                <ul className="space-y-2">
                  {s.top_senders.map((x) => (
                    <li key={x.address} className="flex items-center gap-3 text-sm">
                      <span className="flex-1 truncate font-mono text-xs">{x.address}</span>
                      <span className="badge badge-gray">{x.count}</span>
                    </li>
                  ))}
                </ul>
              )}
            </Section>
            <Section title={t('overview.byInbox')}>
              <ul className="space-y-2">
                {s.inboxes.map((x) => (
                  <li key={x.slug} className="flex items-center gap-3 text-sm">
                    <span className="flex-1 truncate">{x.name}</span>
                    <span className="badge badge-gray">{x.count}</span>
                  </li>
                ))}
              </ul>
            </Section>
          </div>
          <Section title={t('overview.connect')}>
            <SmtpSettings />
          </Section>
        </>
      )}
    </div>
  )
}
