import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

/** Mailcove version shown in the navigation, read from the Cargo workspace so it never drifts. */
export function getMailcoveVersion(): string {
  const path = fileURLToPath(new URL('../../../Cargo.toml', import.meta.url))
  return /^version\s*=\s*"([^"]+)"/m.exec(readFileSync(path, 'utf8'))?.[1] ?? 'dev'
}
