/**
 * Submerge dock helpers (no WASM). Run:
 *   npx --yes tsx src/game/combat/submerge.test.ts
 */
import type { UnitStack } from '../api/types'
import {
  SUBMERGE_ASW_BLOCKED_TOOLTIP,
  buildSubmergeAction,
  buildSubmergeStacks,
  catalogSubmersibleCandidates,
  classifySubmergeChips,
  emptySubmergeCounts,
  eligibleSubmergeStacks,
  isSubmergePhase,
  stackOnSubmergeSide,
  type SubmergeChipRow,
} from './submerge'
import type { EligibleCasualtyStack } from './casualties'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

const attackerSubmerge = { kind: 'Combat', step: { kind: 'Submerge', battleside: 'Attacker' } } as const
const defenderSubmerge = { kind: 'Combat', step: { kind: 'Submerge', battleside: 'Defender' } } as const

assert(isSubmergePhase(attackerSubmerge), 'attacker submerge is a submerge phase')
assert(isSubmergePhase(defenderSubmerge), 'defender submerge is a submerge phase')
assert(!isSubmergePhase({ kind: 'CombatSelectBattle' }), 'select-battle is not submerge')

assert(
  stackOnSubmergeSide({ power: 1 }, attackerSubmerge, 1, () => 0),
  'attacker phase: current power is on side',
)
assert(
  !stackOnSubmergeSide({ power: 3 }, attackerSubmerge, 1, () => 0),
  'attacker phase: allied other power is not on side',
)

const alliances: Record<number, number> = { 0: 1, 1: 0, 2: 1, 3: 0 }
assert(
  stackOnSubmergeSide({ power: 0 }, defenderSubmerge, 1, (p) => alliances[p]),
  'defender phase: opposite alliance is on side',
)
assert(
  !stackOnSubmergeSide({ power: 3 }, defenderSubmerge, 1, (p) => alliances[p]),
  'defender phase: same alliance as attacker is not on side',
)

const board: UnitStack[] = [
  { power: 1, unit: 6, count: 2, abilities: {} },
  { power: 1, unit: 7, count: 1, abilities: {} },
  { power: 0, unit: 6, count: 1, abilities: {} },
]

const candidates = catalogSubmersibleCandidates(
  board,
  attackerSubmerge,
  1,
  (p) => alliances[p],
  (unit) => unit === 6,
)
assert(candidates.length === 1, 'only current-power Submersible candidates')
assert(candidates[0]?.shipCount === 2 && candidates[0]?.unit === 6, 'candidate aggregates count')

const eligible: EligibleCasualtyStack[] = []
const blockedOnly = classifySubmergeChips(candidates, eligible)
assert(blockedOnly.length === 1 && blockedOnly[0]?.selectable === false, 'ASW: candidate blocked')
assert(emptySubmergeCounts(blockedOnly), 'blocked rows contribute no count keys')
assert(Object.keys(emptySubmergeCounts(blockedOnly)).length === 0, 'no selectable counts when blocked')

const eligibleRows: EligibleCasualtyStack[] = [
  {
    key: candidates[0]!.key,
    layer: 'default',
    power: 1,
    unit: 6,
    shipCount: 2,
    max: 2,
    abilities: {},
  },
]
const open = classifySubmergeChips(candidates, eligibleRows)
assert(open.length === 1 && open[0]?.selectable === true, 'eligible candidate is selectable')
assert(emptySubmergeCounts(open)[open[0]!.key] === 0, 'selectable counts start at 0')

const orphanEligible: EligibleCasualtyStack[] = [
  {
    key: 'default:4:6:none:nofuel:nobomb:nocargo',
    layer: 'default',
    power: 4,
    unit: 6,
    shipCount: 1,
    max: 1,
    abilities: {},
  },
]
const union = classifySubmergeChips([], orphanEligible)
assert(union.length === 1 && union[0]?.selectable === true, 'eligible-only rows still surface')

const flat = eligibleSubmergeStacks({
  default: [{ power: 1, unit: 6, count: 2, abilities: {} }],
})
assert(flat.length === 1 && flat[0]?.max === 2, 'eligibleSubmergeStacks flattens selection')

const battleSea = 42
const action = buildSubmergeAction(
  attackerSubmerge,
  battleSea,
  buildSubmergeStacks(eligibleRows, { [eligibleRows[0]!.key]: 1 }),
)
assert(action?.kind === 'Move', 'attacker confirm builds Move')
assert(
  action?.kind === 'Move' &&
    action.moves.length === 1 &&
    action.moves[0]?.origin === battleSea &&
    action.moves[0]?.path.length === 0 &&
    action.moves[0]?.destination_layer === 'retreated' &&
    action.moves[0]?.stack.count === 1,
  'partial submerge is a same-territory retreated move',
)

const stay = buildSubmergeAction(defenderSubmerge, battleSea, buildSubmergeStacks(eligibleRows, {}))
assert(stay?.kind === 'Move', 'all-zero still builds defender submerge action')
assert(stay?.kind === 'Move' && stay.moves.length === 0, 'all-zero encodes empty moves (stay surfaced)')

const rows: SubmergeChipRow[] = [
  { ...eligibleRows[0]!, selectable: true },
  {
    key: 'default:1:6:blocked',
    layer: 'default',
    power: 1,
    unit: 6,
    shipCount: 1,
    max: 1,
    abilities: {},
    selectable: false,
  },
]
assert(Object.keys(emptySubmergeCounts(rows)).length === 1, 'only selectable keys in counts')
assert(SUBMERGE_ASW_BLOCKED_TOOLTIP.includes('Anti-Submarine'), 'tooltip names ASW')

console.log('submerge.test.ts: ok')
