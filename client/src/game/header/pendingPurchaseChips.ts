import type { Purchases } from '../api/types'
import {
  structureAbbrev,
  structureCost,
  structureName,
  unitAbbrev,
  unitCost,
  unitName,
} from '../board/catalog'
import { unitSilhouetteByName } from '../units/silhouettes'
import { pendingStructureCount } from '../mobilization/mobilizationHelpers'

export type PendingPurchaseChip = {
  readonly id: string
  readonly name: string
  readonly abbrev: string
  readonly qty: number
  readonly unitCost: number
  readonly wide: boolean
}

/** Presentational chips from committed `pending_purchases` (units + structures; no repairs). */
export function pendingPurchaseChips(purchases: Purchases): PendingPurchaseChip[] {
  const chips: PendingPurchaseChip[] = []
  for (const stack of purchases.units) {
    if (stack.count <= 0) continue
    const name = unitName(stack.unit)
    chips.push({
      id: `u-${stack.unit}`,
      name,
      abbrev: unitAbbrev(stack.unit),
      qty: stack.count,
      unitCost: unitCost(stack.unit),
      wide: unitSilhouetteByName(name)?.aspect === 2,
    })
  }
  for (const order of purchases.structures) {
    if (order.count <= 0) continue
    chips.push({
      id: `s-${order.structure}`,
      name: structureName(order.structure),
      abbrev: structureAbbrev(order.structure),
      qty: order.count,
      unitCost: structureCost(order.structure),
      wide: false,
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
