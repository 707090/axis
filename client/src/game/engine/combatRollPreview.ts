import type { BattleSide, UnitAbilityTag, UnitStack } from '../api/types'

export type CombatRollSegment = {
  count: number
  bonus: number
  threshold: number
}

export type CombatRollGroup = {
  stack: UnitStack
  side: BattleSide
  segments: CombatRollSegment[]
  active_abilities: UnitAbilityTag[]
}

export type CombatDiceSlot = {
  side: BattleSide
  power: number
  unit: number | null
  threshold: number
}

/** Engine combat roll preview (WASM `combat_roll_preview` JSON). */
export type CombatRollPreview = {
  groups: CombatRollGroup[]
  bombard: CombatRollGroup[]
  dice_slots: CombatDiceSlot[]
  facility_aa: boolean
}
