/**
 * Shore bombardment firer-picker helpers (no WASM). Run:
 *   npx --yes tsx src/game/combat/bombard.test.ts
 */
import type { BombardSelectionQuery } from '../engine/bombardSelection'
import {
  BOMBARD_MOVED_LOCK_TOOLTIP,
  adjustBombardCount,
  bombardChipLabel,
  bombardConfirmLabel,
  bombardSelectionValid,
  buildBombardAction,
  atSeaRemaining,
  bombardChipEnabled,
  canPlaceBombard,
  canUndeployBombard,
  compareBombardDefaultOrder,
  countsFromBombardAction,
  defaultFillCounts,
  seaArrivedSelected,
  seaSelectedTotal,
  sectionsFromQuery,
  totalSelected,
  type BombardChipRow,
  type BombardSeaSection,
} from './bombard'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

assert(bombardChipLabel('BB', false) === 'BB', 'unmoved abbrev')
assert(bombardChipLabel('BB', true) === 'BB (moved)', 'moved abbrev')
assert(bombardConfirmLabel(0) === 'Skip bombardment', 'empty selection is Skip bombardment')
assert(bombardConfirmLabel(1) === 'Fire 1 ship', 'singular fire label')
assert(bombardConfirmLabel(3) === 'Fire 3 ships', 'plural fire label')
assert(
  BOMBARD_MOVED_LOCK_TOOLTIP ===
    'Ships which moved in the combat move to a friendly sea zone must participate in bombardment',
  'moved-lock tooltip matches canvas',
)

const query: BombardSelectionQuery = {
  land: 10,
  seas: [
    {
      sea: 1,
      unload_cap: 2,
      min_arrived: 1,
      eligible: [
        { power: 0, unit: 10, count: 1, moved: true, abilities: {} },
        { power: 0, unit: 8, count: 2, moved: false, abilities: {} },
        { power: 0, unit: 10, count: 1, moved: false, abilities: {} },
      ],
    },
  ],
}

const attackOf = (unit: number) => (unit === 10 ? 4 : unit === 8 ? 3 : 0)
const sections = sectionsFromQuery(query, attackOf)
assert(sections.length === 1, 'one sea section')
assert(sections[0]!.stacks.length === 3, 'three eligible chip rows')

const ordered = [...sections[0]!.stacks].sort(compareBombardDefaultOrder)
assert(ordered[0]!.moved && ordered[0]!.unit === 10, 'moved BB sorts first')
assert(!ordered[1]!.moved && ordered[1]!.unit === 10, 'unmoved BB before CA')
assert(ordered[2]!.unit === 8, 'CA last by bombard roll')

const filled = defaultFillCounts(sections)
assert(filled[ordered[0]!.key] === 1, 'default fills the moved BB')
assert(filled[ordered[1]!.key] === 1, 'default fills one unmoved BB for remaining cap')
assert((filled[ordered[2]!.key] ?? 0) === 0, 'CA left at sea when cap full')
assert(seaSelectedTotal(sections[0]!, filled) === 2, 'default hits unload cap')
assert(seaArrivedSelected(sections[0]!, filled) === 1, 'default includes min arrived')
assert(bombardSelectionValid(sections, filled), 'default fill is valid')
assert(totalSelected(sections, filled) === 2, 'total selected matches cap fill')

const section = sections[0]!
const moved = section.stacks.find((row) => row.moved)!
const unmovedBb = section.stacks.find((row) => !row.moved && row.unit === 10)!
assert(atSeaRemaining(moved, filled) === 0, 'default places the only moved BB')
assert(
  !bombardChipEnabled(moved, filled, 'sea'),
  'at-sea locks moved chip only when rem is 0',
)
assert(
  !bombardChipEnabled(moved, filled, 'battlefield'),
  'battlefield always locks moved chips',
)
assert(!canUndeployBombard(moved, filled, 'battlefield'), 'moved on battlefield cannot undeploy')
assert(canUndeployBombard(unmovedBb, filled, 'battlefield'), 'unmoved firer can undeploy')
assert(
  !canPlaceBombard(section, moved, filled, 'battlefield'),
  'moved battlefield chip cannot place more',
)

let next = adjustBombardCount(sections, filled, moved.key, -1)
assert(next[moved.key] === filled[moved.key], 'adjust ignores undeploy on moved')
next = adjustBombardCount(sections, filled, unmovedBb.key, -1)
assert(next[unmovedBb.key] === 0, 'undeploy clears unmoved BB')
assert(!canPlaceBombard(section, unmovedBb, filled, 'sea'), 'cannot place when sea already at cap')
next = adjustBombardCount(sections, next, unmovedBb.key, 1)
assert(next[unmovedBb.key] === 1, 'place restores unmoved BB under cap')

const partialMoved: Record<string, number> = { ...emptyZero(sections), [moved.key]: 0 }
assert(
  bombardChipEnabled(moved, partialMoved, 'sea'),
  'at-sea moved chip stays interactive until fully placed',
)
assert(canPlaceBombard(section, moved, partialMoved, 'sea'), 'can place moved ships from at-sea')

const action = buildBombardAction(10, sections, filled)
assert(action.kind === 'SelectBombardment', 'action kind')
assert(
  action.kind === 'SelectBombardment' && action.SelectBombardment.length === 2,
  'two selection entries for filled stacks',
)
assert(
  action.kind === 'SelectBombardment' &&
    action.SelectBombardment.every((entry) => entry.land === 10 && entry.sea === 1),
  'selections target land from sea',
)
const hydratedBombard = countsFromBombardAction(sections, action)
assert(hydratedBombard[moved.key] === filled[moved.key], 'hydrate moved firer count')
assert(hydratedBombard[unmovedBb.key] === filled[unmovedBb.key], 'hydrate unmoved firer count')

const skip = buildBombardAction(10, sections, emptyZero(sections))
assert(
  skip.kind === 'SelectBombardment' && skip.SelectBombardment.length === 0,
  'skip submits empty selection',
)

function emptyZero(secs: BombardSeaSection[]): Record<string, number> {
  return Object.fromEntries(secs.flatMap((s) => s.stacks.map((r: BombardChipRow) => [r.key, 0])))
}

console.log('bombard.test.ts: ok')
