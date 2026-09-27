import type { Geometry } from '../board/geometry'
import type { DockChipItem } from './DockChip'
import './DockChip.css'
import './DockBreakout.css'

type DockBreakoutProps = {
  geometry: Geometry
  item: DockChipItem | null
  qty: number
  canAdd: boolean
  /** When false, − is disabled. Defaults to `qty > 0`. */
  canRemove?: boolean
  /** Overrides chip name in the breakout title (e.g. "Infantry → Germany"). */
  title?: string
  busy?: boolean
  onAdjust: (delta: number) => void
}

/** Mobile type-4 quantity editor: name + − / qty / + (stepper slides right). */
export function DockBreakout({
  geometry,
  item,
  qty,
  canAdd,
  canRemove,
  title,
  busy = false,
  onAdjust,
}: DockBreakoutProps) {
  if (!item) {
    return (
      <div className="dock-breakout is-empty">
        <span className="muted">Tap a unit to adjust quantity</span>
      </div>
    )
  }

  const removable = canRemove ?? qty > 0
  const silhouette = item.glyph
    ? null
    : item.structureId !== undefined
      ? geometry.structureSilhouette(item.structureId)
      : item.unitId !== undefined
        ? geometry.unitSilhouette(item.unitId)
        : null
  const heading = title ?? item.name

  return (
    <div className="dock-breakout">
      <div className="dock-breakout-meta">
        {item.glyph ? (
          <span className="dock-chip-glyph" aria-hidden="true">
            {item.glyph}
          </span>
        ) : silhouette ? (
          <span
            className={
              silhouette.aspect === 2 ? 'dock-chip-icon dock-chip-icon-wide' : 'dock-chip-icon'
            }
            aria-hidden="true"
            dangerouslySetInnerHTML={{ __html: silhouette.svg }}
          />
        ) : null}
        <div className="dock-breakout-text">
          <strong>{heading}</strong>
          {item.costLabel ? <span className="muted">{item.costLabel} each</span> : null}
        </div>
      </div>
      <div className="dock-breakout-stepper">
        <button
          type="button"
          aria-label={`Remove ${heading}`}
          disabled={busy || !removable}
          onClick={() => onAdjust(-1)}
        >
          −
        </button>
        <strong className="dock-breakout-qty" aria-label={`${heading} count`}>
          {qty}
        </strong>
        <button
          type="button"
          aria-label={`Add ${heading}`}
          disabled={busy || !canAdd}
          onClick={() => onAdjust(1)}
        >
          +
        </button>
      </div>
    </div>
  )
}
