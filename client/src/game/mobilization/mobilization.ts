import type { GameState, MobilizationSite } from '../api/types'
import type { GameConfig } from '../board/gameConfig'
import { mobilizationSites } from '../engine'
import type { MobilizationData } from './mobilizationHelpers'
import {
  compareMobilizationSites,
  eligibleStructureTerritories,
  pendingPurchaseUnits,
  pendingStructureCount,
} from './mobilizationHelpers'

export type { MobilizeDest, MobilizationData } from './mobilizationHelpers'
export * from './mobilizationHelpers'

/** Eligible mobilize factories from the shared engine query (same list action validation uses). */
export function mobilizationTerritories(
  gameConfig: GameConfig,
  state: GameState,
): readonly MobilizationSite[] {
  return mobilizationSites(state).sort((left, right) =>
    compareMobilizationSites(gameConfig, left, right),
  )
}

/** Fetches mobilization action data from game state for a mobilization session. */
export function fetchMobilizationData(gameConfig: GameConfig, state: GameState): MobilizationData {
  const pendingStructures = state.pending_purchases.structures
  return {
    currentPower: state.current_power,
    territories: mobilizationTerritories(gameConfig, state),
    pendingUnits: pendingPurchaseUnits(state),
    pendingStructures,
    pendingStructuresCount: pendingStructureCount(pendingStructures),
    eligibleStructureTerritories: eligibleStructureTerritories(gameConfig, state),
  }
}
