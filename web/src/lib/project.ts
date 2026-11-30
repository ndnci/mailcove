import { useRoute } from 'wouter-preact'
import { useApp } from './app'
import type { Project } from './types'

/** Project selected in the URL (`/p/:project/...`), matched by slug or id. */
export function useCurrentProject(): Project | undefined {
  const { projects } = useApp()
  const [, params] = useRoute<{ project: string }>('/p/:project/*?')
  const key = params?.project
  if (!key) return undefined
  return projects.find((p) => p.slug === key || p.id === key)
}

export function projectPath(project: Project | undefined, suffix = ''): string {
  return project ? `/p/${project.slug}${suffix}` : '/'
}
