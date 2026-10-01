import type { TerritoryId, UnitMove } from '../api/types'
import type { GameConfig } from '../board/gameConfig'
import type { DraftSlotKey } from './types'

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

export function travelEdgesInMove(move: UnitMove): { from: TerritoryId; to: TerritoryId }[] {
  const edges: { from: TerritoryId; to: TerritoryId }[] = []
  let tip = move.origin
  for (const step of move.path) {
    if (step.kind === 'Travel') {
      edges.push({ from: tip, to: step.territory })
      tip = step.territory
    }
  }
  return edges
}

function moveTouchesTerritory(move: UnitMove, territoryId: TerritoryId): boolean {
  if (move.origin === territoryId) return true
  return move.path.some((step) => step.territory === territoryId)
}

function moveTouchesStack(
  key: DraftSlotKey,
  origin: TerritoryId,
  stackIndex: number,
): boolean {
  const match = /^(\d+):(\d+):/.exec(key)
  if (!match) return false
  return Number(match[1]) === origin && Number(match[2]) === stackIndex
}

function moveTouchesEdge(move: UnitMove, from: TerritoryId, to: TerritoryId): boolean {
  return travelEdgesInMove(move).some((edge) => edge.from === from && edge.to === to)
}

export type DraftEntry = {
  key: DraftSlotKey
  move: UnitMove
}

/** One dock queue row: every draft entry sharing the same origin/path/layer. */
export type PathGroup = {
  key: string
  entries: DraftEntry[]
  /** Representative move for PathMinis (identical path across the group). */
  move: UnitMove
}

/** Stable key for collapsing dock rows that share origin, path steps, and destination layer. */
export function draftPathKey(move: UnitMove): string {
  const layer = move.destination_layer ?? 'default'
  const steps = move.path
    .map((step) => {
      if (step.kind === 'Load') {
        const cargo = step.cargo
        return `Load:${step.territory}:${cargo.power}:${cargo.unit}:${cargo.count}:${cargo.moved ?? false}`
      }
      return `${step.kind}:${step.territory}`
    })
    .join('|')
  return `${move.origin}|${layer}|${steps}`
}

/**
 * Collapse filtered draft entries into path groups (first-seen path order).
 * Each group keeps one chip per draft entry.
 */
export function groupDraftEntriesByPath(entries: readonly DraftEntry[]): PathGroup[] {
  const groups: PathGroup[] = []
  const indexByKey = new Map<string, number>()
  for (const entry of entries) {
    const key = draftPathKey(entry.move)
    const existing = indexByKey.get(key)
    if (existing !== undefined) {
      groups[existing]!.entries.push(entry)
      continue
    }
    indexByKey.set(key, groups.length)
    groups.push({ key, entries: [entry], move: entry.move })
  }
  return groups
}

/** Filter queued draft rows for the move dock list. */
export function filterDraftEntries(
  entries: readonly DraftEntry[],
  filter: ListFilter,
): DraftEntry[] {
  if (filter.kind === 'none') return [...entries]
  if (filter.kind === 'territory') {
    return entries.filter((entry) => moveTouchesTerritory(entry.move, filter.territoryId))
  }
  if (filter.kind === 'stack') {
    return entries.filter((entry) =>
      moveTouchesStack(entry.key, filter.origin, filter.stackIndex),
    )
  }
  return entries.filter((entry) => moveTouchesEdge(entry.move, filter.from, filter.to))
}

/** Short label for the dock filter chip. */
export function listFilterLabel(gameConfig: GameConfig, filter: ListFilter): string {
  switch (filter.kind) {
    case 'none':
      return 'All moves'
    case 'territory':
      return gameConfig.describeTerritory(filter.territoryId).name
    case 'stack':
      return `Stack @ ${gameConfig.describeTerritory(filter.origin).name}`
    case 'edge':
      return `${gameConfig.describeTerritory(filter.from).name} → ${gameConfig.describeTerritory(filter.to).name}`
  }
}
