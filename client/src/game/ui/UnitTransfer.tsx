import type { ReactNode } from 'react'
import clsx from 'clsx'
import { Chip, type ChipItem } from './Chip'
import { ChipStepper } from './ChipStepper'
import { usePortraitLayout } from './useMediaQuery'
import './UnitTransfer.css'

/** Per-tray chip: eligibility + tooltip for one side of a pair. */
export type UnitTransferChip = {
  canAdd: boolean
  canRemove: boolean
  /** When false, chip is dimmed and ignores input. Defaults to true. */
  enabled?: boolean
  /** Chip tooltip (e.g. moved-lock copy). */
  title?: string
}

/**
 * One logical unit identity shown as two chips (from qty | to qty).
 * `from` / `to` carry tray-specific canAdd/canRemove/enabled/title.
 */
export type UnitTransferChipPair = {
  id: string
  item: ChipItem
  fromQty: number
  toQty: number
  from: UnitTransferChip
  to: UnitTransferChip
}

export type UnitTransferProps = {
  fromLabel: ReactNode
  toLabel: ReactNode
  toMeta?: ReactNode
  pairs: readonly UnitTransferChipPair[]
  compact: boolean
  busy?: boolean
  focusedId: string | null
  onFocusedIdChange: (id: string | null) => void
  onAdjust: (id: string, delta: number) => void
  stepperTitle?: string
  className?: string
}

/**
 * Dual-tray unit transfer: left-click / + moves from→to, right-click / − reverses.
 * Gestures are not inverted by tray. Stacks when compact + portrait; ChipStepper
 * always shown in compact.
 */
export function UnitTransfer({
  fromLabel,
  toLabel,
  toMeta,
  pairs,
  compact,
  busy = false,
  focusedId,
  onFocusedIdChange,
  onAdjust,
  stepperTitle,
  className,
}: UnitTransferProps) {
  const portrait = usePortraitLayout()
  const stacked = compact && portrait
  const chipMode = compact ? 'mobile' : 'desktop'
  const focusPair = pairs.find((pair) => pair.id === focusedId) ?? null

  function toggleFocus(id: string) {
    onFocusedIdChange(focusedId === id ? null : id)
  }

  return (
    <div className={clsx('unit-transfer', className)}>
      <div className={clsx('unit-transfer-trays', { 'is-stacked': stacked })}>
        <div className="unit-transfer-tray">
          <div className="unit-transfer-label">{fromLabel}</div>
          <div className="unit-transfer-chips">
            {pairs.map((pair) => {
              const fromEnabled = pair.from.enabled !== false
              return (
                <Chip
                  key={`from-${pair.id}`}
                  item={pair.item}
                  qty={pair.fromQty}
                  canAdd={pair.from.canAdd}
                  canRemove={pair.from.canRemove}
                  enabled={fromEnabled}
                  busy={busy}
                  mode={chipMode}
                  focused={focusedId === pair.id}
                  title={pair.from.title}
                  onAdjust={chipMode === 'desktop' ? (delta) => onAdjust(pair.id, delta) : undefined}
                  onFocus={chipMode === 'mobile' ? () => toggleFocus(pair.id) : undefined}
                />
              )
            })}
          </div>
        </div>

        <div className="unit-transfer-tray-divider" aria-hidden="true" />

        <div className="unit-transfer-tray">
          <div className="unit-transfer-label-row">
            <span className="unit-transfer-label">{toLabel}</span>
            {toMeta != null ? <span className="dock-meta">{toMeta}</span> : null}
          </div>
          <div className="unit-transfer-chips">
            {pairs
              .filter((pair) => pair.toQty > 0)
              .map((pair) => {
                const toEnabled = pair.to.enabled !== false
                return (
                  <Chip
                    key={`to-${pair.id}`}
                    item={pair.item}
                    qty={pair.toQty}
                    canAdd={pair.to.canAdd}
                    canRemove={pair.to.canRemove}
                    enabled={toEnabled}
                    busy={busy}
                    mode={chipMode}
                    focused={focusedId === pair.id}
                    title={pair.to.title}
                    onAdjust={
                      chipMode === 'desktop' ? (delta) => onAdjust(pair.id, delta) : undefined
                    }
                    onFocus={chipMode === 'mobile' ? () => toggleFocus(pair.id) : undefined}
                  />
                )
              })}
          </div>
        </div>
      </div>

      {compact && (focusedId === null || focusPair !== null) ? (
        <ChipStepper
          item={focusPair ? { ...focusPair.item, costLabel: '' } : null}
          title={stepperTitle}
          qty={focusPair?.toQty ?? 0}
          canAdd={focusPair?.from.canAdd ?? false}
          canRemove={focusPair?.to.canRemove ?? false}
          busy={busy}
          onAdjust={(delta) => {
            if (!focusPair) return
            onAdjust(focusPair.id, delta)
          }}
        />
      ) : null}
    </div>
  )
}
