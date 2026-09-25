import { useState } from 'react'
import type { GameState, PowerId } from '../api/types'
import { actingSeatPower } from '../auth/seatKeys'
import { allianceName } from '../board/catalog'
import { isGameOverPhase } from '../turnPhase'
import { formatTurnPhase } from './formatTurnPhase'
import { GameSettingsModal } from './GameSettingsModal'
import { PendingPurchasesPopout } from './PendingPurchasesPopout'
import { PowerRoster } from './PowerRoster'
import { seatOnlinePowers } from './seatPresence'
import './headerChrome.css'
import './BoardGameHeader.css'

export type BoardGameHeaderProps = {
  gameId: string
  state: GameState
  perspectivePower: PowerId
  ownedPowers: readonly PowerId[]
  busy: boolean
}

/**
 * Full-width split-identity game header: acting power roster, turn/phase status,
 * bank + pending purchases, and settings (UI scale + debug dump).
 */
export function BoardGameHeader({
  gameId,
  state,
  perspectivePower,
  ownedPowers,
  busy,
}: BoardGameHeaderProps) {
  const [rosterOpen, setRosterOpen] = useState(false)
  const [pendingOpen, setPendingOpen] = useState(false)
  const [settingsOpen, setSettingsOpen] = useState(false)

  const acting = actingSeatPower(state)
  const phase = state.phase
  const concluded = isGameOverPhase(phase)
  const canAct = !concluded && ownedPowers.includes(acting)
  const winnerName = concluded ? allianceName(phase.victor) : null
  const bank = state.ipc[perspectivePower] ?? 0
  const online = seatOnlinePowers(gameId)

  const status = concluded ? 'Game over' : canAct ? 'Your turn' : 'Waiting'
  const statusClass =
    concluded
      ? 'board-game-header-status is-over'
      : canAct
        ? 'board-game-header-status'
        : 'board-game-header-status is-waiting'
  const phaseText = concluded ? `${winnerName} won` : formatTurnPhase(phase)
  const popoverOpen = rosterOpen || pendingOpen

  return (
    <>
      <header
        className={
          popoverOpen ? 'board-game-header is-popover-open' : 'board-game-header'
        }
      >
        <PowerRoster
          open={rosterOpen}
          onToggle={() => {
            setPendingOpen(false)
            setRosterOpen((open) => !open)
          }}
          onClose={() => setRosterOpen(false)}
          acting={acting}
          ownedPowers={ownedPowers}
          online={online}
        />

        <div className="board-game-header-main">
          <div className={statusClass}>
            {status}
            <span className="board-game-header-phase"> · {phaseText}</span>
          </div>

          <div className="board-game-header-end">
            <div className="board-game-header-bank-group">
              <div className="board-game-header-bank">
                {bank}
                <span className="board-game-header-bank-unit">IPC</span>
              </div>
              <PendingPurchasesPopout
                open={pendingOpen}
                onToggle={() => {
                  setRosterOpen(false)
                  setPendingOpen((open) => !open)
                }}
                onClose={() => setPendingOpen(false)}
                purchases={state.pending_purchases}
              />
            </div>

            <button
              type="button"
              className="board-game-header-icon-btn"
              aria-label="Settings"
              onClick={() => {
                setRosterOpen(false)
                setPendingOpen(false)
                setSettingsOpen(true)
              }}
            >
              <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true">
                <path
                  fill="currentColor"
                  d="M6.6 1.2h2.8l.3 1.5a5.2 5.2 0 0 1 1.3.75l1.45-.55 1.4 2.4-1.15 1a5.3 5.3 0 0 1 0 1.5l1.15 1-1.4 2.4-1.45-.55a5.2 5.2 0 0 1-1.3.75l-.3 1.5H6.6l-.3-1.5a5.2 5.2 0 0 1-1.3-.75l-1.45.55-1.4-2.4 1.15-1a5.3 5.3 0 0 1 0-1.5l-1.15-1 1.4-2.4 1.45.55a5.2 5.2 0 0 1 1.3-.75l.3-1.5zM8 5.4A2.6 2.6 0 1 0 8 10.6 2.6 2.6 0 0 0 8 5.4z"
                />
              </svg>
            </button>
          </div>
        </div>
      </header>

      <GameSettingsModal
        open={settingsOpen}
        onClose={() => setSettingsOpen(false)}
        state={state}
        busy={busy}
      />
    </>
  )
}
