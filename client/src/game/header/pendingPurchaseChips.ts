import type { Purchases } from '../api/types'
import type { GameConfig } from '../board/gameConfig'
import { pendingStructureCount } from '../mobilization/mobilizationHelpers'
import { chipFromStructure, chipFromUnit, type ChipItem } from '../ui/Chip'

export type PendingPurchaseChip = {
  readonly item: ChipItem
  readonly qty: number
  readonly totalIpc: number
}

/** Chip rows from committed `pending_purchases` (units + structures; no repairs). */
export function pendingPurchaseChips(
  gameConfig: GameConfig,
  purchases: Purchases,
): PendingPurchaseChip[] {
  const chips: PendingPurchaseChip[] = []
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

export function pendingPurchaseQty(purchases: Purchases): number {
  const units = purchases.units.reduce((sum, stack) => sum + stack.count, 0)
  return units + pendingStructureCount(purchases.structures)
}

export function pendingPurchaseIpc(gameConfig: GameConfig, purchases: Purchases): number {
  let total = 0
  for (const stack of purchases.units) {
    total += stack.count * gameConfig.unitCost(stack.unit)
  }
  for (const order of purchases.structures) {
    total += order.count * gameConfig.structureCost(order.structure)
  }
  return total
}
