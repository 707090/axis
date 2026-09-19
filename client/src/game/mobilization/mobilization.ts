import type { GameState, MobilizationSite } from '../api/types'
import { describeTerritory } from '../board/catalog'
import { mobilizationSites } from '../engine'
import type { MobilizationData } from './mobilizationHelpers'
import {
  eligibleStructureTerritories,
  pendingPurchaseUnits,
  pendingStructureCount,
} from './mobilizationHelpers'

export type { MobilizeDest, MobilizationData } from './mobilizationHelpers'
export * from './mobilizationHelpers'

/** Eligible mobilize factories from the shared engine query (same list action validation uses). */
export function mobilizationTerritories(state: GameState): readonly MobilizationSite[] {
  return mobilizationSites(state).sort((left, right) =>
    describeTerritory(left.territory).name.localeCompare(
      describeTerritory(right.territory).name,
    ),
  )
}

/** Fetches mobilization action data from game state for a mobilization session. */
export function fetchMobilizationData(state: GameState): MobilizationData {
  const pendingStructures = state.pending_purchases.structures
  return {
    currentPower: state.current_power,
    territories: mobilizationTerritories(state),
    pendingUnits: pendingPurchaseUnits(state),
    pendingStructures,
    pendingStructuresCount: pendingStructureCount(pendingStructures),
    eligibleStructureTerritories: eligibleStructureTerritories(state),
  }
}
