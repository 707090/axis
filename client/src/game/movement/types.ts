import type { BoardLayer, TerritoryId, UnitMove } from '../api/types'

/** Combat-move destination layers that the draft UI can select. */
export type MoveDestinationLayer = Extract<BoardLayer, 'default' | 'structure_airspace'>

/** One draft move: origin stack slot + destination + destination layer. */
export type DraftSlotKey = `${TerritoryId}:${number}:${TerritoryId}:${MoveDestinationLayer}`

/** Board stack identity for queued styling / remaining counts. */
export type StackDraftKey = `${TerritoryId}:${number}`

/** Drafted UnitMove; SBR vs assault is `move.destination_layer`. */
export type DraftTrailMove = {
  move: UnitMove
}
