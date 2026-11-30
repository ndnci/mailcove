/** Thin fetch wrapper: JSON in/out, CSRF header, typed errors carrying the server error code. */

export class ApiError extends Error {
  constructor(
    public status: number,
    public code: string,
    message: string,
    public details?: unknown,
  ) {
    super(message)
  }
}

export interface RequestOptions {
  method?: string
  body?: unknown
  /** Raw body (file uploads); sent as-is with `contentType`. */
  raw?: BodyInit
  contentType?: string
  signal?: AbortSignal
}

export const API_BASE = '/api/v1'

export async function api<T = unknown>(path: string, opts: RequestOptions = {}): Promise<T> {
  const headers: Record<string, string> = { 'X-Mailcove-Request': '1', Accept: 'application/json' }
  let body: BodyInit | undefined
  if (opts.raw !== undefined) {
    body = opts.raw
    if (opts.contentType) headers['Content-Type'] = opts.contentType
  } else if (opts.body !== undefined) {
    body = JSON.stringify(opts.body)
    headers['Content-Type'] = 'application/json'
  }
  let res: Response
  try {
    res = await fetch(API_BASE + path, { method: opts.method ?? 'GET', headers, body, credentials: 'same-origin', signal: opts.signal })
  } catch (e) {
    if ((e as Error).name === 'AbortError') throw e
    throw new ApiError(0, 'network', 'network error')
  }
  if (res.status === 204) return undefined as T
  const text = await res.text()
  const data = text ? safeJson(text) : undefined
  if (!res.ok) {
    const err = (data as { error?: { code?: string; message?: string; details?: unknown } } | undefined)?.error
    throw new ApiError(res.status, err?.code ?? `http_${res.status}`, err?.message ?? res.statusText, err?.details)
  }
  return data as T
}

function safeJson(text: string): unknown {
  try {
    return JSON.parse(text)
  } catch {
    return text
  }
}

export async function apiText(path: string): Promise<string> {
  const res = await fetch(API_BASE + path, { credentials: 'same-origin' })
  if (!res.ok) throw new ApiError(res.status, `http_${res.status}`, res.statusText)
  return res.text()
}
