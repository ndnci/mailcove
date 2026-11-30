import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { IconShare, IconTrash } from '@tabler/icons-react'
import { api } from '../../lib/api'
import { invalidate, useQuery } from '../../lib/query'
import { formatRelative } from '../../lib/format'
import type { Share } from '../../lib/types'
import { CopyField, Field, InfoNote } from '../ui/basic'
import { Modal } from '../ui/modal'
import { useFeedback } from '../ui/feedback'

const EXPIRY = [1, 24, 72, 168, 720]

/** Creates expiring read-only links to a message and lists active ones. */
export function ShareModal({ open, onClose, messageId }: { open: boolean; onClose: () => void; messageId: string }) {
  const { t } = useTranslation()
  const { error } = useFeedback()
  const shares = useQuery<Share[]>(open ? `/messages/${messageId}/shares` : null)
  const [hours, setHours] = useState(24)
  const [url, setUrl] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  const create = async () => {
    setBusy(true)
    try {
      const res = await api<{ url: string }>(`/messages/${messageId}/shares`, { method: 'POST', body: { expires_in_hours: hours } })
      setUrl(res.url)
      invalidate(`/messages/${messageId}/shares`)
    } catch (e) {
      error(e)
    } finally {
      setBusy(false)
    }
  }
  const revoke = async (id: string) => {
    await api(`/messages/${messageId}/shares/${id}`, { method: 'DELETE' }).catch(error)
    invalidate(`/messages/${messageId}/shares`)
  }
  const close = () => {
    setUrl(null)
    onClose()
  }
  return (
    <Modal open={open} onClose={close} title={t('share.title')} icon={<IconShare size={18} />}>
      <div className="space-y-4">
        <p className="muted">{t('share.description')}</p>
        {url ? (
          <>
            <CopyField value={url} />
            <InfoNote tone="amber">{t('share.once')}</InfoNote>
          </>
        ) : (
          <div className="flex items-end gap-2">
            <div className="flex-1">
              <Field label={t('share.expiresIn')}>
                <select className="input" value={hours} onChange={(e) => setHours(Number(e.currentTarget.value))}>
                  {EXPIRY.map((h) => (
                    <option key={h} value={h}>
                      {t('share.hours', { count: h })}
                    </option>
                  ))}
                </select>
              </Field>
            </div>
            <button type="button" className="btn btn-primary" onClick={create} disabled={busy}>
              {t('share.create')}
            </button>
          </div>
        )}
        {(shares.data?.length ?? 0) > 0 && (
          <div>
            <p className="label">{t('share.active')}</p>
            <ul className="divide-y rounded-lg border divider">
              {shares.data!.map((s) => (
                <li key={s.id} className="flex items-center gap-2 px-3 py-2 text-xs">
                  <span className="flex-1">{t('share.expires', { when: formatRelative(s.expires_at) })}</span>
                  <span className="muted">{s.created_by}</span>
                  <button type="button" className="btn btn-sm btn-icon btn-danger-ghost" onClick={() => revoke(s.id)} aria-label={t('share.revoke')} title={t('share.revoke')}>
                    <IconTrash size={14} />
                  </button>
                </li>
              ))}
            </ul>
          </div>
        )}
      </div>
    </Modal>
  )
}
