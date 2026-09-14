import { useMemo } from 'react'
import type { BattleKind, GameState, PendingBattle, PhaseAction, TerritoryId } from '../../api/types'
import { describeTerritory } from '../board/catalog'
import { pendingBattles, resolvableBattles } from '../../engine'
import './CombatPanel.css'

type CombatPanelProps = {
  state: GameState
  selectedTerritoryId: TerritoryId | null
  busy: boolean
  /** False when the UI perspective is not the seat entitled to act. */
  canAct: boolean
  onResolveCombat: (action: PhaseAction) => void | Promise<void>
}

function battleKindLabel(kind: BattleKind, trivial?: boolean): string {
  if (trivial) {
    switch (kind) {
      case 'Amphibious':
        return 'Amphibious takeover'
      case 'Regular':
        return 'Takeover / sink'
      case 'StrategicBombing':
        return 'Strategic bombing'
    }
  }
  switch (kind) {
    case 'StrategicBombing':
      return 'Strategic bombing'
    case 'Amphibious':
      return 'Amphibious assault'
    case 'Regular':
      return 'Land battle'
  }
}

function battleKey(battle: PendingBattle): string {
  return `${battle.territory}:${battle.kind}`
}

function resolveCombatAction(battle: PendingBattle): PhaseAction {
  return {
    kind: 'ResolveCombat',
    ResolveCombat: {
      territory: battle.territory,
      kind: battle.kind,
    },
  }
}

function isResolvable(resolvable: PendingBattle[], battle: PendingBattle): boolean {
  return resolvable.some(
    (entry) => entry.territory === battle.territory && entry.kind === battle.kind,
  )
}

export function CombatPanel({
  state,
  selectedTerritoryId,
  busy,
  canAct,
  onResolveCombat,
}: CombatPanelProps) {
  const inCombatSelect = state.phase === 'CombatSelectBattle'
  const pending = useMemo(() => pendingBattles(state), [state])
  const resolvable = useMemo(() => resolvableBattles(state), [state])

  const selectedBattles =
    selectedTerritoryId === null
      ? []
      : pending.filter((battle) => battle.territory === selectedTerritoryId)

  const resolvableSelected =
    selectedTerritoryId === null
      ? []
      : resolvable.filter((battle) => battle.territory === selectedTerritoryId)

  if (!inCombatSelect) {
    return null
  }

  async function beginBattle(battle: PendingBattle) {
    if (!canAct || battle.trivial || !isResolvable(resolvable, battle)) return
    await onResolveCombat(resolveCombatAction(battle))
  }

  return (
    <section className="panel combat-panel">
      <div className="panel-header">
        <h2>Combat</h2>
        <p className="combat-phase muted">Select battle</p>
      </div>

      {!canAct ? (
        <p className="muted">It&apos;s not your turn.</p>
      ) : pending.length === 0 ? (
        <p className="muted">No pending battles.</p>
      ) : (
        <>
          {selectedTerritoryId !== null ? (
            resolvableSelected.length > 0 ? (
              <div className="combat-selection">
                {resolvableSelected
                  .filter((battle) => !battle.trivial)
                  .map((battle) => (
                  <button
                    key={battleKey(battle)}
                    type="button"
                    className="combat-begin"
                    disabled={busy}
                    onClick={() => void beginBattle(battle)}
                  >
                    Begin {battleKindLabel(battle.kind, battle.trivial).toLowerCase()} in{' '}
                    {describeTerritory(battle.territory).name}
                  </button>
                ))}
              </div>
            ) : selectedBattles.length > 0 ? (
              <p className="muted combat-hint">
                {describeTerritory(selectedTerritoryId).name} has a pending battle, but another
                battle type must be resolved first.
              </p>
            ) : (
              <p className="muted combat-hint">
                {describeTerritory(selectedTerritoryId).name} has no pending battle. Select a
                highlighted territory or choose from the list below.
              </p>
            )
          ) : (
            <p className="muted combat-hint">
              Click a territory on the board, then begin combat here.
            </p>
          )}

          <ul className="combat-list">
            {pending.map((battle) => {
              const selectable = !battle.trivial && isResolvable(resolvable, battle)
              const isSelected = battle.territory === selectedTerritoryId
              return (
                <li key={battleKey(battle)} className="combat-row">
                  <button
                    type="button"
                    className={isSelected ? 'combat-row-button selected' : 'combat-row-button'}
                    disabled={busy || !selectable}
                    onClick={() => void beginBattle(battle)}
                  >
                    <span className="combat-row-territory">
                      {describeTerritory(battle.territory).name}
                    </span>
                    <span className="combat-row-kind muted">
                      {battleKindLabel(battle.kind, battle.trivial)}
                    </span>
                  </button>
                </li>
              )
            })}
          </ul>
        </>
      )}
    </section>
  )
}
