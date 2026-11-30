/**
 * Minimal query cache keyed by API path (stale-while-revalidate). It replaces a data-fetching
 * library to keep the bundle small: components subscribe to a key, `invalidate(prefix)` refetches
 * every subscribed key under that prefix (used by realtime events and after mutations).
 */
import { useCallback, useEffect, useState } from 'react'
import { api, ApiError } from './api'

interface Entry {
  data?: unknown
  error?: ApiError
  promise?: Promise<void>
  loadedAt?: number
}

const cache = new Map<string, Entry>()
const listeners = new Map<string, Set<() => void>>()

function notify(key: string) {
  listeners.get(key)?.forEach((l) => l())
}

function load(key: string): Promise<void> {
  const entry = cache.get(key) ?? {}
  if (entry.promise) return entry.promise
  const promise = api(key)
    .then((data) => {
      cache.set(key, { data, loadedAt: Date.now() })
    })
    .catch((error: ApiError) => {
      cache.set(key, { data: entry.data, error, loadedAt: Date.now() })
    })
    .finally(() => notify(key))
  cache.set(key, { ...entry, promise })
  return promise
}

export function invalidate(prefix: string) {
  for (const key of [...cache.keys()]) {
    if (!key.startsWith(prefix)) continue
    if (listeners.get(key)?.size) {
      const entry = cache.get(key)
      if (entry) delete entry.promise
      void load(key)
    } else {
      cache.delete(key)
    }
  }
}

export function setQueryData<T>(key: string, update: (old: T | undefined) => T) {
  const entry = cache.get(key) ?? {}
  cache.set(key, { ...entry, data: update(entry.data as T | undefined) })
  notify(key)
}

export interface QueryResult<T> {
  data: T | undefined
  error: ApiError | undefined
  loading: boolean
  refetch: () => Promise<void>
}

/** Subscribes to `key` (an API GET path). `null` disables the query. */
export function useQuery<T>(key: string | null): QueryResult<T> {
  const [, force] = useState(0)
  useEffect(() => {
    if (!key) return
    const set = listeners.get(key) ?? new Set()
    const rerender = () => force((n) => n + 1)
    set.add(rerender)
    listeners.set(key, set)
    const entry = cache.get(key)
    if (!entry || (!entry.promise && Date.now() - (entry.loadedAt ?? 0) > 2000)) void load(key)
    return () => {
      set.delete(rerender)
    }
  }, [key])
  const refetch = useCallback(async () => {
    if (!key) return
    const entry = cache.get(key)
    if (entry) delete entry.promise
    await load(key)
  }, [key])
  const entry = key ? cache.get(key) : undefined
  return {
    data: entry?.data as T | undefined,
    error: entry?.error,
    loading: Boolean(key) && entry?.data === undefined && !entry?.error,
    refetch,
  }
}
