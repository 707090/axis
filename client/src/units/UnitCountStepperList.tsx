import { useState } from 'react'
import './UnitCountStepperList.css'

export type UnitCountItem = {
  readonly id: string
  readonly name: string
  readonly detail?: string
  max: number
  initialCount?: number
}

type UnitCountStepperListProps = {
  items: readonly UnitCountItem[]
  busy?: boolean
  onChange?: (counts: Record<string, number>) => void
  className?: string
}

export function UnitCountStepperList({
  items,
  busy = false,
  onChange,
  className,
}: UnitCountStepperListProps) {
  const [counts, setCounts] = useState<Record<string, number>>(() =>
    Object.fromEntries(
      items.map((item) => [item.id, item.initialCount ?? 0]),
    ),
  )

  function adjust(id: string, delta: number) {
    const item = items.find((entry) => entry.id === id)
    if (!item) return

    setCounts((prev) => {
      const current = prev[id] ?? item.initialCount ?? 0
      const nextCount = Math.max(0, Math.min(item.max, current + delta))
      if (nextCount === current) return prev

      const nextCounts = { ...prev, [id]: nextCount }
      onChange?.(nextCounts)
      return nextCounts
    })
  }

  const listClassName = className
    ? `unit-stepper-list ${className}`
    : 'unit-stepper-list'

  return (
    <ul className={listClassName}>
      {items.map((item) => {
        const count = counts[item.id] ?? item.initialCount ?? 0
        const canDecrease = count > 0
        const canIncrease = count < item.max

        return (
          <li key={item.id} className="unit-stepper-row">
            <span className="unit-stepper-label">
              <span className="unit-stepper-name">{item.name}</span>
              {item.detail ? (
                <span className="unit-stepper-detail muted">{item.detail}</span>
              ) : null}
            </span>
            <div className="unit-stepper-controls">
              <button
                type="button"
                className="unit-stepper-step"
                aria-label={`Remove ${item.name}`}
                disabled={busy || !canDecrease}
                onClick={() => adjust(item.id, -1)}
              >
                −
              </button>
              <span className="unit-stepper-count" aria-label={`${item.name} count`}>
                {count}
              </span>
              <button
                type="button"
                className="unit-stepper-step"
                aria-label={`Add ${item.name}`}
                disabled={busy || !canIncrease}
                onClick={() => adjust(item.id, 1)}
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
