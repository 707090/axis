import type { BoardLayer, TerritoryId, UnitStackIds } from '../api/types'

/**
 * One stack inside a fuel-split group. Layer and other shared identity live on
 * the group; members only differ by fuel (and count / board index).
 */
export type StackChipMember = {
  readonly stack: UnitStackIds
  readonly stackIndex: number
}

/**
 * Visually identical stacks that share one collapsed board chip.
 * Grouping rule: same layer and identical stacks except `abilities.fuel`.
 */
export type StackChipGroup = {
  /** Stable id within a territory: layer + identity excluding fuel. */
  readonly key: string
  readonly layer: BoardLayer
  readonly unit: number
  readonly power: number
  readonly damaged: boolean
  readonly members: readonly StackChipMember[]
}

/** Which multi-stack group is open in the Pixi expand panel (at most one). */
export type ExpandedStackGroupId = {
  readonly territoryId: TerritoryId
  readonly groupKey: string
}

function damagedFlag(stack: UnitStackIds): boolean {
  return stack.abilities?.sustain_damage === true
}

/** Stable fingerprint of everything that must match for two stacks to group. */
function identityExcludingFuel(stack: UnitStackIds): string {
  const abilities = stack.abilities ?? {}
  const parts: string[] = []
  for (const key of Object.keys(abilities).sort()) {
    if (key === 'fuel') continue
    const value = (abilities as Record<string, unknown>)[key]
    parts.push(`${key}=${JSON.stringify(value)}`)
  }
  return [
    stack.unit,
    stack.power,
    stack.moved === true ? '1' : '0',
    parts.join(';'),
  ].join(':')
}

/** Group key for stacks that are identical except fuel. */
export function stackChipGroupKey(layer: BoardLayer, stack: UnitStackIds): string {
  return `${layer}:${identityExcludingFuel(stack)}`
}

function fuelOrdinal(stack: UnitStackIds): number {
  const fuel = stack.abilities?.fuel
  if (fuel === undefined || fuel === null) return Number.POSITIVE_INFINITY
  return Number(fuel)
}

/** Sort members so the expand panel lists fuel ascending, then board index. */
export function compareStackChipMembers(a: StackChipMember, b: StackChipMember): number {
  const fuelCmp = fuelOrdinal(a.stack) - fuelOrdinal(b.stack)
  if (fuelCmp !== 0) return fuelCmp
  return a.stackIndex - b.stackIndex
}

/** Fuel label so expand-panel members can be told apart. */
export function stackChipMemberNote(stack: UnitStackIds): string {
  const fuel = stack.abilities?.fuel
  if (fuel === undefined || fuel === null) return ''
  return `f${fuel}`
}

/**
 * Collapse fuel-split stacks on one board layer into groups.
 * Singleton groups select directly; multi-member groups open the expand panel.
 */
export function groupStackChips(
  layer: BoardLayer,
  stacks: readonly StackChipMember[],
): StackChipGroup[] {
  const byKey = new Map<string, StackChipMember[]>()
  const order: string[] = []
  for (const member of stacks) {
    const key = stackChipGroupKey(layer, member.stack)
    const existing = byKey.get(key)
    if (existing) {
      existing.push(member)
    } else {
      byKey.set(key, [member])
      order.push(key)
    }
  }
  return order.map((key) => {
    const members = [...byKey.get(key)!].sort(compareStackChipMembers)
    const head = members[0]!
    return {
      key,
      layer,
      unit: head.stack.unit,
      power: head.stack.power,
      damaged: damagedFlag(head.stack),
      members,
    }
  })
}
