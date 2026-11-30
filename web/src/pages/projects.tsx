import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { Link } from 'wouter-preact'
import { IconFolderPlus, IconFolders } from '@tabler/icons-react'
import { useApp } from '../lib/app'
import { EmptyState, PageHeader } from '../components/ui/basic'
import { CreateProjectModal } from '../components/forms/forms'

export function ProjectsPage() {
  const { t } = useTranslation()
  const { projects, me } = useApp()
  const [create, setCreate] = useState(false)
  return (
    <div className="mx-auto max-w-6xl p-4 sm:p-6">
      <PageHeader
        icon={<IconFolders size={20} />}
        title={t('projects.title')}
        description={t('projects.description')}
        actions={
          me?.instance_admin && (
            <button type="button" className="btn btn-primary" onClick={() => setCreate(true)}>
              <IconFolderPlus size={16} /> {t('projects.new')}
            </button>
          )
        }
      />
      {projects.length === 0 ? (
        <div className="card">
          <EmptyState icon={<IconFolders size={22} />} title={t('projects.emptyTitle')} description={t('projects.emptyDescription')} />
        </div>
      ) : (
        <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
          {projects.map((p) => (
            <Link key={p.id} href={`/p/${p.slug}`} className="card card-interactive block p-5">
              <div className="flex items-center gap-3">
                <span className="flex size-10 items-center justify-center rounded-xl text-sm font-bold text-white" style={{ background: p.color }}>
                  {p.name.slice(0, 2).toUpperCase()}
                </span>
                <div className="min-w-0 flex-1">
                  <h3 className="truncate font-semibold">{p.name}</h3>
                  <p className="font-mono text-xs muted">{p.slug}</p>
                </div>
                {p.role && <span className="badge badge-gray">{t(`roles.${p.role}`)}</span>}
              </div>
              {p.description && <p className="mt-3 line-clamp-2 text-xs muted">{p.description}</p>}
              <div className="mt-4 flex gap-4 text-xs muted">
                <span>{t('projects.messages', { count: p.message_count })}</span>
                <span>{t('projects.unread', { count: p.unread_count })}</span>
                <span>{t('projects.inboxes', { count: p.inbox_count })}</span>
              </div>
            </Link>
          ))}
        </div>
      )}
      <CreateProjectModal open={create} onClose={() => setCreate(false)} />
    </div>
  )
}
