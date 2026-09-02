import './UnitCountStepperList.css'

export type UnitCountRow = {
  id: string
  name: string
  detail?: string
  count: number
  max: number
}

type UnitCountStepperListProps = {
  rows: UnitCountRow[]
  busy?: boolean
  onAdjust: (id: string, delta: number) => void
  className?: string
}

export function UnitCountStepperList({
  rows,
  busy = false,
  onAdjust,
  className,
}: UnitCountStepperListProps) {
  const listClassName = className
    ? `unit-stepper-list ${className}`
    : 'unit-stepper-list'

  return (
    <ul className={listClassName}>
      {rows.map((row) => {
        const canDecrease = row.count > 0
        const canIncrease = row.count < row.max

        return (
          <li key={row.id} className="unit-stepper-row">
            <span className="unit-stepper-label">
              <span className="unit-stepper-name">{row.name}</span>
              {row.detail ? (
                <span className="unit-stepper-detail muted">{row.detail}</span>
              ) : null}
            </span>
            <div className="unit-stepper-controls">
              <button
                type="button"
                className="unit-stepper-step"
                aria-label={`Remove ${row.name}`}
                disabled={busy || !canDecrease}
                onClick={() => onAdjust(row.id, -1)}
              >
                −
              </button>
              <span className="unit-stepper-count" aria-label={`${row.name} count`}>
                {row.count}
              </span>
              <button
                type="button"
                className="unit-stepper-step"
                aria-label={`Add ${row.name}`}
                disabled={busy || !canIncrease}
                onClick={() => onAdjust(row.id, 1)}
              >
                +
              </button>
            </div>
          </li>
        )
      })}
    </ul>
  )
}
