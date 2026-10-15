import { useMemo } from 'react'
import clsx from 'clsx'
import type { Purchases } from '../api/types'
import { useGame } from '../GameContext'
import { Chip } from '../ui/Chip'
import { HeaderIcon } from './headerChrome'
import {
  mobilizationZoneChips,
  mobilizationZoneIpc,
  mobilizationZoneQty,
} from './mobilizationZoneChips'
import './headerChrome.css'
import './MobilizationZonePopout.css'

export type MobilizationZonePopoutProps = {
  open: boolean
  onToggle: () => void
  onClose: () => void
  mobilizationZone: Purchases
}

/** Bank-adjacent bag control + mobilization-zone unit/structure chip dropout. */
export function MobilizationZonePopout({
  open,
  onToggle,
  onClose,
  mobilizationZone,
}: MobilizationZonePopoutProps) {
  const { config: gameConfig } = useGame()
  const chips = useMemo(
    () => mobilizationZoneChips(gameConfig, mobilizationZone),
    [gameConfig, mobilizationZone],
  )
  const zoneQty = mobilizationZoneQty(mobilizationZone)
  const zoneIpc = mobilizationZoneIpc(gameConfig, mobilizationZone)

  return (
    <div className="board-game-header-mobilization-zone-wrap">
      <button
        type="button"
        className={clsx('board-game-header-icon-btn', {
          'has-mobilization-zone': zoneQty > 0,
        })}
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-label={
          zoneQty > 0
            ? `Mobilization zone: ${zoneQty} units, ${zoneIpc} IPC`
            : 'Mobilization zone empty'
        }
        onClick={onToggle}
      >
        <HeaderIcon kind="purchase" />
        {zoneQty > 0 ? (
          <span className="board-game-header-badge">{zoneQty}</span>
        ) : null}
      </button>

      {open ? (
        <>
          <button
            type="button"
            className="board-game-header-dismiss"
            aria-label="Close mobilization zone"
            onClick={onClose}
          />
          <div
            className="board-game-header-mobilization-zone"
            role="dialog"
            aria-label="Mobilization zone"
          >
            <div className="board-game-header-mobilization-zone-head">
              <span className="board-game-header-mobilization-zone-title">
                MOBILIZATION ZONE
              </span>
              {zoneQty > 0 ? (
                <span className="board-game-header-mobilization-zone-total">
                  {zoneIpc} IPC
                </span>
              ) : null}
            </div>
            {chips.length > 0 ? (
              <div className="board-game-header-mobilization-zone-chips">
                {chips.map((chip) => (
                  <Chip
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
              <div className="board-game-header-mobilization-zone-empty">
                No units on order.
              </div>
            )}
          </div>
        </>
      ) : null}
    </div>
  )
}
