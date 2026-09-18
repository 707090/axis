import type { TerritoryId, UnitMove } from '../api/types'

/** Assault vs strategic bombing combat-move channel. */
export type CombatOrderKind = 'assault' | 'sbr'

/** One draft move: origin stack slot + destination + combat channel. */
export type DraftSlotKey = `${TerritoryId}:${number}:${TerritoryId}:${CombatOrderKind}`

/** Board stack identity for queued styling / remaining counts. */
export type StackDraftKey = `${TerritoryId}:${number}`

/** Drafted UnitMove plus which CombatMove array it belongs to. */
export type DraftTrailMove = {
  move: UnitMove
  channel: CombatOrderKind
}
