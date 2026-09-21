/**
 * Combat dock battle readout grouping (no WASM). Run:
 *   npx --yes tsx src/game/combat/battleReadout.test.ts
 */
import type { GameState, UnitStack } from '../api/types'
import { unitName } from '../board/catalog'
import {
  battleReadoutInputFromState,
  bombardFirerStacks,
  buildBattleReadout,
  engagingStacksForBattle,
  readoutDiceKind,
  type BattleReadoutInput,
} from './battleReadout'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

const INF = 0
const ART = 1
const TANK = 2
const AAA = 3
const FIGHTER = 4
const BOMBER = 5
const CA = 9
const BB = 11

const GERMANY = 1
const UK = 2

function stack(power: number, unit: number, count: number, extra: Partial<UnitStack> = {}): UnitStack {
  return { power, unit, count, moved: false, abilities: {}, ...extra }
}

function input(overrides: Partial<BattleReadoutInput> = {}): BattleReadoutInput {
  return {
    phase: 'CombatDefenderCasualties',
    kind: 'Regular',
    currentPower: GERMANY,
    defenderActor: UK,
    engaging: [],
    bombardFirers: [],
    facilityAa: false,
    ...overrides,
  }
}

assert(readoutDiceKind('CombatBombardCasualties') === 'bombard', 'bombard casualties use bombard dice')
assert(readoutDiceKind('CombatAaaCasualties') === 'aaa', 'aaa casualties use aaa dice')
assert(readoutDiceKind('CombatAttackerDecision') === 'combat', 'decision uses general combat dice')
assert(readoutDiceKind('CombatSelectBattle') === null, 'select battle has no dice batch')
assert(readoutDiceKind('CombatSelectBombardment') === null, 'bombard select has no dice yet')
assert(readoutDiceKind('CombatAttackerSubmerge') === null, 'submerge hides stale opening-fire dice')

const land = buildBattleReadout(
  input({
    engaging: [
      stack(GERMANY, INF, 3),
      stack(GERMANY, ART, 1),
      stack(GERMANY, TANK, 1),
      stack(UK, INF, 2),
      stack(UK, FIGHTER, 1),
    ],
  }),
)
assert(land.combatRows.map((row) => row.value).join(',') === '4,3,2,1', 'shared A/D keys descending')
const a4 = land.combatRows.find((row) => row.value === 4)!
const a3 = land.combatRows.find((row) => row.value === 3)!
const a2 = land.combatRows.find((row) => row.value === 2)!
const a1 = land.combatRows.find((row) => row.value === 1)!
assert(a4.attacker.chips.length === 0 && a4.defender.chips[0]?.unit === FIGHTER, 'D4 fighter across from empty A4')
assert(a3.attacker.chips[0]?.unit === TANK && a3.defender.chips.length === 0, 'A3 tank across from empty D3')
assert(
  a2.attacker.chips.some((chip) => chip.unit === ART) && a2.attacker.chips.some((chip) => chip.unit === INF && chip.count === 1),
  'supported inf sit on A2 as plain Inf beside Art',
)
assert(a2.defender.chips[0]?.unit === INF && a2.defender.chips[0]?.count === 2, 'defender inf stay on D2')
assert(a1.attacker.chips[0]?.unit === INF && a1.attacker.chips[0]?.count === 2, 'unsupported inf remain on A1')
assert(a1.defender.chips.length === 0, 'empty D1 cell when defender has no A1/D1 units')
assert(a2.attacker.chips.find((chip) => chip.unit === INF)?.name === unitName(INF), 'supported inf chip is still Infantry')
assert(land.abilityRows.length === 0, 'no ability strips in a plain land fight')
assert(land.attackerPowers.join(',') === String(GERMANY), 'attacker power header')
assert(land.defenderPowers.join(',') === String(UK), 'defender power header')

const withAaa = buildBattleReadout(
  input({
    engaging: [stack(GERMANY, FIGHTER, 2), stack(UK, AAA, 1), stack(UK, INF, 1)],
  }),
)
assert(
  withAaa.combatRows.every((row) => row.defender.chips.every((chip) => chip.unit !== AAA)),
  'AAA is not on a D0 combat strip',
)
const aa = withAaa.abilityRows.find((row) => row.key === 'AA')
assert(aa !== undefined && aa.defender.chips[0]?.unit === AAA && aa.defender.chips[0]?.count === 1, 'AAA sits on the AA strip')

const sbr = buildBattleReadout(
  input({
    kind: 'StrategicBombing',
    phase: 'CombatAaaCasualties',
    engaging: [stack(GERMANY, BOMBER, 2)],
    facilityAa: true,
    faces: [1, 6],
  }),
)
assert(sbr.combatRows.length === 0, 'SBR bombers are not on A4')
assert(sbr.abilityRows.some((row) => row.key === 'SB' && row.attacker.chips[0]?.unit === BOMBER), 'SBR bombers on SB strip')
const sbrAa = sbr.abilityRows.find((row) => row.key === 'AA')
assert(sbrAa?.defender.chips[0]?.glyph === 'AA', 'facility AA chip on defender AA strip')
assert(sbrAa?.defender.dice.length === 2, 'facility AA dice one per bomber')
assert(sbrAa?.defender.dice[0]?.hit === true && sbrAa?.defender.dice[1]?.hit === false, 'AA dice hit on 1')
assert(sbr.dieSlotCount === 2, 'SBR AAA slot count matches bomber count')

const combatDiceStrips = buildBattleReadout(
  input({
    engaging: [stack(GERMANY, INF, 1), stack(UK, INF, 1)],
    faces: [1, 6],
  }),
)
const combatA1 = combatDiceStrips.combatRows.find((row) => row.value === 1)!
const combatD2 = combatDiceStrips.combatRows.find((row) => row.value === 2)!
assert(combatA1.attacker.dice[0]?.face === 1 && combatA1.attacker.dice[0]?.hit === true, 'attacker die on A1')
assert(combatD2.defender.dice[0]?.face === 6 && combatD2.defender.dice[0]?.hit === false, 'defender die on D2')
assert(combatA1.defender.dice.length === 0 && combatD2.attacker.dice.length === 0, 'dice stay on their side of the shared key')

const bombard = buildBattleReadout(
  input({
    kind: 'Amphibious',
    phase: 'CombatBombardCasualties',
    engaging: [stack(GERMANY, INF, 1), stack(UK, INF, 1)],
    bombardFirers: [
      stack(GERMANY, BB, 1, { moved: true, abilities: { bombarded: true } }),
      stack(GERMANY, BB, 1, { moved: false, abilities: { bombarded: true } }),
      stack(GERMANY, CA, 1, { abilities: { bombarded: true } }),
    ],
    faces: [4, 5, 3],
  }),
)
const bb4 = bombard.abilityRows.find((row) => row.key === 'BB4')
const bb3 = bombard.abilityRows.find((row) => row.key === 'BB3')
assert(bb4?.attacker.chips.length === 1 && bb4.attacker.chips[0]?.count === 2, 'moved+unmoved BB merge into one chip')
assert(bb3?.attacker.chips[0]?.unit === CA && bb3.attacker.chips[0]?.count === 1, 'CA on BB3 strip')
assert(bb4?.attacker.dice.length === 2 && bb3?.attacker.dice.length === 1, 'bombard dice sit on the BB strips')
assert(bb4?.attacker.dice[0]?.hit === true && bb4?.attacker.dice[1]?.hit === false, 'BB4 hits on <=4')

const unfired = bombardFirerStacks(
  {
    board: {
      default: {
        '50': [
          stack(GERMANY, BB, 1, { abilities: { bombarded: true } }),
          stack(GERMANY, CA, 1, { abilities: { bombarded: false } }),
        ],
      },
      beaches: {},
      structure_airspace: {},
      submerged: {},
    },
  } as GameState,
  [50],
)
assert(unfired.length === 1 && unfired[0]?.unit === BB, 'only selected (bombarded) ships are firers')

const engaging = engagingStacksForBattle(
  {
    board: {
      default: { '7': [stack(GERMANY, INF, 1)] },
      beaches: { '7': [stack(GERMANY, INF, 2)] },
      structure_airspace: { '7': [stack(GERMANY, BOMBER, 9)] },
      submerged: {},
    },
  } as GameState,
  7,
  'Regular',
)
assert(
  engaging.length === 2 && engaging[0]?.count === 1 && engaging[1]?.count === 2,
  'regular battle uses default then beaches',
)
const sbrEngaging = engagingStacksForBattle(
  {
    board: {
      default: { '7': [stack(UK, INF, 4)] },
      beaches: {},
      structure_airspace: { '7': [stack(GERMANY, BOMBER, 1)] },
      submerged: {},
    },
  } as GameState,
  7,
  'StrategicBombing',
)
assert(sbrEngaging.length === 1 && sbrEngaging[0]?.unit === BOMBER, 'SBR engaging is airspace only')

const fromState = battleReadoutInputFromState({
  current_power: GERMANY,
  phase: 'CombatDefenderCasualties',
  board: {
    default: { '20': [stack(GERMANY, INF, 1), stack(UK, INF, 1)] },
    beaches: {},
    structure_airspace: {},
    submerged: {},
  },
  structures: {},
  turn_history: { combat_unloads: [[50, 20, 1]] },
  active_battle: {
    territory: 20,
    kind: 'Amphibious',
    attacker_hits: { by_unit: {} },
    defender_hits: { by_unit: {} },
    defender_actor: UK,
    staged_casualties: {},
    amphibious_target: null,
  },
} as unknown as GameState)
assert(fromState !== null && fromState.kind === 'Amphibious', 'active amphib land builds readout input')
assert(fromState!.engaging.length === 2, 'collects land engaging stacks')

const landBombard = battleReadoutInputFromState({
  current_power: GERMANY,
  phase: 'CombatBombardCasualties',
  board: {
    default: {
      '20': [stack(GERMANY, INF, 1), stack(UK, INF, 1)],
      '50': [
        stack(GERMANY, BB, 1, { moved: true, abilities: { bombarded: true } }),
        stack(GERMANY, CA, 1, { abilities: { bombarded: false } }),
      ],
    },
    beaches: {},
    structure_airspace: {},
    submerged: {},
  },
  structures: {},
  turn_history: { combat_unloads: [[50, 20, 1]] },
  active_battle: {
    territory: 20,
    kind: 'Amphibious',
    attacker_hits: { by_unit: {} },
    defender_hits: { by_unit: {} },
    defender_actor: UK,
    staged_casualties: {},
    amphibious_target: null,
  },
} as unknown as GameState)
assert(landBombard !== null && landBombard.bombardFirers.length === 1, 'land step collects selected firers from unload seas')
assert(landBombard!.bombardFirers[0]?.unit === BB, 'unfired CA is omitted from the readout firer list')

const seaStep = battleReadoutInputFromState({
  current_power: GERMANY,
  phase: 'CombatDefenderCasualties',
  board: {
    default: {
      '50': [stack(GERMANY, BB, 1, { abilities: { bombarded: true } })],
      '21': [stack(GERMANY, FIGHTER, 1), stack(UK, FIGHTER, 1)],
    },
    beaches: {},
    structure_airspace: {},
    submerged: {},
  },
  structures: {},
  turn_history: { combat_unloads: [[50, 20, 1]] },
  active_battle: {
    territory: 21,
    kind: 'Amphibious',
    attacker_hits: { by_unit: {} },
    defender_hits: { by_unit: {} },
    defender_actor: UK,
    staged_casualties: {},
    amphibious_target: 20,
  },
} as unknown as GameState)
assert(seaStep !== null && seaStep.bombardFirers.length === 0, 'amphib sea step does not list bombard firers')

assert(battleReadoutInputFromState({ active_battle: null } as GameState) === null, 'no readout without an active battle')

console.log('battleReadout.test.ts: ok')
