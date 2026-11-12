import { useCallback, useEffect, useRef } from 'react'
import type { StructureId, UnitId } from '../api/types'
import type { GameConfig } from '../board/gameConfig'
import { ChipIcon } from './ChipIcon'
import './Chip.css'
import clsx from 'clsx'

export type ChipItem = {
  readonly id: string
  readonly name: string
  readonly costLabel: string
  /** Unit silhouette. Structure chips set `structureId` instead. */
  readonly unitId?: UnitId
  /** Structure silhouette. */
  readonly structureId?: StructureId
}

/** Build a unit chip; defaults `name` from the catalog. */
export function chipFromUnit(
  gameConfig: GameConfig,
  unitId: UnitId,
  opts: { readonly id: string; readonly costLabel: string; readonly name?: string },
): ChipItem {
  return {
    id: opts.id,
    name: opts.name ?? gameConfig.unitName(unitId),
    unitId,
    costLabel: opts.costLabel,
  }
}

/** Build a structure chip; defaults `name` from the catalog. */
export function chipFromStructure(
  gameConfig: GameConfig,
  structureId: StructureId,
  opts: { readonly id: string; readonly costLabel: string; readonly name?: string },
): ChipItem {
  return {
    id: opts.id,
    name: opts.name ?? gameConfig.structureName(structureId),
    structureId,
    costLabel: opts.costLabel,
  }
}

type ChipProps = {
  item: ChipItem
  qty: number
  canAdd: boolean
  /** When false, decrement gestures are ignored. Defaults to `qty > 0`. */
  canRemove?: boolean
  /** When false, chip is dimmed/dashed and ignores input. Defaults to true. */
  enabled?: boolean
  busy?: boolean
  /** Desktop gestures vs mobile focus. */
  mode: 'desktop' | 'mobile'
  focused?: boolean
  /** Overrides the default tooltip (enabled gesture hint / ineligible deploy copy). */
  title?: string
  onAdjust?: (delta: number) => void
  onFocus?: () => void
}

/**
 * Board-token style chip: silhouette + count.
 * Desktop: click / RMB / Shift+click / wheel / vertical drag.
 * Mobile: tap to focus only (quantity via breakout).
 */
export function Chip(props: ChipProps) {
  if (props.mode === 'mobile') {
    return MobileChip(props);
  } else {
    return DesktopChip(props);
  }
}


/**
 * Mobile: tap to focus only (quantity via breakout).
 */
export function MobileChip({
  item,
  qty,
  enabled = true,
  busy = false,
  focused = false,
  title = item.name,
  onFocus,
}: ChipProps) {
  return (
    <div className="chip-wrap" style={{ opacity: enabled ? 1 : 0.4 }} title={title}>
      <button
        type="button"
        className={clsx('chip', 'is-focusable',
          {
            'is-active': qty > 0 || focused,
          }
        )}
        disabled={busy || !enabled}
        data-focused={focused ? 'true' : undefined}
        title={title}
        onClick={() => {
          if (!enabled) return
          onFocus?.()
        }}
      >
        <ChipIcon
          unitId={item.unitId}
          structureId={item.structureId}
          fallback={item.name.slice(0, 3)}
        />
        <span className="chip-qty">{qty}</span>
      </button>
      <span className="chip-cost">{item.costLabel}</span>
    </div>
  )
  
}


/**
 * Desktop: left click, right click, wheel scroll, or vertical drag to adjust quantity.
 */
function DesktopChip({
  item,
  qty,
  canAdd,
  canRemove = qty > 0,
  enabled = true,
  busy = false,
  title = item.name,
  onAdjust
}: ChipProps) {
  const chipRef = useRef<HTMLButtonElement | null>(null)
  const drag = useRef<{ startY: number | null; moved: boolean }>({ startY: null, moved: false })

  const onWheelEvent = useCallback(
    (e: WheelEvent) => {
      e.preventDefault()
      e.stopPropagation()
      if (busy || !onAdjust || !enabled) return
      if (e.deltaY < 0 && canAdd) onAdjust(1)
      if (e.deltaY > 0 && canRemove) onAdjust(-1)
    },
    [busy, onAdjust, enabled, canAdd, canRemove]
  )

  useEffect(() => {
    const el = chipRef.current
    if (!el) return

    el.addEventListener('wheel', onWheelEvent, { passive: false })
    return () => {
      el.removeEventListener('wheel', onWheelEvent)
    }
  }, [onWheelEvent])

  return (
    <div
      className="chip-wrap"
      style={{ opacity: enabled ? 1 : 0.4 }}
      title={title}
    >
      <button
        ref={chipRef}
        className={clsx('chip',
          {
            'is-active': qty > 0
          }
        )}
        disabled={!enabled}
        style={{
          opacity: enabled ? (!canAdd && qty === 0 ? 0.45 : 1) : 0.4,
          touchAction: 'none',
        }}
        title={title}
        onClick={(e) => {
          e.preventDefault()
          if (busy || !onAdjust || !enabled || drag.current?.moved) return
          if (canAdd) {
            onAdjust(1)
          }
        }}
        onContextMenu={(e) => {
          // Cover the cost label too — browser menu must not win over −1.
          e.preventDefault()
          if (busy || !onAdjust || !enabled) return
          if (canRemove) onAdjust(-1)
        }}
        onPointerDown={(e) => {
          if (busy || !enabled) return
          e.currentTarget.setPointerCapture(e.pointerId)
          drag.current = { startY: e.clientY, moved: false }
        }}
        onPointerMove={(e) => {
          let { startY } = drag.current;
          if (startY === null || busy || !onAdjust || !enabled) return
          const dy = drag.current.startY! - e.clientY
          if (Math.abs(dy) < 12) return
          if (dy > 0 && canAdd) onAdjust(1)
          if (dy < 0 && canRemove) onAdjust(-1)
          drag.current = { startY: e.clientY, moved: true }
        }}
        onPointerUp={() => {
          drag.current.startY = null
        }}
        onPointerCancel={() => {
          drag.current = { startY: null, moved: false }
        }}
        onKeyDown={(e) => {
          if (busy || !onAdjust || !enabled) return
          if (e.key === 'Enter' || e.key === '+') {
            e.preventDefault()
            if (canAdd) onAdjust(1)
          } else if (e.key === '-' || e.key === '_') {
            e.preventDefault()
            if (canRemove) onAdjust(-1)
          }
        }}
      >
        <ChipIcon
          unitId={item.unitId}
          structureId={item.structureId}
          fallback={item.name.slice(0, 3)}
        />
        <span className="chip-qty">{qty}</span>
      </button>
      <span className="chip-cost">{item.costLabel}</span>
    </div>
  )
}

