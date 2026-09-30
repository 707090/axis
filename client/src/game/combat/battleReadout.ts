import type { BattleKind, BattleSide, PowerId, UnitId, UnitStack } from '../api/types'
import type { CombatDiceSlot, CombatRollGroup, CombatRollPreview } from '../engine/combatRollPreview'
import type { GameConfig } from '../board/gameConfig'

export type ReadoutChip = {
  key: string
  power: PowerId
  unit: UnitId | null
  name: string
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

export type BattleReadoutInput = {
  gameConfig: GameConfig
  kind: BattleKind
  currentPower: PowerId
  defenderActor: PowerId
  preview: CombatRollPreview
  faces?: readonly number[]
}

type Side = 'attacker' | 'defender'

function emptyCell(): ReadoutCell {
  return { chips: [], dice: [] }
}

function sideFromWire(side: BattleSide): Side {
  return side === 'Attacker' ? 'attacker' : 'defender'
}

function mergeChip(cell: ReadoutCell, chip: Omit<ReadoutChip, 'key'>): void {
  const existing = cell.chips.find(
    (row) => row.power === chip.power && row.unit === chip.unit,
  )
  if (existing) {
    existing.count += chip.count
    return
  }
  cell.chips.push({
    ...chip,
    key: `${chip.power}:${chip.unit ?? 'x'}`,
  })
}

function uniquePowers(chips: readonly { power: PowerId }[], fallback: PowerId): PowerId[] {
  const seen = new Set<PowerId>()
  const out: PowerId[] = []
  for (const chip of chips) {
    if (seen.has(chip.power)) continue
    seen.add(chip.power)
    out.push(chip.power)
  }
  return out.length > 0 ? out : [fallback]
}

function groupStrip(
  group: CombatRollGroup,
  kind: BattleKind,
): { combat: boolean; ability: AbilityStripKey | null } {
  if (group.active_abilities.includes('AntiAircraft')) return { combat: false, ability: 'AA' }
  if (kind === 'StrategicBombing' && group.active_abilities.includes('StrategicBomber')) {
    return { combat: false, ability: 'SB' }
  }
  return { combat: true, ability: null }
}

function chipFromStack(
  gameConfig: GameConfig,
  stack: UnitStack,
  count: number,
): Omit<ReadoutChip, 'key'> {
  return { power: stack.power, unit: stack.unit, name: gameConfig.unitName(stack.unit), count }
}

export function buildBattleReadout(input: BattleReadoutInput): BattleReadout {
  const { gameConfig } = input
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

  const abilityCell = (key: AbilityStripKey, side: Side): ReadoutCell => {
    let row = ability.get(key)
    if (!row) {
      row = { key, label: key, attacker: emptyCell(), defender: emptyCell() }
      ability.set(key, row)
    }
    return side === 'attacker' ? row.attacker : row.defender
  }

  const placeGroup = (group: CombatRollGroup, bombard: boolean) => {
    const side = sideFromWire(group.side)
    if (bombard) {
      const threshold = group.segments[0]?.threshold ?? 0
      const key: AbilityStripKey = `BB${threshold}`
      mergeChip(abilityCell(key, side), chipFromStack(gameConfig, group.stack, group.stack.count))
      return
    }
    const strip = groupStrip(group, input.kind)
    if (strip.ability) {
      mergeChip(abilityCell(strip.ability, side), chipFromStack(gameConfig, group.stack, group.stack.count))
      return
    }
    for (const segment of group.segments) {
      mergeChip(combatCell(segment.threshold, side), chipFromStack(gameConfig, group.stack, segment.count))
    }
  }

  for (const group of input.preview.groups) placeGroup(group, false)
  for (const group of input.preview.bombard) placeGroup(group, true)

  if (input.kind === 'StrategicBombing' && input.preview.facility_aa) {
    mergeChip(abilityCell('AA', 'defender'), {
      power: input.defenderActor,
      // Use the catalog AAA unit so geometry loads the AA gun silhouette.
      unit: gameConfig.antiAircraftUnitId(),
      name: 'Facility AA',
      count: 1,
    })
  }

  const faces = input.faces ?? []
  const bombardUnits = new Set(input.preview.bombard.map((group) => `${group.stack.power}:${group.stack.unit}`))
  for (let i = 0; i < input.preview.dice_slots.length; i += 1) {
    const slot = input.preview.dice_slots[i]!
    const face = faces[i]
    if (face === undefined) continue
    const side = sideFromWire(slot.side)
    const die: ReadoutDie = {
      face,
      hit: slot.threshold > 0 ? face <= slot.threshold : null,
    }
    const cell = diceCell(slot, side, bombardUnits, combatCell, abilityCell, input.kind, input.preview.groups)
    cell.dice.push(die)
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
    dieSlotCount: input.preview.dice_slots.length,
  }
}

function diceCell(
  slot: CombatDiceSlot,
  side: Side,
  bombardUnits: Set<string>,
  combatCell: (value: number, side: Side) => ReadoutCell,
  abilityCell: (key: AbilityStripKey, side: Side) => ReadoutCell,
  kind: BattleKind,
  groups: readonly CombatRollGroup[],
): ReadoutCell {
  if (slot.unit === null) return abilityCell('AA', side)
  if (bombardUnits.has(`${slot.power}:${slot.unit}`)) {
    return abilityCell(`BB${slot.threshold}`, side)
  }
  const group = groups.find((entry) => entry.stack.power === slot.power && entry.stack.unit === slot.unit)
  if (group?.active_abilities.includes('AntiAircraft')) return abilityCell('AA', side)
  if (kind === 'StrategicBombing' && group?.active_abilities.includes('StrategicBomber')) {
    return abilityCell('SB', side)
  }
  return combatCell(slot.threshold, side)
}
