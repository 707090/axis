import { useEffect, useMemo, useRef } from 'react'
import clsx from 'clsx'
import type { BattleKind, GameState, PendingBattle, PhaseAction, TerritoryId } from '../api/types'
import type { GameConfig } from '../board/gameConfig'
import { pendingBattles, resolvableBattles } from '../engine'
import { useGame } from '../GameContext'
import { formatTurnPhase } from '../turnPhase'
import { DockHeader } from '../ui/DockHeader'
import { BattleReadoutView } from './BattleReadoutView'
import { isCombatFamilyPhase } from './combatHighlights'
import './CombatSelectBattleSubview.css'

export type CombatSelectBattleSubviewProps = {
  state: GameState
  selectedTerritoryId: TerritoryId | null
  busy: boolean
  canAct: boolean
  compact: boolean
  collapsed: boolean
  onExpandedChange: (expanded: boolean) => void
  onSelectTerritory: (id: TerritoryId) => void
  onResolveCombat: (action: PhaseAction) => Promise<boolean>
}

function battleKindLabel(
  gameConfig: GameConfig,
  kind: BattleKind,
  territory: TerritoryId,
  trivial?: boolean,
): string {
  if (trivial) {
    switch (kind) {
      case 'Amphibious':
        return 'Amphibious takeover'
      case 'Regular':
        return 'Takeover / sink'
      case 'StrategicBombing':
        return 'Strategic bombing'
      case 'Rockets':
        return 'Rocket attack'
    }
  }
  switch (kind) {
    case 'StrategicBombing':
      return 'Strategic bombing'
    case 'Rockets':
      return 'Rocket attack'
    case 'Amphibious':
      return 'Amphibious assault'
    case 'Regular':
      return gameConfig.describeTerritory(territory).kind === 'Sea' ? 'Sea battle' : 'Land battle'
  }
}

function battleKey(battle: PendingBattle): string {
  return `${battle.territory}:${battle.kind}`
}

/**
 * Combat-family dock subview for battle selection: map or chip selection,
 * pending chips, and Begin.
 */
export function CombatSelectBattleSubview({
  state,
  selectedTerritoryId,
  busy,
  canAct,
  compact,
  collapsed,
  onExpandedChange,
  onSelectTerritory,
  onResolveCombat,
}: CombatSelectBattleSubviewProps) {
  const { config: gameConfig, queries } = useGame()
  const inCombat = isCombatFamilyPhase(state.phase)
  const inSelect = state.phase.kind === 'CombatSelectBattle'
  const pending = useMemo(() => (inSelect ? pendingBattles(queries, state) : []), [inSelect, queries, state])
  const resolvable = useMemo(() => (inSelect ? resolvableBattles(queries, state) : []), [inSelect, queries, state])
  // One default focus per Dock mount of this subview (enter select-battle, or
  // return after resolving a fight). Later board clicks are left alone.
  const didDefaultSelectRef = useRef(false)
  useEffect(() => {
    if (!inSelect || didDefaultSelectRef.current) return
    didDefaultSelectRef.current = true
    const next =
      resolvable.find((battle) => !battle.trivial) ?? resolvable[0] ?? pending[0]
    if (next) onSelectTerritory(next.territory)
  }, [inSelect, pending, resolvable, onSelectTerritory])

  if (!inCombat) return null

  const title = formatTurnPhase(state.phase)
  const selectedResolvable =
    selectedTerritoryId === null
      ? []
      : resolvable.filter((battle) => battle.territory === selectedTerritoryId && !battle.trivial)
  const beginBattle = selectedResolvable[0]
  const selectedPending =
    selectedTerritoryId === null
      ? []
      : pending.filter((battle) => battle.territory === selectedTerritoryId)

  function onBegin(battle: PendingBattle) {
    if (!canAct || busy || battle.trivial) return
    const ok = resolvable.some(
      (entry) => entry.territory === battle.territory && entry.kind === battle.kind,
    )
    if (!ok) return
    void onResolveCombat({
      kind: 'ResolveCombat',
      ResolveCombat: { territory: battle.territory, kind: battle.kind },
    })
  }

  const beginDisabled = !canAct || busy || beginBattle === undefined
  const beginButton = inSelect ? (
    <button
      type="button"
      className="combat-dock-confirm"
      disabled={beginDisabled}
      onClick={(e) => {
        e.stopPropagation()
        if (beginBattle) onBegin(beginBattle)
      }}
    >
      {beginBattle
        ? `Begin ${battleKindLabel(gameConfig, beginBattle.kind, beginBattle.territory).toLowerCase()} in ${gameConfig.describeTerritory(beginBattle.territory).name}`
        : 'Begin battle'}
    </button>
  ) : null

  let selectHint: string | null = null
  if (inSelect && canAct) {
    if (pending.length === 0) {
      selectHint = 'No pending battles.'
    } else if (selectedTerritoryId === null) {
      selectHint = 'Click a pending battle chip or a territory on the board.'
    } else if (selectedResolvable.length === 0 && selectedPending.length > 0) {
      selectHint = `${gameConfig.describeTerritory(selectedTerritoryId).name} has a pending battle, but another battle type must be resolved first.`
    } else if (selectedResolvable.length === 0) {
      selectHint = `${gameConfig.describeTerritory(selectedTerritoryId).name} has no pending battle.`
    }
  } else if (inSelect && !canAct) {
    selectHint = "It's not your turn."
  }

  const pendingChips = inSelect ? (
    <div className="combat-dock-chips" aria-label="Pending battles">
      {pending.map((battle) => {
        const choosable = !battle.trivial && resolvable.some(
          (entry) => entry.territory === battle.territory && entry.kind === battle.kind,
        )
        const selected = battle.territory === selectedTerritoryId
        return (
          <button
            key={battleKey(battle)}
            type="button"
            className={clsx('combat-dock-chip', {
              'is-choosable': choosable,
              'is-queued': !choosable,
              'is-selected': selected,
            })}
            aria-pressed={selected}
            onClick={(e) => {
              e.stopPropagation()
              onSelectTerritory(battle.territory)
            }}
          >
            <span className="combat-dock-chip-name">{gameConfig.describeTerritory(battle.territory).name}</span>
            <span className="combat-dock-chip-kind">{battleKindLabel(gameConfig, battle.kind, battle.territory, battle.trivial)}</span>
          </button>
        )
      })}
    </div>
  ) : null

  const battleTerritory = state.active_battle
    ? gameConfig.describeTerritory(state.active_battle.territory).name
    : null
  const collapsedMeta = battleTerritory
    ? battleTerritory
    : inSelect
      ? beginBattle
        ? gameConfig.describeTerritory(beginBattle.territory).name
        : `${pending.length} pending`
      : title

  if (collapsed) {
    return (
      <div className="dock-toolbar">
        <span className="dock-meta grow">{collapsedMeta}</span>
        {beginButton}
      </div>
    )
  }

  return (
    <>
      {compact ? (
        <DockHeader
          title={title}
          meta={inSelect ? `${pending.length} pending` : battleTerritory}
          onCollapse={() => onExpandedChange(false)}
        />
      ) : (
        <div className="dock-toolbar">
          <strong className="dock-title">{title}</strong>
          {inSelect ? (
            <span className="dock-meta grow">{pending.length} pending</span>
          ) : battleTerritory ? (
            <span className="dock-meta grow">{battleTerritory}</span>
          ) : (
            <span className="grow" />
          )}
        </div>
      )}
      {pendingChips}
      {selectHint ? <p className="combat-dock-hint">{selectHint}</p> : null}
      <BattleReadoutView state={state} />
      {beginButton}
    </>
  )
}
