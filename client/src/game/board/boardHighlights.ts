import { useMemo } from 'react'
import type { GameState, TerritoryId, UnitMove } from '../api/types'
import type { MobilizationBoardChrome } from '../mobilization/MobilizationDock'
import {
  combatMoveTargetIds,
  type CombatOrderKind,
  type SelectedStack,
} from '../movement/moveQueue'

export type BoardHighlightSources = {
  readonly canAct: boolean
  readonly selectedStack: SelectedStack | null
  readonly selectedDraftMove: UnitMove | undefined
  readonly combatOrderKind: CombatOrderKind | undefined
  /** When set (active mobilization chrome), these ids win over combat highlights. */
  readonly mobilizationChrome: MobilizationBoardChrome | null
}

/**
 * Pure merge of board territory highlights: mobilization chrome when acting in
 * that phase, otherwise combat-move legal destinations.
 */
export function boardHighlightedTerritoryIds(
  state: GameState,
  sources: BoardHighlightSources,
): TerritoryId[] {
  const { canAct, mobilizationChrome } = sources
  if (canAct && state.phase === 'Mobilization' && mobilizationChrome) {
    return [...mobilizationChrome.highlightedTerritoryIds]
  }
  return combatMoveTargetIds(
    state,
    canAct ? sources.selectedStack : null,
    canAct ? sources.selectedDraftMove : undefined,
    canAct ? sources.combatOrderKind : undefined,
  )
}

/** Memoized board highlights for PlayerGameView. */
export function useBoardHighlights(
  state: GameState,
  sources: BoardHighlightSources,
): TerritoryId[] {
  const {
    canAct,
    selectedStack,
    selectedDraftMove,
    combatOrderKind,
    mobilizationChrome,
  } = sources
  return useMemo(
    () =>
      boardHighlightedTerritoryIds(state, {
        canAct,
        selectedStack,
        selectedDraftMove,
        combatOrderKind,
        mobilizationChrome,
      }),
    [
      state,
      canAct,
      selectedStack,
      selectedDraftMove,
      combatOrderKind,
      mobilizationChrome,
    ],
  )
}
