import type { PurchaseChipItem } from './PurchaseChip'
import { unitSilhouetteByName } from '../units/silhouettes'

type PurchaseBreakoutProps = {
  item: PurchaseChipItem | null
  qty: number
  canAdd: boolean
  busy?: boolean
  onAdjust: (delta: number) => void
}

/** Mobile type-4 quantity editor: name + − / qty / + (stepper slides right). */
export function PurchaseBreakout({
  item,
  qty,
  canAdd,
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

  const silhouette = item.glyph ? null : unitSilhouetteByName(item.name)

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
          <strong>{item.name}</strong>
          <span className="muted">{item.costLabel} each</span>
        </div>
      </div>
      <div className="purchase-breakout-stepper">
        <button
          type="button"
          aria-label={`Remove ${item.name}`}
          disabled={busy || qty === 0}
          onClick={() => onAdjust(-1)}
        >
          −
        </button>
        <strong className="purchase-breakout-qty" aria-label={`${item.name} count`}>
          {qty}
        </strong>
        <button
          type="button"
          aria-label={`Add ${item.name}`}
          disabled={busy || !canAdd}
          onClick={() => onAdjust(1)}
        >
          +
        </button>
      </div>
    </div>
  )
}
