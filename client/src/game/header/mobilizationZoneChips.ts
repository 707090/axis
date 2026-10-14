import type { Purchases } from '../api/types'
import type { GameConfig } from '../board/gameConfig'
import { pendingStructureCount } from '../mobilization/mobilizationHelpers'
import { chipFromStructure, chipFromUnit, type ChipItem } from '../ui/Chip'

export type MobilizationZoneChip = {
  readonly item: ChipItem
  readonly qty: number
  readonly totalIpc: number
}

/** Chip rows from committed `mobilization_zone` (units + structures; no repairs). */
export function mobilizationZoneChips(
  gameConfig: GameConfig,
  purchases: Purchases,
): MobilizationZoneChip[] {
  const chips: MobilizationZoneChip[] = []
  for (const stack of purchases.units) {
    if (stack.count <= 0) continue
    const totalIpc = stack.count * gameConfig.unitCost(stack.unit)
    chips.push({
      item: chipFromUnit(gameConfig, stack.unit, {
        id: `u-${stack.unit}`,
        costLabel: `${totalIpc} IPC`,
      }),
      qty: stack.count,
      totalIpc,
    })
  }
  for (const order of purchases.structures) {
    if (order.count <= 0) continue
    const totalIpc = order.count * gameConfig.structureCost(order.structure)
    chips.push({
      item: chipFromStructure(gameConfig, order.structure, {
        id: `s-${order.structure}`,
        costLabel: `${totalIpc} IPC`,
      }),
      qty: order.count,
      totalIpc,
    })
  }
  return chips
}

export function mobilizationZoneQty(purchases: Purchases): number {
  const units = purchases.units.reduce((sum, stack) => sum + stack.count, 0)
  return units + pendingStructureCount(purchases.structures)
}

export function mobilizationZoneIpc(gameConfig: GameConfig, purchases: Purchases): number {
  let total = 0
  for (const stack of purchases.units) {
    total += stack.count * gameConfig.unitCost(stack.unit)
  }
  for (const order of purchases.structures) {
    total += order.count * gameConfig.structureCost(order.structure)
  }
  return total
}
