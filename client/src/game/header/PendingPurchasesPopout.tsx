import { useMemo } from 'react'
import type { Purchases } from '../api/types'
import type { GameConfig } from '../board/gameConfig'
import type { Geometry } from '../board/geometry'
import { Chip } from '../ui/Chip'
import { HeaderIcon } from './headerChrome'
import {
  pendingPurchaseChips,
  pendingPurchaseIpc,
  pendingPurchaseQty,
} from './pendingPurchaseChips'
import './headerChrome.css'
import './PendingPurchasesPopout.css'

export type PendingPurchasesPopoutProps = {
  gameConfig: GameConfig
  geometry: Geometry
  open: boolean
  onToggle: () => void
  onClose: () => void
  purchases: Purchases
}

/** Bank-adjacent bag control + pending unit/structure chip dropout. */
export function PendingPurchasesPopout({
  gameConfig,
  geometry,
  open,
  onToggle,
  onClose,
  purchases,
}: PendingPurchasesPopoutProps) {
  const chips = useMemo(
    () => pendingPurchaseChips(gameConfig, purchases),
    [gameConfig, purchases],
  )
  const pendingQty = pendingPurchaseQty(purchases)
  const pendingIpc = pendingPurchaseIpc(gameConfig, purchases)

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
        <HeaderIcon kind="purchase" />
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
                  <Chip
                    geometry={geometry}
                    key={chip.item.id}
                    item={chip.item}
                    qty={chip.qty}
                    canAdd={false}
                    canRemove={false}
                    mode="desktop"
                    title={`${chip.item.name} · ${chip.totalIpc} IPC`}
                  />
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
