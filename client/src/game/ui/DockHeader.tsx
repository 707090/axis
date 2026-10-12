import type { ReactNode } from 'react'
import './DockHeader.css'

export type DockHeaderProps = {
  title: string
  meta?: ReactNode
  onCollapse: () => void
}

/** Mobile-only header row; the whole row collapses the expanded dock. */
export function DockHeader({ title, meta, onCollapse }: DockHeaderProps) {
  return (
    <button
      type="button"
      className="dock-header"
      aria-expanded="true"
      aria-label={`Collapse ${title}`}
      onClick={onCollapse}
    >
      <strong>{title}</strong>
      <span className="dock-meta">{meta}</span>
      <span className="dock-header-caret" aria-hidden="true">
        ▾
      </span>
    </button>
  )
}
