import { DockHeader } from '../ui/DockHeader'
import { useGameConfig } from '../GameConfigContext'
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
 * Dock for flat `SelectRocketTarget`: pick an enemy BombingTarget (or decline).
 * ActiveBattle.territory is the launching airbase.
 */
export function SelectRocketTargetSubview({
  state,
  selectedTerritoryId,
  busy,
  canAct,
  compact,
  collapsed,
  onExpandedChange,
  onAction,
}: SelectRocketTargetSubviewProps) {
  const gameConfig = useGameConfig()
  const title = formatTurnPhase(state.phase)
  const airbaseId = state.active_battle?.territory
  const airbaseName =
    airbaseId === undefined ? 'airbase' : gameConfig.describeTerritory(airbaseId).name
  const targetName =
    selectedTerritoryId === null ? null : gameConfig.describeTerritory(selectedTerritoryId).name

  const fireDisabled =
    !canAct || busy || selectedTerritoryId === null || selectedTerritoryId === airbaseId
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
          ? `Select a rocket target within range of ${airbaseName}, or decline.`
          : "It's not your turn."}
      </p>
      {actions}
    </>
  )
}
