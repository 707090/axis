import type { ReactNode } from 'react'

export type DockHeaderProps = {
  title: string
  meta?: ReactNode
  onDone: () => void
}

/** Mobile-only header row (title + meta + Done) atop an expanded dock subview. */
export function DockHeader({ title, meta, onDone }: DockHeaderProps) {
  return (
    <div className="dock-shell-header">
      <strong>{title}</strong>
      <span className="dock-shell-meta">{meta}</span>
      <button type="button" className="dock-shell-done" onClick={onDone}>
        Done
      </button>
    </div>
  )
}
