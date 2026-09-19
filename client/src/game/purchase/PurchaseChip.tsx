import { useEffect, useRef, useState } from 'react'
import { unitSilhouetteByName } from '../units/silhouettes'

export type PurchaseChipItem = {
  readonly id: string
  readonly name: string
  readonly costLabel: string
  readonly wide?: boolean
  /** When set, render this instead of a unit silhouette (e.g. structure abbrev). */
  readonly glyph?: string
}

type PurchaseChipProps = {
  item: PurchaseChipItem
  qty: number
  canAdd: boolean
  busy?: boolean
  /** Desktop type-5 gestures vs mobile type-4 focus. */
  mode: 'desktop' | 'mobile'
  focused?: boolean
  onAdjust?: (delta: number) => void
  onFocus?: () => void
}

/**
 * Board-token style chip: silhouette + count.
 * Desktop: click / RMB / Shift+click / wheel / vertical drag.
 * Mobile: tap to focus only (quantity via breakout).
 */
export function PurchaseChip({
  item,
  qty,
  canAdd,
  busy = false,
  mode,
  focused = false,
  onAdjust,
  onFocus,
}: PurchaseChipProps) {
  const active = qty > 0
  const chipRef = useRef<HTMLDivElement | null>(null)
  const wheelRef = useRef({ qty, canAdd, busy, onAdjust })
  wheelRef.current = { qty, canAdd, busy, onAdjust }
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
      const { qty: q, canAdd: addable, busy: isBusy, onAdjust: adjust } = wheelRef.current
      if (isBusy || !adjust) return
      if (e.deltaY < 0 && addable) adjust(1)
      if (e.deltaY > 0 && q > 0) adjust(-1)
    }
    el.addEventListener('wheel', onWheel, { passive: false })
    return () => el.removeEventListener('wheel', onWheel)
  }, [mode])

  const silhouette = item.glyph ? null : unitSilhouetteByName(item.name)

  const body = (
    <>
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
      ) : (
        <span className="purchase-chip-glyph" aria-hidden="true">
          {item.name.slice(0, 3)}
        </span>
      )}
      <span className="purchase-chip-qty">{qty}</span>
    </>
  )

  if (mode === 'mobile') {
    return (
      <div className="purchase-chip-wrap">
        <button
          type="button"
          className={
            focused || active
              ? 'purchase-chip is-active is-focusable'
              : 'purchase-chip is-focusable'
          }
          data-focused={focused ? 'true' : undefined}
          title={item.name}
          disabled={busy}
          onClick={() => onFocus?.()}
        >
          {body}
        </button>
        <span className="purchase-chip-cost">{item.costLabel}</span>
      </div>
    )
  }

  return (
    <div className="purchase-chip-wrap">
      <div
        ref={chipRef}
        role="button"
        tabIndex={busy ? -1 : 0}
        className={active ? 'purchase-chip is-active' : 'purchase-chip'}
        style={{ opacity: !canAdd && qty === 0 ? 0.45 : 1 }}
        title={`${item.name}: click +1 · right-click −1 · scroll/drag · ${item.costLabel}`}
        onClick={(e) => {
          e.preventDefault()
          if (busy || !onAdjust) return
          if (drag?.moved) return
          if (e.shiftKey) {
            if (qty > 0) onAdjust(-1)
          } else if (canAdd) {
            onAdjust(1)
          }
        }}
        onContextMenu={(e) => {
          e.preventDefault()
          if (busy || !onAdjust) return
          if (qty > 0) onAdjust(-1)
        }}
        onPointerDown={(e) => {
          if (busy) return
          ;(e.target as HTMLElement).setPointerCapture?.(e.pointerId)
          setDrag({ y: e.clientY, moved: false })
        }}
        onPointerMove={(e) => {
          const d = dragRef.current
          if (!d || busy || !onAdjust) return
          const dy = d.y - e.clientY
          if (Math.abs(dy) < 12) return
          if (dy > 0 && canAdd) onAdjust(1)
          if (dy < 0 && qty > 0) onAdjust(-1)
          setDrag({ y: e.clientY, moved: true })
        }}
        onPointerUp={() => {
          window.setTimeout(() => setDrag(null), 0)
        }}
        onKeyDown={(e) => {
          if (busy || !onAdjust) return
          if (e.key === 'Enter' || e.key === '+') {
            e.preventDefault()
            if (canAdd) onAdjust(1)
          } else if (e.key === '-' || e.key === '_') {
            e.preventDefault()
            if (qty > 0) onAdjust(-1)
          }
        }}
      >
        {body}
      </div>
      <span className="purchase-chip-cost">{item.costLabel}</span>
    </div>
  )
}
