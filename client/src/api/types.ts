/** Catalog IDs are transparent u16 on the wire. */
export type PowerId = number
export type TerritoryId = number
export type UnitId = number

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

/** Wire form of live game state (fields the UI reads; stacks kept opaque for now). */
export type GameStateIds = {
  control: (PowerId | null)[]
  stacks: Record<string, unknown>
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
