/** Catalog IDs are transparent u16 on the wire. */
export type PowerId = number
export type TerritoryId = number
export type UnitId = number
export type AllianceId = number

export type TurnPhase =
  | 'Purchase'
  | 'CombatMove'
  | 'CombatSelectBattle'
  | 'CombatAaaCasualties'
  | 'CombatAttackerSubmerge'
  | 'CombatDefenderSubmerge'
  | 'CombatDefenderFirstStrikeCasualties'
  | 'CombatAttackerFirstStrikeCasualties'
  | 'CombatDefenderCasualties'
  | 'CombatAttackerDecision'
  | 'NoncombatMove'
  | 'Mobilization'

export type UnitMoveIds = {
  path: TerritoryId[]
  unit: UnitId
  count: number
}

export type UnitMovementIds = {
  moves: UnitMoveIds[]
}

export type PurchaseActionIds = {
  orders: [UnitId, number][]
}

export type MobilizationActionIds = {
  placements: [UnitId, TerritoryId, number][]
}

/** Externally tagged `PhaseActionIds` — subset used by the first client slice. */
export type PhaseActionIds =
  | { Purchase: PurchaseActionIds }
  | { CombatMove: UnitMovementIds }
  | { NoncombatMove: UnitMovementIds }
  | { Mobilization: MobilizationActionIds }

export type GenericStackIds = {
  power: PowerId
  unit: UnitId
  count: number
  moved?: boolean
}

export type CarrierStackIds = {
  power: PowerId
  unit: UnitId
  cargo: UnitStackIds[]
  moved?: boolean
}

export type AircraftStackIds = {
  stack: GenericStackIds
  fuel: number
}

/** Externally tagged unit stack (wire form). */
export type UnitStackIds =
  | { Generic: GenericStackIds }
  | { Carrier: CarrierStackIds }
  | { Aircraft: AircraftStackIds }

export type UnitStacksIds = UnitStackIds[]

/** Wire form of live game state. */
export type GameStateIds = {
  control: (PowerId | null)[]
  /** Territory id → stacks (JSON object keys are decimal strings). */
  stacks: Record<string, UnitStacksIds>
  ipc: number[]
  current_power: PowerId
  phase: TurnPhase
  pending_purchases: [UnitId, number][]
  rng_seed: number
  active_battle: unknown | null
  pending_battles: unknown[]
}

export type GameSummary = {
  id: string
}

export type GameResponse = {
  id: string
  state: GameStateIds
  history_len: number
}

export type ApiErrorBody = {
  error: string
}
