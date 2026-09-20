import type { ReactNode } from 'react'
import './DockProgressBar.css'

export type DockProgressBarProps = {
  leftLabel: ReactNode
  rightLabel: ReactNode
  /** Fill width 0–100. */
  percent: number
  className?: string
}

/** Shared labels + fill bar used by purchase and mobilization docks. */
export function DockProgressBar({ leftLabel, rightLabel, percent, className }: DockProgressBarProps) {
  const pct = Math.max(0, Math.min(100, percent))
  const rootClass = className ? `dock-progress-bar ${className}` : 'dock-progress-bar'
  return (
    <div className={rootClass}>
      <div className="dock-progress-bar-labels">
        <span>{leftLabel}</span>
        <span>{rightLabel}</span>
      </div>
      <div className="dock-progress-bar-track" aria-hidden="true">
        <i style={{ width: `${pct}%` }} />
      </div>
    </div>
  )
}
