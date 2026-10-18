import type { BoardLayer, TerritoryId, UnitStackIds } from '../api/types'

/**
 * Fully addressed board stack. Every grouping policy needs this — including
 * future ellipsis bags where members share no visual identity.
 */
export type StackChipMember = {
  readonly layer: BoardLayer
  readonly stackIndex: number
  readonly stack: UnitStackIds
}

/**
 * Collapsed-chip appearance. Only `unit` is implemented today; `stripes` /
 * `ellipsis` (and others) can extend this union without reshaping members.
 */
export type ChipFace = {
  readonly kind: 'unit'
  readonly unit: number
  readonly power: number
  readonly damaged: boolean
}

/**
 * One board chip that may stand for several stacks. Presentation is `face`;
 * selection always goes through `members`.
 */
export type StackChipGroup = {
  readonly key: string
  readonly face: ChipFace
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

function unitFace(stack: UnitStackIds): ChipFace {
  return {
    kind: 'unit',
    unit: stack.unit,
    power: stack.power,
    damaged: damagedFlag(stack),
  }
}

/** Stable fingerprint of everything that must match for fuel-split grouping. */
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

/** Group key for the identical-except-fuel policy (layer-scoped). */
export function fuelSplitGroupKey(layer: BoardLayer, stack: UnitStackIds): string {
  return `fuel:${layer}:${identityExcludingFuel(stack)}`
}

function fuelOrdinal(stack: UnitStackIds): number {
  const fuel = stack.abilities?.fuel
  if (fuel === undefined || fuel === null) return Number.POSITIVE_INFINITY
  return Number(fuel)
}

function compareFuelSplitMembers(a: StackChipMember, b: StackChipMember): number {
  const fuelCmp = fuelOrdinal(a.stack) - fuelOrdinal(b.stack)
  if (fuelCmp !== 0) return fuelCmp
  return a.stackIndex - b.stackIndex
}

/**
 * Policy: merge stacks that are identical except `abilities.fuel`.
 * Collapsed face is the shared unit silhouette / power color.
 */
export function groupIdenticalExceptFuel(
  members: readonly StackChipMember[],
): StackChipGroup[] {
  const byKey = new Map<string, StackChipMember[]>()
  const order: string[] = []
  for (const member of members) {
    const key = fuelSplitGroupKey(member.layer, member.stack)
    const existing = byKey.get(key)
    if (existing) {
      existing.push(member)
    } else {
      byKey.set(key, [member])
      order.push(key)
    }
  }
  return order.map((key) => {
    const groupMembers = [...byKey.get(key)!].sort(compareFuelSplitMembers)
    return {
      key,
      face: unitFace(groupMembers[0]!.stack),
      members: groupMembers,
    }
  })
}

/**
 * Build chip groups for a territory's stacks.
 * Policies run in order; add transport-cargo / ally-rollup / … here later.
 * Ellipsis overflow is a post-layout pass, not a policy in this list.
 */
export function groupStackChips(members: readonly StackChipMember[]): StackChipGroup[] {
  return groupIdenticalExceptFuel(members)
}
