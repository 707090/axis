import type { BoardLayer, UnitStackIds } from '../api/types'

/** One board stack that participates in a chip group. */
export type StackChipMember = {
  readonly stack: UnitStackIds
  readonly layer: BoardLayer
  readonly stackIndex: number
}

/**
 * Visually identical stacks that share one collapsed board chip.
 * Members differ only by ability state the map chip does not show (fuel, cargo, …).
 */
export type StackChipGroup = {
  /** Stable id within a territory: layer + unit + power + damaged. */
  readonly key: string
  readonly layer: BoardLayer
  readonly unit: number
  readonly power: number
  readonly damaged: boolean
  readonly members: readonly StackChipMember[]
}

/** Which multi-stack group is open in the Pixi expand panel (at most one). */
export type ExpandedStackGroupId = {
  readonly territoryId: number
  readonly groupKey: string
}

function damagedFlag(stack: UnitStackIds): boolean {
  return stack.abilities?.sustain_damage === true
}

/** Group key for stacks that share icon, fill, layer badge, and damage marker. */
export function stackChipGroupKey(
  layer: BoardLayer,
  stack: UnitStackIds,
): string {
  return `${layer}:${stack.unit}:${stack.power}:${damagedFlag(stack) ? '1' : '0'}`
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

/** Short note so expand-panel members can be told apart (fuel, cargo, …). */
export function stackChipMemberNote(stack: UnitStackIds): string {
  const parts: string[] = []
  const fuel = stack.abilities?.fuel
  if (fuel !== undefined && fuel !== null) parts.push(`f${fuel}`)
  if (stack.abilities?.sustain_damage === true) parts.push('*')
  const cargo = stack.abilities?.cargo
  if (cargo && cargo.length > 0) parts.push(`c${cargo.length}`)
  if (stack.moved === true) parts.push('moved')
  return parts.join(' ')
}

/**
 * Collapse same-looking stacks into groups. Singleton groups select directly;
 * multi-member groups open a Pixi expand panel of member chips before select.
 */
export function groupStackChips(stacks: readonly StackChipMember[]): StackChipGroup[] {
  const byKey = new Map<string, StackChipMember[]>()
  const order: string[] = []
  for (const member of stacks) {
    const key = stackChipGroupKey(member.layer, member.stack)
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
      layer: head.layer,
      unit: head.stack.unit,
      power: head.stack.power,
      damaged: damagedFlag(head.stack),
      members,
    }
  })
}
