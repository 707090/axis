import { useEffect, useMemo, useState } from 'react'
import type { BattleKind, GameState, PendingBattle, PhaseAction, TerritoryId, TurnPhase } from '../api/types'
import { describeTerritory } from '../board/catalog'
import { pendingBattles, resolvableBattles } from '../engine'
import { isCombatFamilyPhase } from './combatHighlights'
import { useCompactLayout } from '../ui/useMediaQuery'
import './CombatDock.css'

export type CombatDockProps = {
  state: GameState
  selectedTerritoryId: TerritoryId | null
  busy: boolean
  canAct: boolean
  onResolveCombat: (action: PhaseAction) => void | Promise<void>
  onExpandedChange?: (expanded: boolean) => void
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

function combatPhaseTitle(phase: TurnPhase): string {
  switch (phase) {
    case 'CombatSelectBattle':
      return 'Select battle'
    case 'CombatSelectBombardment':
      return 'Shore bombardment'
    case 'CombatBombardCasualties':
      return 'Bombard casualties'
    case 'CombatAaaCasualties':
      return 'AAA casualties'
    case 'CombatAttackerSubmerge':
      return 'Attacker submerge'
    case 'CombatDefenderSubmerge':
      return 'Defender submerge'
    case 'CombatDefenderFirstStrikeCasualties':
      return 'Defender first strike'
    case 'CombatAttackerFirstStrikeCasualties':
      return 'Attacker first strike'
    case 'CombatDefenderCasualties':
      return 'Defender casualties'
    case 'CombatAttackerCasualties':
      return 'Attacker casualties'
    case 'CombatAttackerDecision':
      return 'Press or retreat'
    default:
      return 'Combat'
  }
}

function battleKey(battle: PendingBattle): string {
  return `${battle.territory}:${battle.kind}`
}

/**
 * Bottom combat dock. CombatSelectBattle uses map selection, informational
 * pending chips, and Begin. Other Conduct Combat phases render the shell.
 */
export function CombatDock({
  state,
  selectedTerritoryId,
  busy,
  canAct,
  onResolveCombat,
  onExpandedChange,
}: CombatDockProps) {
  const compact = useCompactLayout()
  const [expanded, setExpanded] = useState(!compact)
  const inCombat = isCombatFamilyPhase(state.phase)
  const inSelect = state.phase === 'CombatSelectBattle'
  const pending = useMemo(() => (inSelect ? pendingBattles(state) : []), [inSelect, state])
  const resolvable = useMemo(() => (inSelect ? resolvableBattles(state) : []), [inSelect, state])

  useEffect(() => {
    if (!compact) {
      setExpanded(true)
      onExpandedChange?.(false)
    }
  }, [compact, onExpandedChange])

  function setExpandedNotify(next: boolean) {
    setExpanded(next)
    onExpandedChange?.(compact && next)
  }

  if (!inCombat) return null

  const title = combatPhaseTitle(state.phase)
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
        ? `Begin ${battleKindLabel(beginBattle.kind).toLowerCase()} in ${describeTerritory(beginBattle.territory).name}`
        : 'Begin battle'}
    </button>
  ) : null

  let selectHint: string | null = null
  if (inSelect && canAct) {
    if (pending.length === 0) {
      selectHint = 'No pending battles.'
    } else if (selectedTerritoryId === null) {
      selectHint = 'Click a territory on the board to select a battle.'
    } else if (selectedResolvable.length === 0 && selectedPending.length > 0) {
      selectHint = `${describeTerritory(selectedTerritoryId).name} has a pending battle, but another battle type must be resolved first.`
    } else if (selectedResolvable.length === 0) {
      selectHint = `${describeTerritory(selectedTerritoryId).name} has no pending battle.`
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
          <span
            key={battleKey(battle)}
            className={[
              'combat-dock-chip',
              choosable ? 'is-choosable' : 'is-queued',
              selected ? 'is-selected' : '',
            ]
              .filter(Boolean)
              .join(' ')}
          >
            <span className="combat-dock-chip-name">{describeTerritory(battle.territory).name}</span>
            <span className="combat-dock-chip-kind">{battleKindLabel(battle.kind, battle.trivial)}</span>
          </span>
        )
      })}
    </div>
  ) : null

  const collapsedMeta = inSelect
    ? beginBattle
      ? describeTerritory(beginBattle.territory).name
      : `${pending.length} pending`
    : title

  if (compact && !expanded) {
    return (
      <div
        className="combat-dock combat-dock-collapsed"
        data-combat-dock=""
        role="button"
        tabIndex={0}
        title="Tap to open combat panel"
        onClick={() => setExpandedNotify(true)}
        onKeyDown={(e) => {
          if (e.key === 'Enter' || e.key === ' ') {
            e.preventDefault()
            setExpandedNotify(true)
          }
        }}
      >
        <div className="combat-dock-toolbar">
          <span className="combat-dock-meta grow">{collapsedMeta}</span>
          {beginButton}
        </div>
      </div>
    )
  }

  return (
    <div className="combat-dock" data-combat-dock="">
      {compact ? (
        <div className="combat-dock-header">
          <strong>{title}</strong>
          <span className="combat-dock-meta">{inSelect ? `${pending.length} pending` : null}</span>
          <button type="button" className="combat-dock-done" onClick={() => setExpandedNotify(false)}>
            Done
          </button>
        </div>
      ) : (
        <div className="combat-dock-toolbar">
          <strong className="combat-dock-title">{title}</strong>
          {inSelect ? <span className="combat-dock-meta grow">{pending.length} pending</span> : <span className="grow" />}
        </div>
      )}
      {pendingChips}
      {selectHint ? <p className="combat-dock-hint">{selectHint}</p> : null}
      {beginButton}
    </div>
  )
}
