import { useEffect, useRef, useState, type ReactNode } from 'react'
import { cx } from './basic'

/** Dropdown menu: closes on outside click, Escape, or item activation. */
export function Menu({ trigger, children, align = 'end', label }: { trigger: ReactNode; children: ReactNode; align?: 'start' | 'end'; label: string }) {
  const [open, setOpen] = useState(false)
  const ref = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (!open) return
    const onDown = (e: MouseEvent) => {
      if (!ref.current?.contains(e.target as Node)) setOpen(false)
    }
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && setOpen(false)
    document.addEventListener('mousedown', onDown)
    document.addEventListener('keydown', onKey)
    return () => {
      document.removeEventListener('mousedown', onDown)
      document.removeEventListener('keydown', onKey)
    }
  }, [open])
  return (
    <div className="relative" ref={ref}>
      <button type="button" className="contents" aria-haspopup="menu" aria-expanded={open} aria-label={label} onClick={() => setOpen(!open)}>
        {trigger}
      </button>
      {open && (
        <div
          role="menu"
          onClick={() => setOpen(false)}
          className={cx(
            'absolute z-40 mt-1.5 min-w-52 rounded-xl border border-zinc-200 bg-white p-1 shadow-xl dark:border-zinc-700 dark:bg-zinc-900',
            align === 'end' ? 'right-0' : 'left-0',
          )}
        >
          {children}
        </div>
      )}
    </div>
  )
}

export function MenuItem({ icon, children, onClick, href, danger, external }: { icon?: ReactNode; children: ReactNode; onClick?: () => void; href?: string; danger?: boolean; external?: boolean }) {
  const className = cx(
    'flex w-full cursor-pointer items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-sm',
    danger ? 'text-red-600 hover:bg-red-50 dark:text-red-400 dark:hover:bg-red-950' : 'hover:bg-zinc-100 dark:hover:bg-zinc-800',
  )
  if (href)
    return (
      <a role="menuitem" href={href} className={className} target={external ? '_blank' : undefined} rel={external ? 'noreferrer' : undefined}>
        {icon}
        {children}
      </a>
    )
  return (
    <button role="menuitem" type="button" className={className} onClick={onClick}>
      {icon}
      {children}
    </button>
  )
}

export function MenuLabel({ children }: { children: ReactNode }) {
  return <div className="truncate px-2.5 pt-1.5 pb-1 text-xs muted">{children}</div>
}

export function MenuDivider() {
  return <div className="my-1 border-t divider" />
}
