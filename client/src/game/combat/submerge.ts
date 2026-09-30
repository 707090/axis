import type {
  AllianceId,
  LayeredUnitStacks,
  PhaseAction,
  PowerId,
  TerritoryId,
  TurnPhase,
  UnitId,
  UnitMove,
  UnitStack,
} from '../api/types'
import { isCombatSubmergePhase } from '../turnPhase'
import {
  buildShipCountStacks,
  cloneAbilities,
  combatStackIdentityKey,
  compareAbilityIdentity,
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
  return isCombatSubmergePhase(phase)
}

export function submergePhaseLabel(phase: TurnPhase): string {
  if (!isCombatSubmergePhase(phase)) return 'Submerge'
  return phase.step.battleside === 'Attacker' ? 'Attacker submerge' : 'Defender submerge'
}

/** Flatten WASM `submergeSelection` into chip rows. */
export function eligibleSubmergeStacks(selection: LayeredUnitStacks): EligibleCasualtyStack[] {
  return flattenEligibleStacks(selection)
}

/** Same-territory retreated-layer moves for the active battle territory. */
export function buildSubmergeAction(
  phase: TurnPhase,
  battleTerritory: TerritoryId,
  stacks: LayeredUnitStacks,
): PhaseAction | null {
  if (!isCombatSubmergePhase(phase)) return null
  const moves: UnitMove[] = (stacks.default ?? []).map((stack) => ({
    origin: battleTerritory,
    path: [],
    stack,
    destination_layer: 'retreated',
  }))
  return { kind: 'Move', moves }
}

export function buildSubmergeStacks(
  eligible: EligibleCasualtyStack[],
  counts: Record<string, number>,
): LayeredUnitStacks {
  return buildShipCountStacks(eligible, counts)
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
  if (!isCombatSubmergePhase(phase)) return false
  if (phase.step.battleside === 'Attacker') {
    return stack.power === currentPower
  }
  const attackerAlliance = powerAlliance(currentPower)
  if (attackerAlliance === null || attackerAlliance === undefined) return false
  return powerAlliance(stack.power) !== attackerAlliance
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
    const key = combatStackIdentityKey('default', stack.power, stack.unit, abilities)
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
    if (left.unit !== right.unit) return left.unit - right.unit
    if (left.power !== right.power) return left.power - right.power
    return compareAbilityIdentity(left.abilities, right.abilities)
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
    if (left.unit !== right.unit) return left.unit - right.unit
    if (left.power !== right.power) return left.power - right.power
    const abilities = compareAbilityIdentity(left.abilities, right.abilities)
    if (abilities !== 0) return abilities
    return left.layer.localeCompare(right.layer)
  })
}

/** Counts map keyed by chip row; only selectable keys are included (all start at 0). */
export function emptySubmergeCounts(rows: readonly SubmergeChipRow[]): Record<string, number> {
  return Object.fromEntries(rows.filter((row) => row.selectable).map((row) => [row.key, 0]))
}
