import type { GameState, PhaseAction, TerritoryId, UnitMove } from '../api/types'
import type { DraftSlotKey, StackDraftKey } from './types'

export type { DraftSlotKey, StackDraftKey } from './types'

type MoveDraftAction =
  | Extract<PhaseAction, { kind: 'CombatMove' }>
  | Extract<PhaseAction, { kind: 'NoncombatMove' }>
  | Extract<PhaseAction, { kind: 'StrandedAircraftLanding' }>

export function isMoveDraftAction(
  action: PhaseAction | null | undefined,
): action is MoveDraftAction {
  return (
    action?.kind === 'CombatMove' ||
    action?.kind === 'NoncombatMove' ||
    action?.kind === 'StrandedAircraftLanding'
  )
}

/** Flat UnitMoves from the draft action. */
export function movesFromPhaseAction(
  action: PhaseAction | null | undefined,
): readonly UnitMove[] {
  if (!isMoveDraftAction(action)) return []
  return action.moves
}

/** Map wire moves onto origin stacks so observer chips show queued counts. */
export function draftedByStackFromMoves(
  state: GameState,
  moves: readonly UnitMove[],
): Map<StackDraftKey, number> {
  const map = new Map<StackDraftKey, number>()
  for (const move of moves) {
    const stacks = state.board.default[String(move.origin)] ?? []
    let remaining = move.stack.count
    for (let stackIndex = 0; stackIndex < stacks.length && remaining > 0; stackIndex++) {
      const stack = stacks[stackIndex]
      if (
        !stack ||
        stack.power !== move.stack.power ||
        stack.unit !== move.stack.unit ||
        Boolean(stack.moved) !== Boolean(move.stack.moved) ||
        JSON.stringify(stack.abilities) !== JSON.stringify(move.stack.abilities)
      ) {
        continue
      }
      const key = `${move.origin}:${stackIndex}` as StackDraftKey
      const already = map.get(key) ?? 0
      const capacity = Math.max(0, stack.count - already)
      if (capacity <= 0) continue
      const take = Math.min(capacity, remaining)
      map.set(key, already + take)
      remaining -= take
    }
  }
  return map
}

export function draftEntriesFromMoves(
  moves: readonly UnitMove[],
): { key: DraftSlotKey; move: UnitMove }[] {
  return moves.map((move, index) => {
    let dest: TerritoryId = move.origin
    for (let i = move.path.length - 1; i >= 0; i--) {
      const step = move.path[i]
      if (step && step.kind === 'Travel') {
        dest = step.territory
        break
      }
    }
    return {
      key: `${move.origin}:${index}:${dest}:${move.destination_layer ?? 'default'}` as DraftSlotKey,
      move,
    }
  })
}
