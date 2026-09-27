import { useEffect, useRef, useState } from 'react'
import type { StructureId, UnitId } from '../api/types'
import type { GameConfig } from '../board/gameConfig'
import type { Geometry } from '../board/geometry'
import { ChipIcon } from './ChipIcon'
import './Chip.css'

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
  geometry: Geometry
  item: ChipItem
  qty: number
  canAdd: boolean
  /** When false, decrement gestures are ignored. Defaults to `qty > 0`. */
  canRemove?: boolean
  /** When false, chip is dimmed/dashed and ignores input. Defaults to true. */
  enabled?: boolean
  busy?: boolean
  /** Desktop type-5 gestures vs mobile type-4 focus. */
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
export function Chip({
  geometry,
  item,
  qty,
  canAdd,
  canRemove,
  enabled = true,
  busy = false,
  mode,
  focused = false,
  title,
  onAdjust,
  onFocus,
}: ChipProps) {
  const active = qty > 0
  const removable = canRemove ?? qty > 0
  const chipRef = useRef<HTMLDivElement | null>(null)
  const wheelRef = useRef({ qty, canAdd, canRemove: removable, busy, enabled, onAdjust })
  wheelRef.current = { qty, canAdd, canRemove: removable, busy, enabled, onAdjust }
  const [drag, setDrag] = useState<{ y: number; moved: boolean } | null>(null)
  const dragRef = useRef(drag)
  dragRef.current = drag

  useEffect(() => {
    if (mode !== 'desktop') return
    const el = chipRef.current
    if (!el) return
    const onWheel = (e: WheelEvent) => {
      e.preventDefault()
      e.stopPropagation()
      const {
        canAdd: addable,
        canRemove: removableNow,
        busy: isBusy,
        enabled: isEnabled,
        onAdjust: adjust,
      } = wheelRef.current
      if (isBusy || !adjust || !isEnabled) return
      if (e.deltaY < 0 && addable) adjust(1)
      if (e.deltaY > 0 && removableNow) adjust(-1)
    }
    el.addEventListener('wheel', onWheel, { passive: false })
    return () => el.removeEventListener('wheel', onWheel)
  }, [mode])

  const defaultTitle = enabled
    ? mode === 'mobile'
      ? item.name
      : `${item.name}: click +1 · right-click −1 · scroll/drag · ${item.costLabel}`
    : `${item.name} can’t deploy here`
  const tip = title ?? defaultTitle
  const chipClass = [
    'chip',
    active || (mode === 'mobile' && focused) ? 'is-active' : '',
    mode === 'mobile' ? 'is-focusable' : '',
    enabled ? '' : 'is-disabled',
  ]
    .filter(Boolean)
    .join(' ')

  const body = (
    <>
      <ChipIcon
        geometry={geometry}
        unitId={item.unitId}
        structureId={item.structureId}
        fallback={item.name.slice(0, 3)}
      />
      <span className="chip-qty">{qty}</span>
    </>
  )

  if (mode === 'mobile') {
    return (
      <div className="chip-wrap" style={{ opacity: enabled ? 1 : 0.4 }}>
        <button
          type="button"
          className={chipClass}
          data-focused={focused ? 'true' : undefined}
          title={tip}
          disabled={busy || !enabled}
          onClick={() => {
            if (!enabled) return
            onFocus?.()
          }}
        >
          {body}
        </button>
        <span className="chip-cost">{item.costLabel}</span>
      </div>
    )
  }

  return (
    <div className="chip-wrap" style={{ opacity: enabled ? 1 : 0.4 }}>
      <div
        ref={chipRef}
        role="button"
        tabIndex={busy || !enabled ? -1 : 0}
        className={chipClass}
        style={{
          opacity: enabled ? (!canAdd && qty === 0 ? 0.45 : 1) : 0.4,
          cursor: enabled ? 'pointer' : 'not-allowed',
          touchAction: 'none',
        }}
        title={tip}
        onClick={(e) => {
          e.preventDefault()
          if (busy || !onAdjust || !enabled) return
          if (drag?.moved) return
          if (e.shiftKey) {
            if (removable) onAdjust(-1)
          } else if (canAdd) {
            onAdjust(1)
          }
        }}
        onContextMenu={(e) => {
          e.preventDefault()
          if (busy || !onAdjust || !enabled) return
          if (removable) onAdjust(-1)
        }}
        onPointerDown={(e) => {
          if (busy || !enabled) return
          ;(e.target as HTMLElement).setPointerCapture?.(e.pointerId)
          setDrag({ y: e.clientY, moved: false })
        }}
        onPointerMove={(e) => {
          const d = dragRef.current
          if (!d || busy || !onAdjust || !enabled) return
          const dy = d.y - e.clientY
          if (Math.abs(dy) < 12) return
          if (dy > 0 && canAdd) onAdjust(1)
          if (dy < 0 && removable) onAdjust(-1)
          setDrag({ y: e.clientY, moved: true })
        }}
        onPointerUp={() => {
          window.setTimeout(() => setDrag(null), 0)
        }}
        onKeyDown={(e) => {
          if (busy || !onAdjust || !enabled) return
          if (e.key === 'Enter' || e.key === '+') {
            e.preventDefault()
            if (canAdd) onAdjust(1)
          } else if (e.key === '-' || e.key === '_') {
            e.preventDefault()
            if (removable) onAdjust(-1)
          }
        }}
      >
        {body}
      </div>
      <span className="chip-cost">{item.costLabel}</span>
    </div>
  )
}
