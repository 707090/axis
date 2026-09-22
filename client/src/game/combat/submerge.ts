import type {
  AllianceId,
  LayeredUnitStacks,
  PhaseAction,
  PowerId,
  TurnPhase,
  UnitId,
  UnitStack,
} from '../api/types'
import { comparePurchaseUnitOrder } from '../purchase/purchase'
import {
  buildShipCountStacks,
  cloneAbilities,
  flattenEligibleStacks,
  type EligibleCasualtyStack,
} from './casualties'

/** Tooltip when Submersible is suppressed by enemy ASW (canvas lock wording). */
export const SUBMERGE_ASW_BLOCKED_TOOLTIP =
  'Blocked by enemy Anti-Submarine (destroyer) — cannot submerge'

export type SubmergeChipRow = EligibleCasualtyStack & {
  /** False when the stack is present but not engine-eligible (typically ASW). */
  selectable: boolean
}

export function isSubmergePhase(phase: TurnPhase): boolean {
  return phase === 'CombatAttackerSubmerge' || phase === 'CombatDefenderSubmerge'
}

export function submergePhaseLabel(phase: TurnPhase): string {
  switch (phase) {
    case 'CombatAttackerSubmerge':
      return 'Attacker submerge'
    case 'CombatDefenderSubmerge':
      return 'Defender submerge'
    default:
      return 'Submerge'
  }
}

/** Flatten WASM `submergeSelection` into chip rows. */
export function eligibleSubmergeStacks(selection: LayeredUnitStacks): EligibleCasualtyStack[] {
  return flattenEligibleStacks(selection)
}

export function buildSubmergeAction(
  phase: TurnPhase,
  stacks: LayeredUnitStacks,
): PhaseAction | null {
  switch (phase) {
    case 'CombatAttackerSubmerge':
      return { kind: 'SelectAttackerSubmerge', SelectAttackerSubmerge: stacks }
    case 'CombatDefenderSubmerge':
      return { kind: 'SelectDefenderSubmerge', SelectDefenderSubmerge: stacks }
    default:
      return null
  }
}

export function buildSubmergeStacks(
  eligible: EligibleCasualtyStack[],
  counts: Record<string, number>,
): LayeredUnitStacks {
  return buildShipCountStacks(eligible, counts)
}

function sustainKey(abilities: EligibleCasualtyStack['abilities']): string {
  if (abilities.sustain_damage === true) return 'damaged'
  if (abilities.sustain_damage === false) return 'undamaged'
  return 'none'
}

function stackIdentityKey(stack: UnitStack, layer = 'default'): string {
  const abilities = cloneAbilities(stack.abilities)
  return `${layer}:${stack.power}:${stack.unit}:${sustainKey(abilities)}`
}

/**
 * Whether a board stack fights on the submerge-acting side.
 * Mirrors engine `BattleSidePred`: attacker = current power only;
 * defender = any power not in the attacker's alliance.
 */
export function stackOnSubmergeSide(
  stack: Pick<UnitStack, 'power'>,
  phase: TurnPhase,
  currentPower: PowerId,
  powerAlliance: (power: PowerId) => AllianceId | null | undefined,
): boolean {
  if (phase === 'CombatAttackerSubmerge') {
    return stack.power === currentPower
  }
  if (phase === 'CombatDefenderSubmerge') {
    const attackerAlliance = powerAlliance(currentPower)
    if (attackerAlliance === null || attackerAlliance === undefined) return false
    return powerAlliance(stack.power) !== attackerAlliance
  }
  return false
}

/**
 * Catalog-Submersible stacks on the acting side at the battle (Default layer).
 * Does not apply ASW / active-ability rules — pair with {@link classifySubmergeChips}.
 */
export function catalogSubmersibleCandidates(
  stacks: readonly UnitStack[],
  phase: TurnPhase,
  currentPower: PowerId,
  powerAlliance: (power: PowerId) => AllianceId | null | undefined,
  unitIsSubmersible: (unit: UnitId) => boolean,
): EligibleCasualtyStack[] {
  if (!isSubmergePhase(phase)) return []
  const totals = new Map<string, EligibleCasualtyStack>()
  for (const stack of stacks) {
    if (!unitIsSubmersible(stack.unit)) continue
    if (!stackOnSubmergeSide(stack, phase, currentPower, powerAlliance)) continue
    const abilities = cloneAbilities(stack.abilities)
    const key = stackIdentityKey(stack)
    const existing = totals.get(key)
    if (existing) {
      existing.shipCount += stack.count
      existing.max += stack.count
    } else {
      totals.set(key, {
        key,
        layer: 'default',
        power: stack.power,
        unit: stack.unit,
        shipCount: stack.count,
        max: stack.count,
        abilities,
      })
    }
  }
  return [...totals.values()].sort((left, right) => {
    const unitOrder = comparePurchaseUnitOrder(left.unit, right.unit)
    if (unitOrder !== 0) return unitOrder
    if (left.power !== right.power) return left.power - right.power
    return sustainKey(left.abilities).localeCompare(sustainKey(right.abilities))
  })
}

/**
 * Union of board Submersible candidates with engine-eligible stacks.
 * Selectable only when present in `eligible` (`submergeSelection`).
 */
export function classifySubmergeChips(
  candidates: readonly EligibleCasualtyStack[],
  eligible: readonly EligibleCasualtyStack[],
): SubmergeChipRow[] {
  const eligibleByKey = new Map(eligible.map((row) => [row.key, row]))
  const seen = new Set<string>()
  const rows: SubmergeChipRow[] = []

  for (const candidate of candidates) {
    seen.add(candidate.key)
    const match = eligibleByKey.get(candidate.key)
    rows.push({
      ...(match ?? candidate),
      selectable: match !== undefined,
    })
  }
  for (const row of eligible) {
    if (seen.has(row.key)) continue
    rows.push({ ...row, selectable: true })
  }

  return rows.sort((left, right) => {
    const unitOrder = comparePurchaseUnitOrder(left.unit, right.unit)
    if (unitOrder !== 0) return unitOrder
    if (left.power !== right.power) return left.power - right.power
    const sustain = sustainKey(left.abilities).localeCompare(sustainKey(right.abilities))
    if (sustain !== 0) return sustain
    return left.layer.localeCompare(right.layer)
  })
}

/** Counts map keyed by chip row; only selectable keys are included (all start at 0). */
export function emptySubmergeCounts(rows: readonly SubmergeChipRow[]): Record<string, number> {
  return Object.fromEntries(rows.filter((row) => row.selectable).map((row) => [row.key, 0]))
}
