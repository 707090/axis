import type { ReactNode } from 'react'
import './DockHeader.css'

export type DockHeaderProps = {
  title: string
  meta?: ReactNode
  onDone: () => void
}

/** Mobile-only header row (title + meta + Done) atop an expanded dock subview. */
export function DockHeader({ title, meta, onDone }: DockHeaderProps) {
  return (
    <div className="dock-header">
      <strong>{title}</strong>
      <span className="dock-meta">{meta}</span>
      <button type="button" className="dock-done" onClick={onDone}>
        Done
      </button>
    </div>
  )
}
