import { useTranslation } from 'react-i18next'
import { IconHistory } from '@tabler/icons-react'
import { useApp } from '../lib/app'
import { useQuery } from '../lib/query'
import { formatDateTime } from '../lib/format'
import type { AuditEntry } from '../lib/types'
import { EmptyState, PageHeader, PageLoader } from '../components/ui/basic'
import { NotFoundPage } from './not-found'

export function AuditPage() {
  const { t } = useTranslation()
  const { me, projects } = useApp()
  const entries = useQuery<AuditEntry[]>(me?.instance_admin ? '/audit?limit=200' : null)
  if (!me?.instance_admin) return <NotFoundPage />
  const projectName = (id: string | null) => projects.find((p) => p.id === id)?.name ?? ''
  return (
    <div className="mx-auto max-w-6xl p-4 sm:p-6">
      <PageHeader icon={<IconHistory size={20} />} title={t('audit.title')} description={t('audit.description')} />
      {!entries.data ? (
        <PageLoader />
      ) : entries.data.length === 0 ? (
        <div className="card">
          <EmptyState icon={<IconHistory size={22} />} title={t('audit.empty')} />
        </div>
      ) : (
        <div className="card overflow-x-auto">
          <table className="table">
            <thead>
              <tr>
                <th>{t('audit.when')}</th>
                <th>{t('audit.actor')}</th>
                <th>{t('audit.action')}</th>
                <th>{t('audit.target')}</th>
                <th>{t('audit.ip')}</th>
              </tr>
            </thead>
            <tbody>
              {entries.data.map((e) => (
                <tr key={e.id}>
                  <td className="text-xs whitespace-nowrap">{formatDateTime(e.created_at)}</td>
                  <td className="text-xs">{e.actor}</td>
                  <td>
                    <span className="badge badge-gray font-mono">{t(`audit.actions.${e.action}`, { defaultValue: e.action })}</span>
                  </td>
                  <td className="text-xs">
                    {e.target}
                    {e.project_id && <span className="muted"> · {projectName(e.project_id)}</span>}
                  </td>
                  <td className="font-mono text-xs muted">{e.ip}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  )
}
