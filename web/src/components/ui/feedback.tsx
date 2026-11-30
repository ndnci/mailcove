import { createContext, useCallback, useContext, useRef, useState, type ReactNode } from 'react'
import { useTranslation } from 'react-i18next'
import { IconAlertTriangle, IconCircleCheck, IconInfoCircle, IconX } from '@tabler/icons-react'
import { ApiError } from '../../lib/api'
import { Modal } from './modal'
import { cx } from './basic'

type Tone = 'success' | 'error' | 'info'
interface Toast {
  id: number
  tone: Tone
  message: string
}
interface ConfirmRequest {
  title: string
  message: string
  confirmLabel?: string
  danger?: boolean
  resolve: (ok: boolean) => void
}

interface FeedbackApi {
  toast: (message: string, tone?: Tone) => void
  error: (err: unknown) => void
  confirm: (opts: Omit<ConfirmRequest, 'resolve'>) => Promise<boolean>
}

const FeedbackContext = createContext<FeedbackApi | null>(null)

export function useFeedback(): FeedbackApi {
  const ctx = useContext(FeedbackContext)
  if (!ctx) throw new Error('FeedbackProvider missing')
  return ctx
}

/** Translates an API error through `errors.<code>`, falling back to the server message. */
export function useErrorMessage() {
  const { t } = useTranslation()
  return (err: unknown) => {
    if (err instanceof ApiError) return t(`errors.${err.code}`, { defaultValue: err.message || t('errors.unknown') })
    return t('errors.unknown')
  }
}

export function FeedbackProvider({ children }: { children: ReactNode }) {
  const { t } = useTranslation()
  const [toasts, setToasts] = useState<Toast[]>([])
  const [confirmReq, setConfirmReq] = useState<ConfirmRequest | null>(null)
  const nextId = useRef(1)
  const errorMessage = useErrorMessage()

  const toast = useCallback((message: string, tone: Tone = 'success') => {
    const id = nextId.current++
    setToasts((list) => [...list.slice(-3), { id, tone, message }])
    setTimeout(() => setToasts((list) => list.filter((x) => x.id !== id)), tone === 'error' ? 6000 : 3500)
  }, [])
  const error = useCallback((err: unknown) => toast(errorMessage(err), 'error'), [toast, errorMessage])
  const confirm = useCallback((opts: Omit<ConfirmRequest, 'resolve'>) => new Promise<boolean>((resolve) => setConfirmReq({ ...opts, resolve })), [])
  const close = (ok: boolean) => {
    confirmReq?.resolve(ok)
    setConfirmReq(null)
  }

  const icons = { success: <IconCircleCheck size={18} className="text-emerald-500" />, error: <IconAlertTriangle size={18} className="text-red-500" />, info: <IconInfoCircle size={18} className="text-brand-500" /> }
  return (
    <FeedbackContext.Provider value={{ toast, error, confirm }}>
      {children}
      <div className="pointer-events-none fixed right-4 bottom-4 z-[60] flex w-80 flex-col gap-2" aria-live="polite">
        {toasts.map((x) => (
          <div key={x.id} className="pointer-events-auto flex items-start gap-2 rounded-xl border border-zinc-200 bg-white px-3 py-2.5 shadow-lg dark:border-zinc-700 dark:bg-zinc-900">
            {icons[x.tone]}
            <p className="flex-1 text-sm">{x.message}</p>
            <button type="button" className="muted hover:text-zinc-900 dark:hover:text-white" onClick={() => setToasts((l) => l.filter((y) => y.id !== x.id))} aria-label={t('common.close')}>
              <IconX size={14} />
            </button>
          </div>
        ))}
      </div>
      <Modal
        open={confirmReq !== null}
        onClose={() => close(false)}
        title={confirmReq?.title ?? ''}
        size="sm"
        footer={
          <>
            <button type="button" className="btn btn-default" onClick={() => close(false)}>
              {t('common.cancel')}
            </button>
            <button type="button" className={cx('btn', confirmReq?.danger ? 'btn-danger' : 'btn-primary')} onClick={() => close(true)} autoFocus>
              {confirmReq?.confirmLabel ?? t('common.confirm')}
            </button>
          </>
        }
      >
        <p className="muted">{confirmReq?.message}</p>
      </Modal>
    </FeedbackContext.Provider>
  )
}
