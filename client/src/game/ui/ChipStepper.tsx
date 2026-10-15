import type { ChipItem } from './Chip'
import { ChipIcon } from './ChipIcon'
import './Chip.css'
import './ChipStepper.css'

type ChipStepperProps = {
  item: ChipItem | null
  qty: number
  canAdd: boolean
  /** When false, − is disabled. Defaults to `qty > 0`. */
  canRemove?: boolean
  /** Overrides chip name in the breakout title (e.g. "Infantry → Germany"). */
  title?: string
  busy?: boolean
  onAdjust: (delta: number) => void
}

/** Mobile quantity editor: name + − / qty / + (stepper slides right). */
export function ChipStepper({
  item,
  qty,
  canAdd,
  canRemove = qty > 0,
  title = item?.name,
  busy = false,
  onAdjust,
}: ChipStepperProps) {
  if (!item) {
    return (
      <div className="chip-stepper is-empty">
        <span className="muted">Tap a unit to adjust quantity</span>
      </div>
    )
  }

  return (
    <div className="chip-stepper">
      <div className="chip-stepper-meta">
        <ChipIcon
          unitId={item.unitId}
          structureId={item.structureId}
        />
        <div className="chip-stepper-text">
          <strong>{title}</strong>
          {item.costLabel ? <span className="muted">{item.costLabel} each</span> : null}
        </div>
      </div>
      <div className="chip-stepper-stepper">
        <button
          type="button"
          aria-label={`Remove ${title}`}
          disabled={busy || !canRemove}
          onClick={() => onAdjust(-1)}
        >
          −
        </button>
        <strong className="chip-stepper-qty" aria-label={`${title} count`}>
          {qty}
        </strong>
        <button
          type="button"
          aria-label={`Add ${title}`}
          disabled={busy || !canAdd}
          onClick={() => onAdjust(1)}
        >
          +
        </button>
      </div>
    </div>
  )
}
