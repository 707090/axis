/** Re-export OpenAPI-generated wire types used by the app and board. */
export type {
  ActiveBattle,
  AircraftStack,
  AttackOrder,
  BattleKind,
  CarrierStack,
  CombatHits,
  ErrorBody as ApiErrorBody,
  GameResponse,
  GameState,
  GameSummary,
  GenericStack,
  HitConstraint,
  MobilizationAction,
  PendingBattle,
  PhaseAction,
  PowerId,
  PurchaseAction,
  TerritoryId,
  TurnPhase,
  UnitId,
  UnitMove,
  UnitMovement,
  UnitStack,
  UnitStacks,
} from './generated/types.gen'

/** Board code alias for the internally tagged stack union. */
export type { UnitStack as UnitStackIds } from './generated/types.gen'

/** Catalog-only ID alias (not an HTTP schema). */
export type AllianceId = number
