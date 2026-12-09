import { useTranslation } from 'react-i18next'
import { useApp } from '../../lib/app'
import type { Credentials } from '../../lib/types'
import { CopyButton, CopyField, InfoNote } from '../ui/basic'

/** Host, port and (optionally) credentials, with a ready-to-paste `.env` snippet. */
export function SmtpSettings({ credentials, showEnv = true }: { credentials?: Credentials | null; showEnv?: boolean }) {
  const { system } = useApp()
  const { t } = useTranslation()
  const host = window.location.hostname || system.smtp.hostname
  const port = system.smtp.port ?? 1025
  const env = [
    `SMTP_HOST=${host}`,
    `SMTP_PORT=${port}`,
    credentials ? `SMTP_USERNAME=${credentials.username}` : null,
    credentials ? `SMTP_PASSWORD=${credentials.password}` : null,
    `SMTP_SECURE=${system.smtp.starttls ? 'starttls' : 'false'}`,
  ]
    .filter(Boolean)
    .join('\n')
  return (
    <div className="space-y-3">
      <div className="grid gap-3 sm:grid-cols-2">
        <div>
          <p className="label">{t('smtp.host')}</p>
          <CopyField value={host} />
        </div>
        <div>
          <p className="label">{t('smtp.port')}</p>
          <CopyField value={String(port)} />
        </div>
        {credentials && (
          <>
            <div>
              <p className="label">{t('smtp.username')}</p>
              <CopyField value={credentials.username} />
            </div>
            <div>
              <p className="label">{t('smtp.password')}</p>
              <CopyField value={credentials.password} secret />
            </div>
          </>
        )}
      </div>
      {system.smtp.tls_port && <p className="hint">{t('smtp.tlsPort', { port: system.smtp.tls_port })}</p>}
      {!credentials && <p className="hint">{system.smtp.require_auth ? t('smtp.authRequired') : t('smtp.authOptional')}</p>}
      {system.imap.port && (
        <p className="hint">
          {credentials ? t('smtp.imapCredentials', { port: system.imap.port }) : system.auth.enabled ? t('smtp.imapNeedsCredentials', { port: system.imap.port }) : t('smtp.imapLocal', { port: system.imap.port })}
        </p>
      )}
      {credentials && <InfoNote tone="amber">{t('smtp.passwordOnce')}</InfoNote>}
      {showEnv && (
        <div className="relative">
          <pre className="code">{env}</pre>
          <div className="absolute top-1.5 right-1.5">
            <CopyButton value={env} className="text-zinc-300 hover:bg-zinc-800 hover:text-white" />
          </div>
        </div>
      )}
    </div>
  )
}
