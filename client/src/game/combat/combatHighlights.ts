import type { PendingBattle, TerritoryId, TurnPhase, UnitMoves } from '../api/types'
import {
  isCombatAttackerDecisionPhase,
  isCombatPhase,
  isCommitInterceptorsPhase,
  isStrategicBombingPhase,
} from '../turnPhase'
import {
  CHOOSABLE_HIGHLIGHT,
  EMPTY_HIGHLIGHTS,
  QUEUED_HIGHLIGHT,
  RETREAT_HIGHLIGHT,
  SELECTED_HIGHLIGHT,
  type Highlight,
} from '../board/boardHighlights'

export type CombatHighlightInput = {
  phase: TurnPhase
  pending: readonly PendingBattle[]
  resolvable: readonly PendingBattle[]
  selectedTerritoryId: TerritoryId | null
  activeTerritoryId: TerritoryId | null
  retreatDestinationIds: readonly TerritoryId[]
  relatedSeaIds: readonly TerritoryId[]
  /** Eligible rocket targets while in SelectRocketTarget (empty otherwise). */
  rocketTargetIds?: readonly TerritoryId[]
}

/** Lower rank yields when the same territory is painted twice. */
const HIGHLIGHT_RANK = new Map<Highlight, number>([
  [QUEUED_HIGHLIGHT, 1],
  [CHOOSABLE_HIGHLIGHT, 2],
  [RETREAT_HIGHLIGHT, 2],
  [SELECTED_HIGHLIGHT, 3],
])

/** Conduct Combat family (not Combat Move): Combat*, CommitInterceptors, StrategicBombing, SelectRocketTarget. */
export function isCombatFamilyPhase(phase: TurnPhase): boolean {
  return (
    phase.kind === 'CombatSelectBattle' ||
    phase.kind === 'SelectRocketTarget' ||
    isCommitInterceptorsPhase(phase) ||
    isStrategicBombingPhase(phase) ||
    isCombatPhase(phase)
  )
}

/**
 * Unload seas for an amphibious land from `turn_history.combat_unloads` — each entry is an
 * abbreviated "tail" move (`origin` is the carrier's resting sea zone, its single path step is
 * the `Unload` into the land).
 */
export function relatedSeaIdsForLand(
  combatUnloads: UnitMoves,
  land: TerritoryId,
): TerritoryId[] {
  const ids: TerritoryId[] = []
  const seen = new Set<number>()
  for (const move of combatUnloads.moves) {
    const unload = move.path[0]
    if (unload?.kind !== 'Unload' || unload.territory !== land || seen.has(move.origin)) continue
    seen.add(move.origin)
    ids.push(move.origin)
  }
  return ids
}

export function combatHighlights(input: CombatHighlightInput): ReadonlyMap<TerritoryId, Highlight> {
  if (!isCombatFamilyPhase(input.phase)) return EMPTY_HIGHLIGHTS

  const byId = new Map<TerritoryId, Highlight>()
  const setHighlight = (id: TerritoryId, paint: Highlight) => {
    const prev = byId.get(id)
    if (prev === undefined || (HIGHLIGHT_RANK.get(paint) ?? 0) >= (HIGHLIGHT_RANK.get(prev) ?? 0)) {
      byId.set(id, paint)
    }
  }

  if (input.phase.kind === 'CombatSelectBattle') {
    for (const battle of input.pending) {
      const resolvable = input.resolvable.some(
        (entry) => entry.territory === battle.territory && entry.kind === battle.kind,
      )
      if (resolvable) {
        if (!battle.trivial) setHighlight(battle.territory, CHOOSABLE_HIGHLIGHT)
      } else {
        setHighlight(battle.territory, QUEUED_HIGHLIGHT)
      }
    }
    const selected = input.selectedTerritoryId
    const selectedBattle =
      selected === null
        ? undefined
        : input.resolvable.find((battle) => battle.territory === selected && !battle.trivial)
    if (selectedBattle) {
      setHighlight(selectedBattle.territory, SELECTED_HIGHLIGHT)
      if (selectedBattle.kind === 'Amphibious') {
        for (const sea of input.relatedSeaIds) setHighlight(sea, SELECTED_HIGHLIGHT)
      }
    }
  } else if (isCommitInterceptorsPhase(input.phase)) {
    for (const battle of input.pending) {
      if (battle.kind === 'StrategicBombing') {
        setHighlight(battle.territory, CHOOSABLE_HIGHLIGHT)
      }
    }
  } else if (input.phase.kind === 'SelectRocketTarget') {
    if (input.activeTerritoryId !== null) setHighlight(input.activeTerritoryId, SELECTED_HIGHLIGHT)
    for (const id of input.rocketTargetIds ?? []) {
      setHighlight(id, CHOOSABLE_HIGHLIGHT)
    }
    const selected = input.selectedTerritoryId
    if (selected !== null && (input.rocketTargetIds ?? []).includes(selected)) {
      setHighlight(selected, SELECTED_HIGHLIGHT)
    }
  } else {
    if (input.activeTerritoryId !== null) setHighlight(input.activeTerritoryId, SELECTED_HIGHLIGHT)
    for (const sea of input.relatedSeaIds) setHighlight(sea, SELECTED_HIGHLIGHT)
    if (isCombatAttackerDecisionPhase(input.phase)) {
      for (const id of input.retreatDestinationIds) setHighlight(id, RETREAT_HIGHLIGHT)
    }
  }

  return byId
}
