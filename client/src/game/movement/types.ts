import type { BoardLayer, TerritoryId } from '../api/types'

/** One draft move: origin stack slot + destination + destination layer. */
export type DraftSlotKey = `${TerritoryId}:${number}:${TerritoryId}:${BoardLayer}`

/** Board stack identity for queued styling / remaining counts. */
export type StackDraftKey = `${TerritoryId}:${number}`
