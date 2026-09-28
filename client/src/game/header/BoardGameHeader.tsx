import { useState } from 'react'
import type { GameState, PowerId } from '../api/types'
import { actingSeatPower } from '../auth/seatKeys'
import type { GameConfig } from '../board/gameConfig'
import type { Geometry } from '../board/geometry'
import { useEngineQueries } from '../engine/EngineQueriesContext'
import { formatTurnPhase, isGameOverPhase } from '../turnPhase'
import { GameSettingsModal } from './GameSettingsModal'
import { HeaderIcon } from './headerChrome'
import { PendingPurchasesPopout } from './PendingPurchasesPopout'
import { PowerRoster } from './PowerRoster'
import { seatOnlinePowers } from './seatPresence'
import './headerChrome.css'
import './BoardGameHeader.css'

export type BoardGameHeaderProps = {
  gameConfig: GameConfig
  geometry: Geometry
  gameId: string
  state: GameState
  perspectivePower: PowerId
  ownedPowers: readonly PowerId[]
  busy: boolean
}

/**
 * Full-width game board header: acting power roster, turn/phase status,
 * bank + pending purchases, and settings (UI scale + debug dump).
 */
export function BoardGameHeader({
  gameConfig,
  geometry,
  gameId,
  state,
  perspectivePower,
  ownedPowers,
  busy,
}: BoardGameHeaderProps) {
  const queries = useEngineQueries()
  const [rosterOpen, setRosterOpen] = useState(false)
  const [pendingOpen, setPendingOpen] = useState(false)
  const [settingsOpen, setSettingsOpen] = useState(false)

  const acting = actingSeatPower(queries, state)
  const phase = state.phase
  const concluded = isGameOverPhase(phase)
  const canAct = !concluded && ownedPowers.includes(acting)
  const winnerName = concluded ? gameConfig.allianceName(phase.victor) : null
  const bank = state.ipc[perspectivePower] ?? 0
  const online = seatOnlinePowers(gameConfig, gameId)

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
          gameConfig={gameConfig}
          geometry={geometry}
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
                gameConfig={gameConfig}
                geometry={geometry}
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
              <HeaderIcon kind="settings" />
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
