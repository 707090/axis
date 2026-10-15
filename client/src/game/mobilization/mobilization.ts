import type { GameState, MobilizationSite } from '../api/types'
import type { GameConfig } from '../board/gameConfig'
import { mobilizationSites, type EngineQueries } from '../engine'
import type { MobilizationData } from './mobilizationHelpers'
import {
  compareMobilizationSites,
  eligibleStructureTerritories,
  mobilizationZoneUnits,
  pendingStructureCount,
} from './mobilizationHelpers'

export type { MobilizeDest, MobilizationData } from './mobilizationHelpers'
export * from './mobilizationHelpers'

/** Eligible mobilize factories from the shared engine query (same list action validation uses). */
export function mobilizationTerritories(
  queries: EngineQueries,
  gameConfig: GameConfig,
  state: GameState,
): readonly MobilizationSite[] {
  return mobilizationSites(queries, state).sort((left, right) =>
    compareMobilizationSites(gameConfig, left, right),
  )
}

/** Fetches mobilization action data from game state for the mobilization phase. */
export function fetchMobilizationData(
  queries: EngineQueries,
  gameConfig: GameConfig,
  state: GameState,
): MobilizationData {
  const pendingStructures = state.mobilization_zone.structures
  return {
    currentPower: state.current_power,
    territories: mobilizationTerritories(queries, gameConfig, state),
    pendingUnits: mobilizationZoneUnits(state),
    pendingStructures,
    pendingStructuresCount: pendingStructureCount(pendingStructures),
    eligibleStructureTerritories: eligibleStructureTerritories(gameConfig, state),
  }
}
