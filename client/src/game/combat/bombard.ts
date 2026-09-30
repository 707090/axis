import type { AbilityState, PhaseAction, TurnPhase, UnitStack } from '../api/types'
import type { BombardSelectionQuery } from '../engine/bombardSelection'
import { isCombatSelectBombardmentPhase } from '../turnPhase'
import { cloneAbilities } from './casualties'

/** Tooltip when a combat-moved firer is locked (canvas combat-dock-v2 wording). */
export const BOMBARD_MOVED_LOCK_TOOLTIP =
  'Ships which moved in the combat move to a friendly sea zone must participate in bombardment'

export type BombardChipRow = {
  key: string
  sea: number
  power: number
  unit: number
  /** Ships of this identity still eligible in the sea. */
  available: number
  moved: boolean
  bombardAttack: number
  abilities: AbilityState
}

export type BombardSeaSection = {
  sea: number
  unloadCap: number
  minArrived: number
  stacks: BombardChipRow[]
}

export function isBombardSelectPhase(phase: TurnPhase): boolean {
  return isCombatSelectBombardmentPhase(phase)
}

export function bombardChipKey(
  sea: number,
  stack: Pick<UnitStack, 'power' | 'unit'> & { moved?: boolean },
): string {
  return `${sea}:${stack.power}:${stack.unit}:${stack.moved ? 1 : 0}`
}

export function bombardChipLabel(abbrev: string, moved: boolean): string {
  return moved ? `${abbrev} (moved)` : abbrev
}

/** Flatten WASM bombard selection into per-sea tray rows. */
export function sectionsFromQuery(
  query: BombardSelectionQuery,
  bombardAttackOf: (unit: number) => number,
): BombardSeaSection[] {
  return query.seas.map((sea) => ({
    sea: sea.sea,
    unloadCap: sea.unload_cap,
    minArrived: sea.min_arrived,
    stacks: sea.eligible.map((stack) => {
      const moved = stack.moved === true
      return {
        key: bombardChipKey(sea.sea, { power: stack.power, unit: stack.unit, moved }),
        sea: sea.sea,
        power: stack.power,
        unit: stack.unit,
        available: stack.count,
        moved,
        bombardAttack: bombardAttackOf(stack.unit),
        abilities: cloneAbilities(stack.abilities),
      }
    }),
  }))
}

/** Sort key for default fill: moved first, then highest bombard roll. */
export function compareBombardDefaultOrder(a: BombardChipRow, b: BombardChipRow): number {
  if (a.moved !== b.moved) return a.moved ? -1 : 1
  if (a.bombardAttack !== b.bombardAttack) return b.bombardAttack - a.bombardAttack
  if (a.unit !== b.unit) return a.unit - b.unit
  return a.power - b.power
}

/**
 * Default firer assignment: fill each sea up to unload cap with moved ships first,
 * then highest bombard roll → lowest.
 */
export function defaultFillCounts(sections: BombardSeaSection[]): Record<string, number> {
  const counts: Record<string, number> = {}
  for (const section of sections) {
    let remaining = section.unloadCap
    const ordered = [...section.stacks].sort(compareBombardDefaultOrder)
    for (const row of ordered) {
      if (remaining <= 0) {
        counts[row.key] = 0
        continue
      }
      const take = Math.min(row.available, remaining)
      counts[row.key] = take
      remaining -= take
    }
  }
  return counts
}

export function emptyBombardCounts(sections: BombardSeaSection[]): Record<string, number> {
  return Object.fromEntries(sections.flatMap((section) => section.stacks.map((row) => [row.key, 0])))
}

export function selectedOnRow(counts: Record<string, number>, key: string): number {
  return counts[key] ?? 0
}

export function seaSelectedTotal(
  section: BombardSeaSection,
  counts: Record<string, number>,
): number {
  return section.stacks.reduce((sum, row) => sum + selectedOnRow(counts, row.key), 0)
}

export function seaArrivedSelected(
  section: BombardSeaSection,
  counts: Record<string, number>,
): number {
  return section.stacks.reduce(
    (sum, row) => sum + (row.moved ? selectedOnRow(counts, row.key) : 0),
    0,
  )
}

export function totalSelected(sections: BombardSeaSection[], counts: Record<string, number>): number {
  return sections.reduce((sum, section) => sum + seaSelectedTotal(section, counts), 0)
}

/** Whether current counts satisfy per-sea unload cap and min-arrived. */
export function bombardSelectionValid(
  sections: BombardSeaSection[],
  counts: Record<string, number>,
): boolean {
  for (const section of sections) {
    if (seaSelectedTotal(section, counts) > section.unloadCap) return false
    if (seaArrivedSelected(section, counts) < section.minArrived) return false
    for (const row of section.stacks) {
      if (selectedOnRow(counts, row.key) > row.available) return false
    }
  }
  return true
}

/**
 * Place (+1) / undeploy (−1) for one chip. Moved ships already on the battlefield
 * cannot undeploy. Gestures are not inverted by tray.
 */
export function adjustBombardCount(
  sections: BombardSeaSection[],
  counts: Record<string, number>,
  key: string,
  delta: number,
): Record<string, number> {
  if (delta === 0) return counts
  const row = sections.flatMap((section) => section.stacks).find((entry) => entry.key === key)
  if (!row) return counts
  const section = sections.find((entry) => entry.sea === row.sea)
  if (!section) return counts
  const current = selectedOnRow(counts, key)
  if (delta < 0) {
    if (current <= 0) return counts
    if (row.moved) return counts
    return { ...counts, [key]: current - 1 }
  }
  if (current >= row.available) return counts
  if (seaSelectedTotal(section, counts) >= section.unloadCap) return counts
  return { ...counts, [key]: current + 1 }
}

/** Remaining ships of this identity still on the at-sea tray. */
export function atSeaRemaining(row: BombardChipRow, counts: Record<string, number>): number {
  return row.available - selectedOnRow(counts, row.key)
}

/**
 * At-sea tray: lock only when every moved ship of this stack is already firing.
 * Battlefield tray: combat-moved ships are always locked.
 */
export function bombardChipEnabled(
  row: BombardChipRow,
  counts: Record<string, number>,
  tray: 'sea' | 'battlefield',
): boolean {
  if (tray === 'battlefield') return !row.moved
  return !(row.moved && atSeaRemaining(row, counts) === 0)
}

export function canPlaceBombard(
  section: BombardSeaSection,
  row: BombardChipRow,
  counts: Record<string, number>,
  tray: 'sea' | 'battlefield',
): boolean {
  if (!bombardChipEnabled(row, counts, tray)) return false
  return atSeaRemaining(row, counts) > 0 && seaSelectedTotal(section, counts) < section.unloadCap
}

export function canUndeployBombard(
  row: BombardChipRow,
  counts: Record<string, number>,
  tray: 'sea' | 'battlefield',
): boolean {
  if (!bombardChipEnabled(row, counts, tray)) return false
  if (row.moved) return false
  return selectedOnRow(counts, row.key) > 0
}

export function buildBombardAction(
  land: number,
  sections: BombardSeaSection[],
  counts: Record<string, number>,
): PhaseAction {
  const selections: Array<{ sea: number; land: number; stack: UnitStack }> = []
  for (const section of sections) {
    for (const row of section.stacks) {
      const count = selectedOnRow(counts, row.key)
      if (count <= 0) continue
      const stack: UnitStack = {
        power: row.power,
        unit: row.unit,
        count,
        moved: row.moved,
        abilities: cloneAbilities(row.abilities),
      }
      selections.push({ sea: section.sea, land, stack })
    }
  }
  return { kind: 'SelectBombardment', SelectBombardment: selections }
}

/** Inverse of `buildBombardAction` for multi-client draft hydrate. */
export function countsFromBombardAction(
  sections: BombardSeaSection[],
  action: PhaseAction | null,
): Record<string, number> {
  const counts: Record<string, number> = {}
  for (const section of sections) {
    for (const row of section.stacks) {
      counts[row.key] = 0
    }
  }
  if (action?.kind !== 'SelectBombardment') return counts
  for (const selection of action.SelectBombardment) {
    const key = bombardChipKey(selection.sea, {
      power: selection.stack.power,
      unit: selection.stack.unit,
      moved: selection.stack.moved === true,
    })
    if (key in counts) {
      counts[key] = selection.stack.count
    }
  }
  return counts
}

export function bombardConfirmLabel(selectedTotal: number): string {
  if (selectedTotal === 0) return 'Skip bombardment'
  return `Fire ${selectedTotal} ${selectedTotal === 1 ? 'ship' : 'ships'}`
}
