import { useState } from 'react'
import clsx from 'clsx'
import type { GameState, PowerId } from '../api/types'
import { actingSeatPower } from '../auth/seatKeys'
import { catalogEntryIds } from '../board/gameConfig'
import { useGame } from '../GameContext'
import { formatTurnPhase, isGameOverPhase } from '../turnPhase'
import { GameSettingsModal } from './GameSettingsModal'
import { HeaderIcon } from './headerChrome'
import { MobilizationZonePopout } from './MobilizationZonePopout'
import { PowerRoster } from './PowerRoster'
import { useSeatOnlinePowers } from './seatPresence'
import './headerChrome.css'
import './BoardGameHeader.css'

export type BoardGameHeaderProps = {
  gameId: string
  state: GameState
  historyLength: number
  perspectivePower: PowerId
  ownedPowers: readonly PowerId[]
  busy: boolean
}

/**
 * Full-width game board header: acting power roster (round + power), turn/phase
 * status, bank + mobilization zone, and settings (UI scale + debug dump).
 */
export function BoardGameHeader({
  gameId,
  state,
  historyLength,
  perspectivePower,
  ownedPowers,
  busy,
}: BoardGameHeaderProps) {
  const { config: gameConfig, queries } = useGame()
  const [rosterOpen, setRosterOpen] = useState(false)
  const [mobilizationZoneOpen, setMobilizationZoneOpen] = useState(false)
  const [settingsOpen, setSettingsOpen] = useState(false)

  const acting = actingSeatPower(queries, state)
  const phase = state.phase
  const concluded = isGameOverPhase(phase)
  const canAct = !concluded && ownedPowers.includes(acting)
  const bank = state.ipc[String(perspectivePower)] ?? 0
  const online = useSeatOnlinePowers(gameId)
  const round = Math.floor(historyLength / catalogEntryIds(gameConfig.rules.powers ?? {}).length) + 1

  const status = concluded ? 'Game over' : canAct ? 'Your turn' : 'Waiting'
  const phaseText = concluded
    ? (() => {
        const allianceName = gameConfig.allianceName(phase.reason.alliance)
        return phase.reason.kind === 'Resignation' ? `${allianceName} resigned` : `${allianceName} won`
      })()
    : formatTurnPhase(phase)
  const popoverOpen = rosterOpen || mobilizationZoneOpen

  return (
    <>
      <header className={clsx('board-game-header', { 'is-popover-open': popoverOpen })}>
        <PowerRoster
          open={rosterOpen}
          onToggle={() => {
            setMobilizationZoneOpen(false)
            setRosterOpen((open) => !open)
          }}
          onClose={() => setRosterOpen(false)}
          acting={acting}
          round={round}
          ownedPowers={ownedPowers}
          online={online}
        />

        <div className="board-game-header-main">
          <div
            className={clsx('board-game-header-status', {
              'is-over': concluded,
              'is-waiting': !concluded && !canAct,
            })}
          >
            {status}
            <span className="board-game-header-phase"> · {phaseText}</span>
          </div>

          <div className="board-game-header-end">
            <div className="board-game-header-bank-group">
              <div className="board-game-header-bank">
                {bank}
                <span className="board-game-header-bank-unit">IPC</span>
              </div>
              <MobilizationZonePopout
                open={mobilizationZoneOpen}
                onToggle={() => {
                  setRosterOpen(false)
                  setMobilizationZoneOpen((open) => !open)
                }}
                onClose={() => setMobilizationZoneOpen(false)}
                mobilizationZone={state.mobilization_zone}
              />
            </div>

            <button
              type="button"
              className="board-game-header-icon-btn"
              aria-label="Settings"
              onClick={() => {
                setRosterOpen(false)
                setMobilizationZoneOpen(false)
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
