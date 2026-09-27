/**
 * Combat dock battle readout layout (no WASM). Run:
 *   npx --yes tsx src/game/combat/battleReadout.test.ts
 */
import type { UnitStack } from '../api/types'
import type { CombatRollGroup, CombatRollPreview } from '../engine/combatRollPreview'
import { loadTestGameConfig } from '../board/testGameConfig'
import { buildBattleReadout, type BattleReadoutInput } from './battleReadout'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

const gameConfig = loadTestGameConfig()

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

function group(
  side: CombatRollGroup['side'],
  unitStack: UnitStack,
  segments: CombatRollGroup['segments'],
  active: CombatRollGroup['active_abilities'] = [],
): CombatRollGroup {
  return { stack: unitStack, side, segments, active_abilities: active }
}

function preview(overrides: Partial<CombatRollPreview> = {}): CombatRollPreview {
  return { groups: [], bombard: [], dice_slots: [], facility_aa: false, ...overrides }
}

function input(overrides: Partial<BattleReadoutInput> = {}): BattleReadoutInput {
  return {
    gameConfig,
    kind: 'Regular',
    currentPower: GERMANY,
    defenderActor: UK,
    preview: preview(),
    ...overrides,
  }
}

const land = buildBattleReadout(
  input({
    preview: preview({
      groups: [
        group('Attacker', stack(GERMANY, INF, 3), [
          { count: 1, bonus: 1, threshold: 2 },
          { count: 2, bonus: 0, threshold: 1 },
        ]),
        group('Attacker', stack(GERMANY, ART, 1), [{ count: 1, bonus: 0, threshold: 2 }]),
        group('Attacker', stack(GERMANY, TANK, 1), [{ count: 1, bonus: 0, threshold: 3 }]),
        group('Defender', stack(UK, INF, 2), [{ count: 2, bonus: 0, threshold: 2 }]),
        group('Defender', stack(UK, FIGHTER, 1), [{ count: 1, bonus: 0, threshold: 4 }]),
      ],
    }),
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
assert(a2.attacker.chips.find((chip) => chip.unit === INF)?.name === gameConfig.unitName(INF), 'supported inf chip is still Infantry')
assert(land.abilityRows.length === 0, 'no ability strips in a plain land fight')
assert(land.attackerPowers.join(',') === String(GERMANY), 'attacker power header')
assert(land.defenderPowers.join(',') === String(UK), 'defender power header')

const withAaa = buildBattleReadout(
  input({
    preview: preview({
      groups: [
        group('Attacker', stack(GERMANY, FIGHTER, 2), [{ count: 2, bonus: 0, threshold: 3 }]),
        group('Defender', stack(UK, AAA, 1), [{ count: 1, bonus: 0, threshold: 0 }], ['AntiAircraft']),
        group('Defender', stack(UK, INF, 1), [{ count: 1, bonus: 0, threshold: 2 }]),
      ],
    }),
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
    preview: preview({
      groups: [group('Attacker', stack(GERMANY, BOMBER, 2), [{ count: 2, bonus: 0, threshold: 4 }], ['StrategicBomber'])],
      facility_aa: true,
      dice_slots: [
        { side: 'Defender', power: UK, unit: null, threshold: 1 },
        { side: 'Defender', power: UK, unit: null, threshold: 1 },
      ],
    }),
    faces: [1, 6],
  }),
)
assert(sbr.combatRows.length === 0, 'SBR bombers are not on A4')
assert(sbr.abilityRows.some((row) => row.key === 'SB' && row.attacker.chips[0]?.unit === BOMBER), 'SBR bombers on SB strip')
const sbrAa = sbr.abilityRows.find((row) => row.key === 'AA')
assert(sbrAa?.defender.chips[0]?.unit === AAA && sbrAa?.defender.chips[0]?.name === 'Facility AA', 'facility AA chip on defender AA strip')
assert(sbrAa?.defender.dice.length === 2, 'facility AA dice one per bomber')
assert(sbrAa?.defender.dice[0]?.hit === true && sbrAa?.defender.dice[1]?.hit === false, 'AA dice hit on 1')
assert(sbr.dieSlotCount === 2, 'SBR AAA slot count matches bomber count')

const combatDiceStrips = buildBattleReadout(
  input({
    preview: preview({
      groups: [
        group('Attacker', stack(GERMANY, INF, 1), [{ count: 1, bonus: 0, threshold: 1 }]),
        group('Defender', stack(UK, INF, 1), [{ count: 1, bonus: 0, threshold: 2 }]),
      ],
      dice_slots: [
        { side: 'Attacker', power: GERMANY, unit: INF, threshold: 1 },
        { side: 'Defender', power: UK, unit: INF, threshold: 2 },
      ],
    }),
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
    preview: preview({
      groups: [
        group('Attacker', stack(GERMANY, INF, 1), [{ count: 1, bonus: 0, threshold: 1 }]),
        group('Defender', stack(UK, INF, 1), [{ count: 1, bonus: 0, threshold: 2 }]),
      ],
      bombard: [
        group('Attacker', stack(GERMANY, BB, 1, { moved: true, abilities: { bombarded: true } }), [
          { count: 1, bonus: 0, threshold: 4 },
        ]),
        group('Attacker', stack(GERMANY, BB, 1, { moved: false, abilities: { bombarded: true } }), [
          { count: 1, bonus: 0, threshold: 4 },
        ]),
        group('Attacker', stack(GERMANY, CA, 1, { abilities: { bombarded: true } }), [{ count: 1, bonus: 0, threshold: 3 }]),
      ],
      dice_slots: [
        { side: 'Attacker', power: GERMANY, unit: BB, threshold: 4 },
        { side: 'Attacker', power: GERMANY, unit: BB, threshold: 4 },
        { side: 'Attacker', power: GERMANY, unit: CA, threshold: 3 },
      ],
    }),
    faces: [4, 5, 3],
  }),
)
const bb4 = bombard.abilityRows.find((row) => row.key === 'BB4')
const bb3 = bombard.abilityRows.find((row) => row.key === 'BB3')
assert(bb4?.attacker.chips.length === 1 && bb4.attacker.chips[0]?.count === 2, 'moved+unmoved BB merge into one chip')
assert(bb3?.attacker.chips[0]?.unit === CA && bb3.attacker.chips[0]?.count === 1, 'CA on BB3 strip')
assert(bb4?.attacker.dice.length === 2 && bb3?.attacker.dice.length === 1, 'bombard dice sit on the BB strips')
assert(bb4?.attacker.dice[0]?.hit === true && bb4?.attacker.dice[1]?.hit === false, 'BB4 hits on <=4')

console.log('battleReadout.test.ts: ok')
