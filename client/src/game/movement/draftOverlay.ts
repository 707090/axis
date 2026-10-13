import type { GameState, PhaseAction, TerritoryId, UnitMove, UnitStack } from '../api/types'
import type { DraftSlotKey, StackDraftKey } from './types'

export type { DraftSlotKey, StackDraftKey } from './types'

type MoveDraftAction =
  | Extract<PhaseAction, { kind: 'CombatMove' }>
  | Extract<PhaseAction, { kind: 'Move' }>

export function isMoveDraftAction(
  action: PhaseAction | null | undefined,
): action is MoveDraftAction {
  return action?.kind === 'CombatMove' || action?.kind === 'Move'
}

/** Flat UnitMoves from the draft action. */
export function movesFromPhaseAction(
  action: PhaseAction | null | undefined,
): readonly UnitMove[] {
  if (!isMoveDraftAction(action)) return []
  return action.moves
}

/** Same power/unit/moved/abilities — shared by origin peels and Load cargo claims. */
export function stackMatchesDraftIdentity(a: UnitStack, b: UnitStack): boolean {
  return (
    a.power === b.power &&
    a.unit === b.unit &&
    Boolean(a.moved) === Boolean(b.moved) &&
    JSON.stringify(a.abilities) === JSON.stringify(b.abilities)
  )
}

/**
 * Claim up to `count` units matching `identity` at `territory` onto `map`,
 * respecting each stack's remaining capacity after prior claims.
 */
export function claimUnitsOntoStacks(
  state: GameState,
  territory: TerritoryId,
  identity: UnitStack,
  count: number,
  map: Map<StackDraftKey, number>,
): void {
  if (count <= 0) return
  const stacks = state.board.default[String(territory)] ?? []
  let remaining = count
  for (let stackIndex = 0; stackIndex < stacks.length && remaining > 0; stackIndex++) {
    const stack = stacks[stackIndex]
    if (!stack || !stackMatchesDraftIdentity(stack, identity)) continue
    const key = `${territory}:${stackIndex}` as StackDraftKey
    const already = map.get(key) ?? 0
    const capacity = Math.max(0, stack.count - already)
    if (capacity <= 0) continue
    const take = Math.min(capacity, remaining)
    map.set(key, already + take)
    remaining -= take
  }
}

/** Fold Load-step cargo into the drafted-by-stack map (land embark pools). */
export function claimCargoLoadsOntoDraftedMap(
  state: GameState,
  moves: readonly UnitMove[],
  map: Map<StackDraftKey, number>,
): void {
  for (const move of moves) {
    for (const step of move.path) {
      if (step.kind !== 'Load') continue
      claimUnitsOntoStacks(state, step.territory, step.cargo, step.cargo.count, map)
    }
  }
}

/**
 * Undrafted units on `land` matching `identity` (board count minus draft claims).
 */
export function undraftedCountForIdentity(
  state: GameState,
  land: TerritoryId,
  identity: UnitStack,
  draftedByStack: ReadonlyMap<StackDraftKey, number>,
): number {
  const stacks = state.board.default[String(land)] ?? []
  let available = 0
  for (let stackIndex = 0; stackIndex < stacks.length; stackIndex++) {
    const stack = stacks[stackIndex]
    if (!stack || !stackMatchesDraftIdentity(stack, identity)) continue
    const drafted = draftedByStack.get(`${land}:${stackIndex}` as StackDraftKey) ?? 0
    available += Math.max(0, stack.count - drafted)
  }
  return available
}

/**
 * Clamp engine load candidates so each row cannot exceed undrafted land units
 * (pending land moves and other Load steps share one pool).
 */
export function clampLoadCandidatesToDraftPool(
  state: GameState,
  land: TerritoryId,
  candidates: readonly UnitStack[],
  draftedByStack: ReadonlyMap<StackDraftKey, number>,
): UnitStack[] {
  const out: UnitStack[] = []
  for (const candidate of candidates) {
    const available = undraftedCountForIdentity(state, land, candidate, draftedByStack)
    const count = Math.min(candidate.count, available)
    if (count > 0) {
      out.push(count === candidate.count ? candidate : { ...candidate, count })
    }
  }
  return out
}

/** Map wire moves onto origin stacks so observer chips show queued counts. */
export function draftedByStackFromMoves(
  state: GameState,
  moves: readonly UnitMove[],
): Map<StackDraftKey, number> {
  const map = new Map<StackDraftKey, number>()
  for (const move of moves) {
    claimUnitsOntoStacks(state, move.origin, move.stack, move.stack.count, map)
  }
  claimCargoLoadsOntoDraftedMap(state, moves, map)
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
