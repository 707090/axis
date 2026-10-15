/**
 * Multi-ring territoryDots helpers. Run:
 *   npx --yes tsx src/editor/pathUtils.rings.test.ts
 */
import type { BorderSection } from './editorTypes'
import {
  closedRingTerritoryIds,
  normalizeTerritoryDots,
  territoriesSharingDots,
} from './pathUtils'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

const legacy = normalizeTerritoryDots({
  1: ['a', 'b', 'c'],
  2: [['d', 'e', 'f'], ['g', 'h', 'i']],
  3: [],
})
assert(JSON.stringify(legacy[1]) === JSON.stringify([['a', 'b', 'c']]), 'wrap legacy flat ring')
assert(legacy[2]?.length === 2, 'keep multi-ring')
assert(legacy[3] === undefined, 'drop empty')

const sections: BorderSection[] = [
  {
    id: '1|2|0',
    territory1: 1,
    territory2: 2,
    sectionId: 0,
    startDotId: 'a',
    endDotId: 'b',
    waypoints: [],
    pathD: 'M 0 0 L 1 0',
  },
  {
    id: '1|2|1',
    territory1: 1,
    territory2: 2,
    sectionId: 1,
    startDotId: 'b',
    endDotId: 'c',
    waypoints: [],
    pathD: 'M 1 0 L 1 1',
  },
  {
    id: '1|2|2',
    territory1: 1,
    territory2: 2,
    sectionId: 2,
    startDotId: 'c',
    endDotId: 'a',
    waypoints: [],
    pathD: 'M 1 1 L 0 0',
  },
]

const oneRingClosed = closedRingTerritoryIds({ 1: [['a', 'b', 'c']] }, sections)
assert(oneRingClosed.has(1), 'single closed ring counts complete')

const twoRingsIncomplete = closedRingTerritoryIds(
  { 1: [['a', 'b', 'c'], ['x', 'y', 'z']] },
  sections,
)
assert(!twoRingsIncomplete.has(1), 'incomplete second ring is not complete')

const shared = territoriesSharingDots(
  { 5: [['p', 'q'], ['r']], 6: [['p', 'q', 's']] },
  'p',
  'q',
)
assert(JSON.stringify(shared) === JSON.stringify([5, 6]), 'share across rings')

console.log('pathUtils.rings.test.ts: ok')
