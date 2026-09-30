import type {
  AbilityState,
  AttackOrder,
  BoardLayer,
  LayeredUnitStacks,
  PhaseAction,
  PowerId,
  TerritoryId,
  TurnPhase,
  UnitStack,
  UnitStacks,
} from '../api/types'
import { isStrategicBombingPhase } from '../turnPhase'
import { RETREAT_IN_PLACE } from '../engine'

export { RETREAT_IN_PLACE }
export type EligibleCasualtyStack = {
  key: string
  layer: BoardLayer
  power: PowerId
  unit: UnitStack['unit']
  /** Ships of this identity on the board. */
  shipCount: number
  /**
   * Stepper maximum: ship count for submerge; hit-absorb slots for casualties
   * (undamaged SustainDamage ships contribute 2 slots each).
   */
  max: number
  abilities: AbilityState
}

/** Units available to assign; excess hits beyond this are wasted (overkill). */
export function eligibleCasualtyCapacity(eligible: EligibleCasualtyStack[]): number {
  return eligible.reduce((sum, stack) => sum + stack.max, 0)
}

/** Hits the player must assign: min(reported hits, eligible capacity). */
export function requiredAssignableCasualties(
  hitTotal: number,
  eligible: EligibleCasualtyStack[],
): number {
  return Math.min(hitTotal, eligibleCasualtyCapacity(eligible))
}

export function maxCountsForEligible(
  eligible: EligibleCasualtyStack[],
): Record<string, number> {
  return Object.fromEntries(eligible.map((stack) => [stack.key, stack.max]))
}

export function casualtyPhaseLabel(phase: TurnPhase): string {
  if (isStrategicBombingPhase(phase)) {
    switch (phase.step) {
      case 'FacilityAaaCasualties':
        return 'Strategic bombing AA casualties'
      case 'DefenderCasualties':
        return 'Interceptor casualties'
      case 'AttackerCasualties':
        return 'Escort / bomber casualties'
    }
  }
  switch (phase) {
    case 'CombatBombardCasualties':
      return 'Shore bombardment casualties'
    case 'CombatAaaCasualties':
      return 'Anti-aircraft casualties'
    case 'CombatAttackerSubmerge':
      return 'Attacker submerge'
    case 'CombatDefenderSubmerge':
      return 'Defender submerge'
    case 'CombatDefenderFirstStrikeCasualties':
      return 'Defender first-strike casualties'
    case 'CombatAttackerFirstStrikeCasualties':
      return 'Attacker first-strike casualties'
    case 'CombatDefenderCasualties':
      return 'Defender casualties'
    case 'CombatAttackerCasualties':
      return 'Attacker casualties'
    case 'CombatAttackerDecision':
      return 'Attacker decision'
    default:
      return 'Casualties'
  }
}

function sustainKey(abilities: AbilityState): string {
  if (abilities.sustain_damage === true) return 'damaged'
  if (abilities.sustain_damage === false) return 'undamaged'
  return 'none'
}

function fuelKey(abilities: AbilityState): string {
  if (abilities.fuel === undefined || abilities.fuel === null) return 'nofuel'
  return `f${abilities.fuel}`
}

function bombardedKey(abilities: AbilityState): string {
  if (abilities.bombarded === undefined || abilities.bombarded === null) return 'nobomb'
  return abilities.bombarded ? 'bomb' : 'unbomb'
}

/** Stable cargo encoding for combat-identity keys (power/unit/count/abilities). */
function cargoIdentityKey(cargo: AbilityState['cargo']): string {
  if (cargo === undefined || cargo === null) return 'nocargo'
  if (cargo.length === 0) return 'empty'
  return cargo
    .map((stack) => {
      const abilities = cloneAbilities(stack.abilities)
      return `${stack.power}:${stack.unit}:${stack.count}:${abilitiesIdentityKey(abilities)}`
    })
    .join(',')
}

/** Ability fragment of engine combat removal identity (full AbilityState). */
export function abilitiesIdentityKey(abilities: AbilityState): string {
  return `${sustainKey(abilities)}:${fuelKey(abilities)}:${bombardedKey(abilities)}:${cargoIdentityKey(abilities.cargo)}`
}

/**
 * Chip / merge key matching engine combat removal identity:
 * layer + power + unit + abilities (fuel, sustain, bombarded, cargo) — not `moved`.
 */
export function combatStackIdentityKey(
  layer: BoardLayer | string,
  power: PowerId,
  unit: UnitStack['unit'],
  abilities: AbilityState,
): string {
  return `${layer}:${power}:${unit}:${abilitiesIdentityKey(abilities)}`
}

export function cloneAbilities(abilities: AbilityState | undefined): AbilityState {
  if (!abilities) return {}
  const out: AbilityState = {}
  if (abilities.cargo !== undefined) out.cargo = abilities.cargo
  if (abilities.fuel !== undefined) out.fuel = abilities.fuel
  if (abilities.sustain_damage !== undefined) out.sustain_damage = abilities.sustain_damage
  if (abilities.bombarded !== undefined) out.bombarded = abilities.bombarded
  return out
}

/** Hit slots one ship contributes when assigning casualties. */
export function hitSlotsPerShip(abilities: AbilityState): number {
  return abilities.sustain_damage === false ? 2 : 1
}

/** Sort key for split identities (sustain, then fuel ascending, then bombarded/cargo). */
export function compareAbilityIdentity(left: AbilityState, right: AbilityState): number {
  const sustain = sustainKey(left).localeCompare(sustainKey(right))
  if (sustain !== 0) return sustain
  const leftFuel = left.fuel ?? -1
  const rightFuel = right.fuel ?? -1
  if (leftFuel !== rightFuel) return leftFuel - rightFuel
  const bomb = bombardedKey(left).localeCompare(bombardedKey(right))
  if (bomb !== 0) return bomb
  return cargoIdentityKey(left.cargo).localeCompare(cargoIdentityKey(right.cargo))
}

/** Flatten layered stacks into stepper rows (shared by casualties and submerge). */
export function flattenEligibleStacks(
  eligible: LayeredUnitStacks,
): EligibleCasualtyStack[] {
  const totals = new Map<string, EligibleCasualtyStack>()
  for (const [layer, stacks] of Object.entries(eligible) as Array<
    [BoardLayer, UnitStacks | undefined]
  >) {
    if (!stacks) continue
    for (const stack of stacks) {
      const abilities = cloneAbilities(stack.abilities)
      const key = combatStackIdentityKey(layer, stack.power, stack.unit, abilities)
      const existing = totals.get(key)
      if (existing) {
        existing.shipCount += stack.count
        existing.max += stack.count
      } else {
        totals.set(key, {
          key,
          layer,
          power: stack.power,
          unit: stack.unit,
          shipCount: stack.count,
          max: stack.count,
          abilities,
        })
      }
    }
  }

  return [...totals.values()].sort((left, right) => {
    if (left.unit !== right.unit) return left.unit - right.unit
    if (left.power !== right.power) return left.power - right.power
    const abilities = compareAbilityIdentity(left.abilities, right.abilities)
    if (abilities !== 0) return abilities
    return left.layer.localeCompare(right.layer)
  })
}

/** Eligible stacks for a required casualty selection (hit-slot maxima). */
export function eligibleCasualtyStacks(eligible: LayeredUnitStacks): EligibleCasualtyStack[] {
  return flattenEligibleStacks(eligible).map((stack) => {
    const perShip = hitSlotsPerShip(stack.abilities)
    return { ...stack, max: stack.shipCount * perShip }
  })
}

/**
 * Convert casualty stepper counts into wire stacks.
 *
 * Undamaged SustainDamage rows use hit slots (`max = 2 × ships`). Assigned hits are
 * encoded destroy-first: as many 2-hit sinks as possible, then 1-hit damage.
 */
export function buildCasualtyStacks(
  eligible: EligibleCasualtyStack[],
  counts: Record<string, number>,
): LayeredUnitStacks {
  const out: LayeredUnitStacks = {}
  for (const stack of eligible) {
    const assigned = counts[stack.key] ?? 0
    if (assigned === 0) continue
    const layerStacks = out[stack.layer] ?? []

    if (stack.abilities.sustain_damage === false) {
      const destroys = Math.min(stack.shipCount, Math.floor(assigned / 2))
      const damages = assigned - 2 * destroys
      if (destroys > 0) {
        layerStacks.push({
          power: stack.power,
          unit: stack.unit,
          count: destroys,
          abilities: { ...cloneAbilities(stack.abilities), sustain_damage: true },
        })
      }
      if (damages > 0) {
        layerStacks.push({
          power: stack.power,
          unit: stack.unit,
          count: damages,
          abilities: { ...cloneAbilities(stack.abilities), sustain_damage: false },
        })
      }
    } else {
      layerStacks.push({
        power: stack.power,
        unit: stack.unit,
        count: assigned,
        abilities: cloneAbilities(stack.abilities),
      })
    }

    out[stack.layer] = layerStacks
  }
  return out
}

/** Submerge / other ship-count steppers: pass abilities through unchanged. */
export function buildShipCountStacks(
  eligible: EligibleCasualtyStack[],
  counts: Record<string, number>,
): LayeredUnitStacks {
  const out: LayeredUnitStacks = {}
  for (const stack of eligible) {
    const count = counts[stack.key] ?? 0
    if (count === 0) continue
    const layerStacks = out[stack.layer] ?? []
    layerStacks.push({
      power: stack.power,
      unit: stack.unit,
      count,
      abilities: cloneAbilities(stack.abilities),
    })
    out[stack.layer] = layerStacks
  }
  return out
}

export function pressOrder(): AttackOrder {
  return { kind: 'Press' }
}

/**
 * A concrete retreat choice: territory id or air-only in-place.
 * Unselected UI state is `RetreatDestination | null`, not part of this type.
 */
export type RetreatDestination = TerritoryId | typeof RETREAT_IN_PLACE

/** Destination retreat, or `'in-place'` for air-only (wire territory null). */
export function retreatOrder(destination: RetreatDestination): AttackOrder {
  return {
    kind: 'Retreat',
    territory: destination === RETREAT_IN_PLACE ? null : destination,
  }
}

export type DecisionOrderKind = 'Press' | 'Retreat'

export type DecisionOrderState = {
  orderKind: DecisionOrderKind
  retreatTerritory: RetreatDestination | null
}

function destIncluded(
  dest: RetreatDestination,
  retreatDestinations: readonly RetreatDestination[],
): boolean {
  return retreatDestinations.some((d) => d === dest)
}

/** Press clears dest; Retreat keeps a valid dest or auto-picks when only one is legal. */
export function applyDecisionOrderKind(
  kind: DecisionOrderKind,
  currentDest: RetreatDestination | null,
  retreatDestinations: readonly RetreatDestination[],
): DecisionOrderState {
  if (kind === 'Press') {
    return { orderKind: 'Press', retreatTerritory: null }
  }
  const dest =
    currentDest !== null && destIncluded(currentDest, retreatDestinations)
      ? currentDest
      : retreatDestinations.length === 1
        ? retreatDestinations[0]!
        : null
  return { orderKind: 'Retreat', retreatTerritory: dest }
}

/** Chip click: arm Retreat and select that option when it is legal. */
export function applyDecisionRetreatDest(
  territory: RetreatDestination,
  retreatDestinations: readonly RetreatDestination[],
): DecisionOrderState | null {
  if (!destIncluded(territory, retreatDestinations)) return null
  return { orderKind: 'Retreat', retreatTerritory: territory }
}

/**
 * Board hex click during the attacker decision:
 * battle hex → Press; legal retreat dest → Retreat + dest; otherwise no change.
 */
export function applyDecisionTerritoryClick(
  territoryId: TerritoryId,
  battleTerritoryId: TerritoryId,
  retreatDestinations: readonly RetreatDestination[],
): DecisionOrderState | null {
  if (territoryId === battleTerritoryId) {
    return { orderKind: 'Press', retreatTerritory: null }
  }
  return applyDecisionRetreatDest(territoryId, retreatDestinations)
}

/** Confirm is allowed for Press, or for Retreat once a listed option is chosen. */
export function decisionOrderReady(
  orderKind: DecisionOrderKind,
  retreatTerritory: RetreatDestination | null,
  retreatDestinations: readonly RetreatDestination[],
): boolean {
  if (orderKind === 'Press') return true
  return retreatTerritory !== null && destIncluded(retreatTerritory, retreatDestinations)
}

export function chosenDecisionOrder(
  orderKind: DecisionOrderKind,
  retreatTerritory: RetreatDestination | null,
): AttackOrder {
  if (orderKind === 'Retreat' && retreatTerritory !== null) {
    return retreatOrder(retreatTerritory)
  }
  return pressOrder()
}

export function buildCasualtyAction(
  phase: TurnPhase,
  stacks: LayeredUnitStacks,
  order: AttackOrder = pressOrder(),
): PhaseAction | null {
  if (isStrategicBombingPhase(phase)) {
    switch (phase.step) {
      case 'FacilityAaaCasualties':
        return {
          kind: 'SelectStrategicBombingAaaCasualties',
          SelectStrategicBombingAaaCasualties: stacks,
        }
      case 'DefenderCasualties':
        return {
          kind: 'SelectStrategicBombingDefenderCasualties',
          SelectStrategicBombingDefenderCasualties: stacks,
        }
      case 'AttackerCasualties':
        return {
          kind: 'SelectStrategicBombingAttackerCasualties',
          SelectStrategicBombingAttackerCasualties: stacks,
        }
    }
  }
  switch (phase) {
    case 'CombatBombardCasualties':
      return { kind: 'SelectBombardCasualties', SelectBombardCasualties: stacks }
    case 'CombatAaaCasualties':
      return { kind: 'SelectAaaCasualties', SelectAaaCasualties: stacks }
    case 'CombatDefenderFirstStrikeCasualties':
      return {
        kind: 'SelectDefenderFirstStrikeCasualties',
        SelectDefenderFirstStrikeCasualties: stacks,
      }
    case 'CombatAttackerFirstStrikeCasualties':
      return {
        kind: 'SelectAttackerFirstStrikeCasualties',
        SelectAttackerFirstStrikeCasualties: stacks,
      }
    case 'CombatDefenderCasualties':
      return { kind: 'SelectDefenderCasualties', SelectDefenderCasualties: stacks }
    case 'CombatAttackerCasualties':
      return { kind: 'SelectAttackerCasualties', SelectAttackerCasualties: stacks }
    case 'CombatAttackerDecision':
      return {
        kind: 'AttackerCombatDecision',
        order,
      }
    default:
      return null
  }
}

/** Wire casualty stack payload from a live combat draft action. */
export function casualtyStacksFromAction(action: PhaseAction): LayeredUnitStacks | null {
  switch (action.kind) {
    case 'SelectBombardCasualties':
      return action.SelectBombardCasualties
    case 'SelectAaaCasualties':
      return action.SelectAaaCasualties
    case 'SelectDefenderFirstStrikeCasualties':
      return action.SelectDefenderFirstStrikeCasualties
    case 'SelectAttackerFirstStrikeCasualties':
      return action.SelectAttackerFirstStrikeCasualties
    case 'SelectDefenderCasualties':
      return action.SelectDefenderCasualties
    case 'SelectAttackerCasualties':
      return action.SelectAttackerCasualties
    default:
      return null
  }
}

/** Inverse of `buildCasualtyStacks` for multi-client draft hydrate. */
export function countsFromCasualtyStacks(
  eligible: EligibleCasualtyStack[],
  stacks: LayeredUnitStacks,
): Record<string, number> {
  const counts: Record<string, number> = {}
  for (const [layer, layerStacks] of Object.entries(stacks) as Array<
    [BoardLayer, UnitStacks | undefined]
  >) {
    if (!layerStacks) continue
    for (const stack of layerStacks) {
      const undamaged = eligible.find(
        (entry) =>
          entry.layer === layer &&
          entry.power === stack.power &&
          entry.unit === stack.unit &&
          entry.abilities.sustain_damage === false,
      )
      if (undamaged) {
        const hits = stack.abilities?.sustain_damage === true ? stack.count * 2 : stack.count
        counts[undamaged.key] = (counts[undamaged.key] ?? 0) + hits
        continue
      }
      const key = combatStackIdentityKey(layer, stack.power, stack.unit, cloneAbilities(stack.abilities))
      const match = eligible.find((entry) => entry.key === key)
      if (match) counts[match.key] = (counts[match.key] ?? 0) + stack.count
    }
  }
  return counts
}

export function decisionFromAction(action: PhaseAction): {
  orderKind: DecisionOrderKind
  retreatTerritory: RetreatDestination | null
} | null {
  if (action.kind !== 'AttackerCombatDecision') return null
  if (action.order.kind === 'Retreat') {
    return {
      orderKind: 'Retreat',
      retreatTerritory:
        action.order.territory === null || action.order.territory === undefined
          ? RETREAT_IN_PLACE
          : action.order.territory,
    }
  }
  return { orderKind: 'Press', retreatTerritory: null }
}

export function isCombatDraftAction(action: PhaseAction): boolean {
  return (
    action.kind === 'SelectBombardment' ||
    action.kind === 'SelectBombardCasualties' ||
    action.kind === 'SelectAaaCasualties' ||
    action.kind === 'SelectDefenderFirstStrikeCasualties' ||
    action.kind === 'SelectAttackerFirstStrikeCasualties' ||
    action.kind === 'SelectDefenderCasualties' ||
    action.kind === 'SelectAttackerCasualties' ||
    action.kind === 'AttackerCombatDecision'
  )
}
