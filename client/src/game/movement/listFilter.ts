import type { TerritoryId } from '../api/types'

/** Queued-move list filter driven by board clicks (territory / stack / travel edge). */
export type ListFilter =
  | { kind: 'none' }
  | { kind: 'territory'; territoryId: TerritoryId }
  | { kind: 'stack'; origin: TerritoryId; stackIndex: number }
  | { kind: 'edge'; from: TerritoryId; to: TerritoryId }

export const NO_LIST_FILTER: ListFilter = { kind: 'none' }

export function listFilterActive(filter: ListFilter): boolean {
  return filter.kind !== 'none'
}
