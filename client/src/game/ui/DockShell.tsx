import type { ReactNode } from 'react'
import './DockShell.css'

export type DockShellProps = {
  /** Subview-specific class prefix (e.g. 'purchase-dock'), kept for CSS/testing continuity. */
  className: string
  /** Boolean data attribute name (e.g. 'data-purchase-dock') set on the root, no value. */
  dataAttr: string
  compact: boolean
  expanded: boolean
  onExpandedChange: (expanded: boolean) => void
  collapseTitle: string
  /** Rendered inside the collapsed pill (progress bar, toolbar, pending chips, etc). */
  collapsedContent: ReactNode
  headerTitle: string
  headerMeta?: ReactNode
  /** Full expanded body. */
  children: ReactNode
}

/**
 * Shared collapse/expand chrome for bottom docks: a tap-to-open collapsed pill on
 * mobile, and an expanded body with a mobile-only header (title + meta + Done).
 */
export function DockShell({
  className,
  dataAttr,
  compact,
  expanded,
  onExpandedChange,
  collapseTitle,
  collapsedContent,
  headerTitle,
  headerMeta,
  children,
}: DockShellProps) {
  const dataAttrs = { [dataAttr]: '' }

  if (compact && !expanded) {
    return (
      <div
        className={`${className} dock-shell dock-shell-collapsed`}
        {...dataAttrs}
        role="button"
        tabIndex={0}
        title={collapseTitle}
        onClick={() => onExpandedChange(true)}
        onKeyDown={(e) => {
          if (e.key === 'Enter' || e.key === ' ') {
            e.preventDefault()
            onExpandedChange(true)
          }
        }}
      >
        {collapsedContent}
      </div>
    )
  }

  return (
    <div className={`${className} dock-shell`} {...dataAttrs}>
      {compact ? (
        <div className="dock-shell-header">
          <strong>{headerTitle}</strong>
          <span className="dock-shell-meta">{headerMeta}</span>
          <button type="button" className="dock-shell-done" onClick={() => onExpandedChange(false)}>
            Done
          </button>
        </div>
      ) : null}
      {children}
    </div>
  )
}
