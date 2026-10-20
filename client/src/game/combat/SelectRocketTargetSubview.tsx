import { useMemo } from 'react'
import { DockHeader } from '../ui/DockHeader'
import { useGame } from '../GameContext'
import { eligibleRocketTargets } from '../engine'
import type { GameState, PhaseAction, TerritoryId } from '../api/types'
import { formatTurnPhase } from '../turnPhase'
import './CombatSelectBattleSubview.css'

export type SelectRocketTargetSubviewProps = {
  state: GameState
  selectedTerritoryId: TerritoryId | null
  busy: boolean
  canAct: boolean
  compact: boolean
  collapsed: boolean
  onExpandedChange: (expanded: boolean) => void
  onSelectTerritory: (id: TerritoryId) => void
  onAction: (action: PhaseAction) => Promise<boolean>
}

/**
 * Dock for flat `SelectRocketTarget`: pick an engine-eligible BombingTarget (or decline).
 * ActiveBattle.territory is the launching airbase; choosable targets are highlighted on the board.
 */
export function SelectRocketTargetSubview({
  state,
  selectedTerritoryId,
  busy,
  canAct,
  compact,
  collapsed,
  onExpandedChange,
  onSelectTerritory,
  onAction,
}: SelectRocketTargetSubviewProps) {
  const { config: gameConfig, queries } = useGame()
  const title = formatTurnPhase(state.phase)
  const airbaseId = state.active_battle?.territory
  const airbaseName =
    airbaseId === undefined ? 'airbase' : gameConfig.describeTerritory(airbaseId).name
  const targets = useMemo(() => eligibleRocketTargets(queries, state), [queries, state])
  const selectedIsEligible =
    selectedTerritoryId !== null && targets.includes(selectedTerritoryId)
  const targetName = selectedIsEligible
    ? gameConfig.describeTerritory(selectedTerritoryId).name
    : null

  const fireDisabled = !canAct || busy || !selectedIsEligible
  const declineDisabled = !canAct || busy

  function fire() {
    if (fireDisabled || selectedTerritoryId === null) return
    void onAction({
      kind: 'SelectRocketTarget',
      SelectRocketTarget: { target: selectedTerritoryId },
    })
  }

  function decline() {
    if (declineDisabled) return
    void onAction({
      kind: 'SelectRocketTarget',
      SelectRocketTarget: { target: null },
    })
  }

  const actions = (
    <div className="combat-dock-chips" aria-label="Rocket actions">
      <button
        type="button"
        className="combat-dock-confirm"
        disabled={fireDisabled}
        onClick={(e) => {
          e.stopPropagation()
          fire()
        }}
      >
        {targetName ? `Fire rockets at ${targetName}` : 'Fire rockets'}
      </button>
      <button
        type="button"
        className="combat-dock-confirm"
        disabled={declineDisabled}
        onClick={(e) => {
          e.stopPropagation()
          decline()
        }}
      >
        Decline
      </button>
    </div>
  )

  const targetChips =
    targets.length === 0 ? null : (
      <div className="combat-dock-chips" aria-label="Eligible rocket targets">
        {targets.map((id) => {
          const selected = selectedTerritoryId === id
          return (
            <button
              key={id}
              type="button"
              className={selected ? 'combat-dock-chip is-selected' : 'combat-dock-chip'}
              disabled={!canAct || busy}
              onClick={(e) => {
                e.stopPropagation()
                onSelectTerritory(id)
              }}
            >
              {gameConfig.describeTerritory(id).name}
            </button>
          )
        })}
      </div>
    )

  if (collapsed) {
    return (
      <div className="dock-toolbar">
        <span className="dock-meta grow">Rocket from {airbaseName}</span>
        {actions}
      </div>
    )
  }

  return (
    <>
      {compact ? (
        <DockHeader title={title} meta={airbaseName} onCollapse={() => onExpandedChange(false)} />
      ) : (
        <div className="dock-toolbar">
          <strong className="dock-title">{title}</strong>
          <span className="dock-meta grow">{airbaseName}</span>
        </div>
      )}
      <p className="combat-dock-hint">
        {canAct
          ? targets.length === 0
            ? `No eligible rocket targets from ${airbaseName}. Decline to continue.`
            : `Select a highlighted rocket target within range of ${airbaseName}, or decline.`
          : "It's not your turn."}
      </p>
      {targetChips}
      {actions}
    </>
  )
}
