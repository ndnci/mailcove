/** API types (mirrors the server DTOs). */

export type ProjectRole = 'viewer' | 'member' | 'admin'
export type UiMode = 'simple' | 'advanced'

export interface SystemInfo {
  name: string
  version: string
  mode: 'local' | 'staging'
  auth: { enabled: boolean; password_login: boolean; needs_setup: boolean; oidc: { display_name: string } | null }
  smtp: { hostname: string; port: number | null; tls_port: number | null; starttls: boolean; require_auth: boolean; max_message_size: number }
  imap: { enabled: boolean; port: number | null; tls_port: number | null; starttls: boolean }
  ui: { default_mode: UiMode; docs_url: string }
  public_url: string
  demo: boolean
}

export interface User {
  id: string
  email: string
  name: string
  role: 'admin' | 'member'
  disabled: boolean
  has_password: boolean
  sso: boolean
  ui_mode: UiMode
  locale: string
  created_at: string
  last_login_at: string | null
}

export interface Project {
  id: string
  slug: string
  name: string
  description: string
  color: string
  retention_hours: number | null
  max_messages: number | null
  created_at: string
  role: ProjectRole | null
  message_count: number
  unread_count: number
  inbox_count: number
}

export interface Me {
  kind: 'local' | 'session' | 'user_token' | 'project_token'
  user: User | null
  name: string
  email: string
  instance_admin: boolean
  ui_mode: UiMode
  projects: Project[]
}

export interface EmailAddress {
  name: string
  address: string
}

export interface MessageSummary {
  id: string
  project_id: string
  inbox_id: string
  message_id: string
  subject: string
  from: EmailAddress | null
  to: EmailAddress[]
  cc: EmailAddress[]
  bcc: EmailAddress[]
  envelope_from: string
  envelope_to: string[]
  snippet: string
  size: number
  attachment_count: number
  has_html: boolean
  is_read: boolean
  is_starred: boolean
  tags: string[]
  sent_at: string | null
  received_at: string
  /** IMAP folder: `INBOX` for captured mail. */
  folder: string
  uid: number
}

/** IMAP folder holding messages, with its counts. */
export interface Folder {
  name: string
  message_count: number
  unread_count: number
}

export interface Attachment {
  index: number
  filename: string
  content_type: string
  size: number
  content_id: string | null
  inline: boolean
  url: string
}

export interface MessageDetail extends MessageSummary {
  reply_to: EmailAddress[]
  headers: { name: string; value: string }[]
  text: string | null
  html: string | null
  attachments: Attachment[]
  links: string[]
  codes: string[]
  remote_addr: string
  smtp_username: string | null
  urls: { raw: string; html: string; ui: string }
}

export interface MessagePage {
  items: MessageSummary[]
  total: number
  unread: number
  next_cursor: string | null
}

export interface Simulation {
  enabled: boolean
  latency_ms: number
  latency_jitter_ms: number
  reject_rate: number
  reject_code: number
  reject_message: string
  disconnect_rate: number
  quota_per_hour: number
  max_size: number
  reject_recipients: string[]
  tempfail_recipients: string[]
}

export interface Inbox {
  id: string
  project_id: string
  slug: string
  name: string
  kind: 'default' | 'standard' | 'temporary'
  smtp_username: string | null
  has_smtp_password: boolean
  recipient_patterns: string[]
  simulation: Simulation
  expires_at: string | null
  created_at: string
  message_count: number
  unread_count: number
}

export interface Credentials {
  username: string
  password: string
}

export interface WebhookFilter {
  to?: string | null
  from?: string | null
  subject_contains?: string | null
  tags: string[]
}

export interface Webhook {
  id: string
  project_id: string
  inbox_id: string | null
  name: string
  url: string
  secret: string
  filter: WebhookFilter
  batch_size: number
  batch_window_ms: number
  include_raw: boolean
  include_attachments: boolean
  enabled: boolean
  created_at: string
}

export interface Delivery {
  id: string
  webhook_id: string
  event: string
  message_ids: string[]
  status: 'pending' | 'success' | 'failed'
  attempts: number
  response_status: number | null
  error: string | null
  duration_ms: number | null
  created_at: string
  next_attempt_at: string | null
}

export interface Token {
  id: string
  name: string
  prefix: string
  user_id: string | null
  project_id: string | null
  role: ProjectRole
  created_at: string
  last_used_at: string | null
  expires_at: string | null
}

export interface Member {
  user_id: string
  email: string
  name: string
  role: ProjectRole
}

export interface Share {
  id: string
  message_id: string
  created_by: string | null
  created_at: string
  expires_at: string
}

export interface AuditEntry {
  id: string
  actor: string
  action: string
  target: string
  project_id: string | null
  ip: string
  created_at: string
}

export interface ProjectStats {
  total: number
  unread: number
  size_bytes: number
  with_attachments: number
  last_24h: number
  hourly: number[]
  top_senders: { address: string; count: number }[]
  inboxes: { slug: string; name: string; count: number }[]
}

export interface DiffLine {
  tag: 'equal' | 'insert' | 'delete'
  old_line: number | null
  new_line: number | null
  value: string
}

export interface FieldChange {
  field: string
  left: string
  right: string
}

export interface Comparison {
  left: MessageSummary
  right: MessageSummary
  result: {
    identical: boolean
    similarity: number
    fields: FieldChange[]
    headers: FieldChange[]
    text: DiffLine[]
    html: DiffLine[]
    links_added: string[]
    links_removed: string[]
  }
}
