import { useTranslation } from 'react-i18next'
import { Link } from 'wouter-preact'
import { IconMoodSad } from '@tabler/icons-react'
import { EmptyState } from '../components/ui/basic'

export function NotFoundPage() {
  const { t } = useTranslation()
  return (
    <EmptyState
      icon={<IconMoodSad size={22} />}
      title={t('notFound.title')}
      description={t('notFound.description')}
      action={
        <Link href="/" className="btn btn-primary">
          {t('notFound.home')}
        </Link>
      }
    />
  )
}
