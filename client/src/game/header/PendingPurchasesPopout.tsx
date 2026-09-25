import { useMemo } from 'react'
import type { PowerId, Purchases } from '../api/types'
import { POWER_COLORS } from '../board/catalog'
import {
  pendingPurchaseChips,
  pendingPurchaseIpc,
  pendingPurchaseQty,
  type PendingPurchaseChip,
} from './pendingPurchaseChips'

function PendingChip({
  chip,
  accent,
}: {
  chip: PendingPurchaseChip
  accent: string
}) {
  return (
    <div
      className="board-game-header-pending-chip"
      title={`${chip.name} · ${chip.unitCost * chip.qty} IPC`}
    >
      <div
        className={
          chip.wide
            ? 'board-game-header-pending-chip-body is-wide'
            : 'board-game-header-pending-chip-body'
        }
        style={{ borderLeftColor: accent }}
      >
        <span className="board-game-header-pending-chip-abbrev">{chip.abbrev}</span>
        <span className="board-game-header-pending-chip-qty">{chip.qty}</span>
      </div>
      <span className="board-game-header-pending-chip-cost">
        {chip.unitCost * chip.qty} IPC
      </span>
    </div>
  )
}

export type PendingPurchasesPopoutProps = {
  open: boolean
  onToggle: () => void
  onClose: () => void
  purchases: Purchases
  /** Power whose color accents the chips (usually the acting seat). */
  accentPower: PowerId
}

/** Bank-adjacent bag control + pending unit/structure chip dropout. */
export function PendingPurchasesPopout({
  open,
  onToggle,
  onClose,
  purchases,
  accentPower,
}: PendingPurchasesPopoutProps) {
  const chips = useMemo(() => pendingPurchaseChips(purchases), [purchases])
  const pendingQty = pendingPurchaseQty(purchases)
  const pendingIpc = pendingPurchaseIpc(purchases)
  const accent = POWER_COLORS[accentPower] ?? '#888888'

  return (
    <div className="board-game-header-pending-wrap">
      <button
        type="button"
        className={
          pendingQty > 0
            ? 'board-game-header-icon-btn has-pending'
            : 'board-game-header-icon-btn'
        }
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-label={
          pendingQty > 0
            ? `Pending purchases: ${pendingQty} units, ${pendingIpc} IPC`
            : 'No pending purchases'
        }
        onClick={onToggle}
      >
        <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true">
          <path
            fill="currentColor"
            d="M4.5 2.5h7l.8 2H14v1.2h-1.1l-.9 8.3H4l-.9-8.3H2V4.5h1.7l.8-2zm1.1 1.2L5.2 4.5h5.6l-.4-.8H5.6zM4.2 5.7l.7 6.8h6.2l.7-6.8H4.2z"
          />
        </svg>
        {pendingQty > 0 ? (
          <span className="board-game-header-badge">{pendingQty}</span>
        ) : null}
      </button>

      {open ? (
        <>
          <button
            type="button"
            className="board-game-header-dismiss"
            aria-label="Close pending purchases"
            onClick={onClose}
          />
          <div
            className="board-game-header-pending"
            role="dialog"
            aria-label="Pending purchases"
          >
            <div className="board-game-header-pending-head">
              <span className="board-game-header-pending-title">PENDING PURCHASES</span>
              {pendingQty > 0 ? (
                <span className="board-game-header-pending-total">{pendingIpc} IPC</span>
              ) : null}
            </div>
            {chips.length > 0 ? (
              <div className="board-game-header-pending-chips">
                {chips.map((chip) => (
                  <PendingChip key={chip.id} chip={chip} accent={accent} />
                ))}
              </div>
            ) : (
              <div className="board-game-header-pending-empty">No units on order.</div>
            )}
          </div>
        </>
      ) : null}
    </div>
  )
}
