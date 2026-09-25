import type { Purchases } from '../api/types'
import {
  structureAbbrev,
  structureCost,
  structureName,
  unitCost,
  unitName,
} from '../board/catalog'
import { unitSilhouetteByName } from '../units/silhouettes'
import { pendingStructureCount } from '../mobilization/mobilizationHelpers'
import type { DockChipItem } from '../ui/DockChip'

export type PendingPurchaseChip = {
  readonly item: DockChipItem
  readonly qty: number
  readonly totalIpc: number
}

/** DockChip rows from committed `pending_purchases` (units + structures; no repairs). */
export function pendingPurchaseChips(purchases: Purchases): PendingPurchaseChip[] {
  const chips: PendingPurchaseChip[] = []
  for (const stack of purchases.units) {
    if (stack.count <= 0) continue
    const name = unitName(stack.unit)
    const totalIpc = stack.count * unitCost(stack.unit)
    chips.push({
      item: {
        id: `u-${stack.unit}`,
        name,
        costLabel: `${totalIpc} IPC`,
        wide: unitSilhouetteByName(name)?.aspect === 2,
      },
      qty: stack.count,
      totalIpc,
    })
  }
  for (const order of purchases.structures) {
    if (order.count <= 0) continue
    const totalIpc = order.count * structureCost(order.structure)
    chips.push({
      item: {
        id: `s-${order.structure}`,
        name: structureName(order.structure),
        costLabel: `${totalIpc} IPC`,
        glyph: structureAbbrev(order.structure),
      },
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

export function pendingPurchaseIpc(purchases: Purchases): number {
  let total = 0
  for (const stack of purchases.units) {
    total += stack.count * unitCost(stack.unit)
  }
  for (const order of purchases.structures) {
    total += order.count * structureCost(order.structure)
  }
  return total
}
