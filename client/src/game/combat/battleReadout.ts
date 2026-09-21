import type {
  BattleKind,
  BoardLayer,
  GameState,
  PowerId,
  TerritoryId,
  TurnPhase,
  UnitAbilitySupport,
  UnitFilter,
  UnitId,
  UnitStack,
} from '../api/types'
import { relatedSeaIdsForLand } from './combatHighlights'
import { ruleset, unitHasAbility, unitName } from '../board/catalog'

export type ReadoutChip = {
  key: string
  power: PowerId
  unit: UnitId | null
  name: string
  glyph?: string
  count: number
}

export type ReadoutDie = {
  face: number
  hit: boolean | null
}

export type ReadoutCell = {
  chips: ReadoutChip[]
  dice: ReadoutDie[]
}

export type CombatStripRow = {
  value: number
  attacker: ReadoutCell
  defender: ReadoutCell
}

export type AbilityStripKey = 'AA' | 'SB' | `BB${number}`

export type AbilityStripRow = {
  key: AbilityStripKey
  label: string
  attacker: ReadoutCell
  defender: ReadoutCell
}

export type BattleReadout = {
  attackerPowers: PowerId[]
  defenderPowers: PowerId[]
  combatRows: CombatStripRow[]
  abilityRows: AbilityStripRow[]
  dieSlotCount: number
}

export type ReadoutDiceKind = 'bombard' | 'aaa' | 'firstStrike' | 'combat'

export type BattleReadoutInput = {
  phase: TurnPhase
  kind: BattleKind
  currentPower: PowerId
  defenderActor: PowerId
  engaging: readonly UnitStack[]
  bombardFirers: readonly UnitStack[]
  facilityAa: boolean
  faces?: readonly number[]
}

type Side = 'attacker' | 'defender'

type DieSlot = {
  side: Side
  strip: 'combat' | AbilityStripKey
  value: number
  threshold: number
}

function emptyCell(): ReadoutCell {
  return { chips: [], dice: [] }
}

function powerAlliance(power: PowerId): number | null {
  return ruleset.catalogs.powers[power]?.alliance ?? null
}

function unitStats(unit: UnitId): { attack: number; defense: number } {
  const stats = ruleset.catalogs.units[unit]?.stats
  return { attack: stats?.attack ?? 0, defense: stats?.defense ?? 0 }
}

function bombardAttack(unit: UnitId): number | null {
  const abilities = ruleset.catalogs.units[unit]?.abilities ?? []
  for (const entry of abilities) {
    const base = entry.ability
    if (base.ability === 'Bombard') return base.attack
  }
  return null
}

function supportAbility(unit: UnitId): UnitAbilitySupport | null {
  const abilities = ruleset.catalogs.units[unit]?.abilities ?? []
  for (const entry of abilities) {
    const base = entry.ability
    if (base.ability === 'Support') return base
  }
  return null
}

function unitMatchesFilter(unit: UnitId, filter: UnitFilter): boolean {
  if ('Include' in filter) return filter.Include.includes(unit)
  return !filter.Exclude.includes(unit)
}

function isAttackerStack(stack: UnitStack, currentPower: PowerId): boolean {
  const attackerAlliance = powerAlliance(currentPower)
  return attackerAlliance !== null && powerAlliance(stack.power) === attackerAlliance
}

function firstStrikeSuppressedBy(unit: UnitId): string | undefined {
  const abilities = ruleset.catalogs.units[unit]?.abilities ?? []
  for (const entry of abilities) {
    if (entry.ability.ability === 'FirstStrike') return entry.suppressed_by
  }
  return undefined
}

function enemyHasAbility(
  stacks: readonly UnitStack[],
  currentPower: PowerId,
  side: Side,
  tag: string,
): boolean {
  for (const stack of stacks) {
    const attacker = isAttackerStack(stack, currentPower)
    if (side === 'attacker' ? attacker : !attacker) continue
    if (unitHasAbility(stack.unit, tag)) return true
  }
  return false
}

function activeFirstStrike(
  stack: UnitStack,
  engaging: readonly UnitStack[],
  currentPower: PowerId,
): boolean {
  if (!unitHasAbility(stack.unit, 'FirstStrike')) return false
  const suppressor = firstStrikeSuppressedBy(stack.unit)
  if (!suppressor) return true
  const holderSide: Side = isAttackerStack(stack, currentPower) ? 'attacker' : 'defender'
  const enemySide: Side = holderSide === 'attacker' ? 'defender' : 'attacker'
  return !enemyHasAbility(engaging, currentPower, enemySide, suppressor)
}

function supportRollSegments(
  sideStacks: readonly UnitStack[],
  engaging: readonly UnitStack[],
  currentPower: PowerId,
  side: Side,
): Array<Array<{ count: number; bonus: number }>> {
  const wantStat = side === 'attacker' ? 'Attack' : 'Defense'
  const enemySide: Side = side === 'attacker' ? 'defender' : 'attacker'
  const segments: Array<Array<{ count: number; bonus: number }>> = sideStacks.map(() => [])
  const claimed = sideStacks.map(() => 0)
  const supporters: Array<{ unit: UnitId; idx: number; count: number; support: UnitAbilitySupport; suppressedBy?: string }> =
    []
  for (let idx = 0; idx < sideStacks.length; idx += 1) {
    const stack = sideStacks[idx]!
    const support = supportAbility(stack.unit)
    if (!support || support.stat !== wantStat) continue
    const suppressedBy = ruleset.catalogs.units[stack.unit]?.abilities.find((entry) => entry.ability.ability === 'Support')
      ?.suppressed_by
    if (suppressedBy && enemyHasAbility(engaging, currentPower, enemySide, suppressedBy)) continue
    supporters.push({ unit: stack.unit, idx, count: stack.count, support })
  }
  supporters.sort((a, b) => a.unit - b.unit || a.idx - b.idx)
  for (const supporter of supporters) {
    let capacity = supporter.count * supporter.support.capacity_per_supporter
    if (capacity <= 0) continue
    const targets = sideStacks
      .map((stack, i) => i)
      .filter((i) => unitMatchesFilter(sideStacks[i]!.unit, supporter.support.targets))
    targets.sort((a, b) => sideStacks[a]!.unit - sideStacks[b]!.unit || a - b)
    for (const i of targets) {
      if (capacity <= 0) break
      const available = sideStacks[i]!.count - claimed[i]!
      if (available <= 0) continue
      const take = Math.min(available, capacity)
      segments[i]!.push({ count: take, bonus: supporter.support.bonus })
      claimed[i]! += take
      capacity -= take
    }
  }
  return segments
}

function mergeChip(cell: ReadoutCell, chip: Omit<ReadoutChip, 'key'>): void {
  const existing = cell.chips.find(
    (row) => row.power === chip.power && row.unit === chip.unit && row.glyph === chip.glyph,
  )
  if (existing) {
    existing.count += chip.count
    return
  }
  cell.chips.push({
    ...chip,
    key: `${chip.power}:${chip.unit ?? chip.glyph ?? 'x'}`,
  })
}

function uniquePowers(stacks: readonly { power: PowerId }[], fallback: PowerId): PowerId[] {
  const seen = new Set<PowerId>()
  const out: PowerId[] = []
  for (const stack of stacks) {
    if (seen.has(stack.power)) continue
    seen.add(stack.power)
    out.push(stack.power)
  }
  return out.length > 0 ? out : [fallback]
}

export function readoutDiceKind(phase: TurnPhase): ReadoutDiceKind | null {
  switch (phase) {
    case 'CombatBombardCasualties':
      return 'bombard'
    case 'CombatAaaCasualties':
      return 'aaa'
    case 'CombatDefenderFirstStrikeCasualties':
    case 'CombatAttackerFirstStrikeCasualties':
      return 'firstStrike'
    case 'CombatDefenderCasualties':
    case 'CombatAttackerCasualties':
    case 'CombatAttackerDecision':
      return 'combat'
    default:
      return null
  }
}

function inCombatDiceBatch(
  stack: UnitStack,
  kind: ReadoutDiceKind | null,
  engaging: readonly UnitStack[],
  currentPower: PowerId,
): boolean {
  if (kind !== 'combat' && kind !== 'firstStrike') return false
  const firstStrike = activeFirstStrike(stack, engaging, currentPower)
  return kind === 'firstStrike' ? firstStrike : !firstStrike
}

function addDie(cell: ReadoutCell, face: number | undefined, threshold: number): void {
  if (face === undefined) return
  cell.dice.push({
    face,
    hit: threshold > 0 ? face <= threshold : null,
  })
}

export function buildBattleReadout(input: BattleReadoutInput): BattleReadout {
  const attackers = input.engaging.filter((stack) => isAttackerStack(stack, input.currentPower))
  const defenders = input.engaging.filter((stack) => !isAttackerStack(stack, input.currentPower))
  const diceKind = readoutDiceKind(input.phase)
  const combat = new Map<number, CombatStripRow>()
  const ability = new Map<AbilityStripKey, AbilityStripRow>()

  const combatCell = (value: number, side: Side): ReadoutCell => {
    let row = combat.get(value)
    if (!row) {
      row = { value, attacker: emptyCell(), defender: emptyCell() }
      combat.set(value, row)
    }
    return side === 'attacker' ? row.attacker : row.defender
  }

  const abilityCell = (key: AbilityStripKey, label: string, side: Side): ReadoutCell => {
    let row = ability.get(key)
    if (!row) {
      row = { key, label, attacker: emptyCell(), defender: emptyCell() }
      ability.set(key, row)
    }
    return side === 'attacker' ? row.attacker : row.defender
  }

  const slots: DieSlot[] = []

  const placeSide = (sideStacks: readonly UnitStack[], side: Side) => {
    const segments = supportRollSegments(sideStacks, input.engaging, input.currentPower, side)
    for (let idx = 0; idx < sideStacks.length; idx += 1) {
      const stack = sideStacks[idx]!
      const stats = unitStats(stack.unit)
      const base = side === 'attacker' ? stats.attack : stats.defense
      const aaa = unitHasAbility(stack.unit, 'AntiAircraft')
      const sbrBomber = input.kind === 'StrategicBombing' && unitHasAbility(stack.unit, 'StrategicBomber')
      const chip = { power: stack.power, unit: stack.unit, name: unitName(stack.unit), count: 0 }
      const parts = [...segments[idx]!]
      const supported = parts.reduce((sum, part) => sum + part.count, 0)
      const unsupported = stack.count - supported
      if (unsupported > 0) parts.push({ count: unsupported, bonus: 0 })
      if (parts.length === 0) parts.push({ count: stack.count, bonus: 0 })

      if (aaa) {
        mergeChip(abilityCell('AA', 'AA', side), { ...chip, count: stack.count })
      } else if (sbrBomber) {
        mergeChip(abilityCell('SB', 'SB', side), { ...chip, count: stack.count })
      } else {
        for (const part of parts) {
          mergeChip(combatCell(base + part.bonus, side), { ...chip, count: part.count })
        }
      }

      if (inCombatDiceBatch(stack, diceKind, input.engaging, input.currentPower)) {
        for (const part of parts) {
          const value = aaa ? 0 : sbrBomber ? stats.attack : base + part.bonus
          const strip: DieSlot['strip'] = aaa ? 'AA' : sbrBomber ? 'SB' : 'combat'
          for (let n = 0; n < part.count; n += 1) {
            slots.push({ side, strip, value, threshold: value })
          }
        }
      }
    }
  }

  placeSide(attackers, 'attacker')
  placeSide(defenders, 'defender')

  const bombardByUnit = new Map<UnitId, { power: PowerId; count: number }>()
  for (const stack of input.bombardFirers) {
    const attack = bombardAttack(stack.unit)
    if (attack === null) continue
    const prev = bombardByUnit.get(stack.unit)
    if (prev) prev.count += stack.count
    else bombardByUnit.set(stack.unit, { power: stack.power, count: stack.count })
  }
  const bombardUnits = [...bombardByUnit.entries()].sort(
    (a, b) => (bombardAttack(b[0]) ?? 0) - (bombardAttack(a[0]) ?? 0) || a[0] - b[0],
  )
  for (const [unit, merged] of bombardUnits) {
    const attack = bombardAttack(unit) ?? 0
    const key: AbilityStripKey = `BB${attack}`
    mergeChip(abilityCell(key, key, 'attacker'), {
      power: merged.power,
      unit,
      name: unitName(unit),
      count: merged.count,
    })
    if (diceKind === 'bombard') {
      for (let n = 0; n < merged.count; n += 1) {
        slots.push({ side: 'attacker', strip: key, value: attack, threshold: attack })
      }
    }
  }

  if (input.kind === 'StrategicBombing' && input.facilityAa) {
    mergeChip(abilityCell('AA', 'AA', 'defender'), {
      power: input.defenderActor,
      unit: null,
      name: 'Facility AA',
      glyph: 'AA',
      count: 1,
    })
  }

  if (diceKind === 'aaa') {
    if (input.kind === 'StrategicBombing') {
      const bombers = attackers.reduce(
        (sum, stack) => sum + (unitHasAbility(stack.unit, 'StrategicBomber') ? stack.count : 0),
        0,
      )
      for (let n = 0; n < bombers; n += 1) {
        slots.push({ side: 'defender', strip: 'AA', value: 1, threshold: 1 })
      }
    } else {
      const aircraft = attackers.reduce((sum, stack) => {
        const domain = ruleset.catalogs.units[stack.unit]?.domain
        return domain === 'Air' ? sum + stack.count : sum
      }, 0)
      let remaining = aircraft
      for (const stack of defenders) {
        if (!unitHasAbility(stack.unit, 'AntiAircraft')) continue
        for (let gun = 0; gun < stack.count && remaining > 0; gun += 1) {
          const dice = Math.min(3, remaining)
          remaining -= dice
          for (let n = 0; n < dice; n += 1) {
            slots.push({ side: 'defender', strip: 'AA', value: 1, threshold: 1 })
          }
        }
      }
    }
  }

  const faces = input.faces ?? []
  for (let i = 0; i < slots.length; i += 1) {
    const slot = slots[i]!
    const cell =
      slot.strip === 'combat'
        ? combatCell(slot.value, slot.side)
        : abilityCell(slot.strip, slot.strip, slot.side)
    addDie(cell, faces[i], slot.threshold)
  }

  const combatRows = [...combat.values()]
    .filter((row) => row.attacker.chips.length + row.defender.chips.length + row.attacker.dice.length + row.defender.dice.length > 0)
    .sort((a, b) => b.value - a.value)

  const abilityOrder = (key: AbilityStripKey): number => {
    if (key === 'AA') return 0
    if (key === 'SB') return 1
    return 100 - Number(key.slice(2))
  }
  const abilityRows = [...ability.values()]
    .filter((row) => row.attacker.chips.length + row.defender.chips.length + row.attacker.dice.length + row.defender.dice.length > 0)
    .sort((a, b) => abilityOrder(a.key) - abilityOrder(b.key))

  const chipPowers = (rows: Array<{ attacker: ReadoutCell; defender: ReadoutCell }>, side: Side): Array<{ power: PowerId }> => {
    const out: Array<{ power: PowerId }> = []
    for (const row of rows) {
      const cell = side === 'attacker' ? row.attacker : row.defender
      for (const chip of cell.chips) out.push(chip)
    }
    return out
  }

  return {
    attackerPowers: uniquePowers(
      [...chipPowers(combatRows, 'attacker'), ...chipPowers(abilityRows, 'attacker')],
      input.currentPower,
    ),
    defenderPowers: uniquePowers(
      [...chipPowers(combatRows, 'defender'), ...chipPowers(abilityRows, 'defender')],
      input.defenderActor,
    ),
    combatRows,
    abilityRows,
    dieSlotCount: slots.length,
  }
}

function stacksAt(state: GameState, territory: TerritoryId, layer: BoardLayer): UnitStack[] {
  return state.board[layer][String(territory)] ?? []
}

/** Fighting stacks for the active battle: airspace for SBR, otherwise default ∪ beaches. */
export function engagingStacksForBattle(state: GameState, territory: TerritoryId, kind: BattleKind): UnitStack[] {
  if (kind === 'StrategicBombing') return [...stacksAt(state, territory, 'structure_airspace')]
  return [...stacksAt(state, territory, 'default'), ...stacksAt(state, territory, 'beaches')]
}

/** Selected shore-bombardment firers (bombarded) in unload seas, stacked by type later. */
export function bombardFirerStacks(state: GameState, seas: readonly TerritoryId[]): UnitStack[] {
  const fired: UnitStack[] = []
  for (const sea of seas) {
    for (const stack of stacksAt(state, sea, 'default')) {
      if (stack.abilities.bombarded === true) fired.push(stack)
    }
  }
  return fired
}

export function battleReadoutInputFromState(state: GameState): BattleReadoutInput | null {
  const battle = state.active_battle
  if (!battle) return null
  const amphibLand =
    battle.kind === 'Amphibious' && battle.amphibious_target == null ? battle.territory : null
  const seas = amphibLand === null ? [] : relatedSeaIdsForLand(state.turn_history.combat_unloads, amphibLand)
  return {
    phase: state.phase,
    kind: battle.kind,
    currentPower: state.current_power,
    defenderActor: battle.defender_actor,
    engaging: engagingStacksForBattle(state, battle.territory, battle.kind),
    bombardFirers: bombardFirerStacks(state, seas),
    facilityAa: battle.kind === 'StrategicBombing' && state.structures[String(battle.territory)] != null,
  }
}
