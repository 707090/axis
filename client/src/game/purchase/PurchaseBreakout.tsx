import type { PurchaseChipItem } from './PurchaseChip'
import { unitSilhouetteByName } from '../units/silhouettes'

type PurchaseBreakoutProps = {
  item: PurchaseChipItem | null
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
export function PurchaseBreakout({
  item,
  qty,
  canAdd,
  canRemove,
  title,
  busy = false,
  onAdjust,
}: PurchaseBreakoutProps) {
  if (!item) {
    return (
      <div className="purchase-breakout is-empty">
        <span className="muted">Tap a unit to adjust quantity</span>
      </div>
    )
  }

  const removable = canRemove ?? qty > 0
  const silhouette = item.glyph ? null : unitSilhouetteByName(item.name)
  const heading = title ?? item.name

  return (
    <div className="purchase-breakout">
      <div className="purchase-breakout-meta">
        {item.glyph ? (
          <span className="purchase-chip-glyph" aria-hidden="true">
            {item.glyph}
          </span>
        ) : silhouette ? (
          <span
            className={
              silhouette.aspect === 2
                ? 'purchase-chip-icon purchase-chip-icon-wide'
                : 'purchase-chip-icon'
            }
            aria-hidden="true"
            dangerouslySetInnerHTML={{ __html: silhouette.svg }}
          />
        ) : null}
        <div className="purchase-breakout-text">
          <strong>{heading}</strong>
          {item.costLabel ? <span className="muted">{item.costLabel} each</span> : null}
        </div>
      </div>
      <div className="purchase-breakout-stepper">
        <button
          type="button"
          aria-label={`Remove ${heading}`}
          disabled={busy || !removable}
          onClick={() => onAdjust(-1)}
        >
          −
        </button>
        <strong className="purchase-breakout-qty" aria-label={`${heading} count`}>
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
