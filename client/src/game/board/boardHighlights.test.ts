/**
 * Board highlight merge and overlay paint (no WASM). Run:
 *   npx --yes tsx src/game/board/boardHighlights.test.ts
 */
import type { GameState, TerritoryId } from '../api/types'
import { combatHighlights } from '../combat/combatHighlights'
import {
  boardTerritoryHighlights,
  CHOOSABLE_HIGHLIGHT,
  COMPANION_HIGHLIGHT,
  CONTINUATION_HIGHLIGHT,
  mergeBoardHighlights,
  MOVE_HIGHLIGHT,
  SBR_MOVE_HIGHLIGHT,
  paintsForGradedDestinations,
  paintsForIds,
  QUEUED_HIGHLIGHT,
  RETREAT_HIGHLIGHT,
  SELECTED_HIGHLIGHT,
  type BoardHighlightSources,
  type Highlight,
} from './boardHighlights'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

const mobPaints = paintsForIds([4, 5], MOVE_HIGHLIGHT)
const combat = new Map<TerritoryId, Highlight>([
  [1, CHOOSABLE_HIGHLIGHT],
  [2, QUEUED_HIGHLIGHT],
  [50, SELECTED_HIGHLIGHT],
])
const movePaints = paintsForIds([9, 10], MOVE_HIGHLIGHT)

assert(
  mergeBoardHighlights({ kind: 'Mobilization' }, true, mobPaints, combat, movePaints) === mobPaints,
  'acting mobilization chrome wins over combat chrome',
)

assert(
  mergeBoardHighlights({ kind: 'Mobilization' }, false, mobPaints, combat, movePaints) === combat,
  'observer skips mobilization chrome and uses combat chrome',
)

assert(
  mergeBoardHighlights({ kind: 'CombatSelectBattle' }, true, null, combat, movePaints) === combat,
  'combat family chrome is used during Conduct Combat',
)

assert(
  mergeBoardHighlights({ kind: 'CombatMove' }, true, null, null, movePaints) === movePaints,
  'combat-move dests are a merge input, not a null fallthrough',
)

assert(
  mergeBoardHighlights({ kind: 'CombatMove' }, true, null, combat, movePaints) === combat,
  'explicit combat chrome still wins if provided',
)

const emptyMob = new Map<TerritoryId, Highlight>()
assert(
  mergeBoardHighlights({ kind: 'Mobilization' }, true, emptyMob, combat, movePaints) === emptyMob,
  'empty acting mobilization chrome still wins (no dests)',
)

function sources(overrides: Partial<BoardHighlightSources> = {}): BoardHighlightSources {
  return {
    canAct: true,
    mobilizationChrome: null,
    combatChrome: null,
    combatMoveHighlights: movePaints,
    ...overrides,
  }
}

const moveState = { phase: { kind: 'CombatMove' } } as GameState
const selectState = { phase: { kind: 'CombatSelectBattle' } } as GameState
const mobState = { phase: { kind: 'Mobilization' } } as GameState
const decisionState = { phase: { kind: 'Combat', step: { kind: 'AttackerDecision' } } } as GameState

const moveMapped = boardTerritoryHighlights(moveState, sources())
assert(moveMapped.size === 2 && moveMapped.get(9) === MOVE_HIGHLIGHT, 'combat-move dests paint as move')
assert(moveMapped.get(10) === MOVE_HIGHLIGHT, 'preserves combat-move ids')

const sbrPaints = paintsForIds([9], SBR_MOVE_HIGHLIGHT)
assert(
  boardTerritoryHighlights(moveState, sources({ combatMoveHighlights: sbrPaints })).get(9) ===
    SBR_MOVE_HIGHLIGHT,
  'SBR dests use lavender tint',
)

const combatMapped = boardTerritoryHighlights(
  selectState,
  sources({ combatChrome: { highlights: combat } }),
)
assert(combatMapped.get(1) === CHOOSABLE_HIGHLIGHT, 'choosable paint is applied')
assert(combatMapped.get(2) === QUEUED_HIGHLIGHT, 'queued paint is applied')
assert(combatMapped.get(50) === SELECTED_HIGHLIGHT, 'selected paint is applied')
assert(
  [...combatMapped.values()].every((paint) => paint !== MOVE_HIGHLIGHT),
  'combat chrome does not use the combat-move wash',
)

const retreatMapped = boardTerritoryHighlights(
  selectState,
  sources({ combatChrome: { highlights: new Map([[8, RETREAT_HIGHLIGHT]]) } }),
)
assert(retreatMapped.get(8) === RETREAT_HIGHLIGHT, 'retreat slate paint')

const mobMapped = boardTerritoryHighlights(
  mobState,
  sources({
    mobilizationChrome: {
      mode: 'units',
      highlights: mobPaints,
      selectedDestId: null,
      selectedSiteId: null,
      structureSelections: [],
    },
  }),
)
assert(
  mobMapped.get(4) === MOVE_HIGHLIGHT && mobMapped.get(5) === MOVE_HIGHLIGHT,
  'mobilization dests keep the existing move wash',
)

const noChromeMove = boardTerritoryHighlights(selectState, sources({ combatChrome: undefined }))
assert(
  noChromeMove.get(9) === MOVE_HIGHLIGHT && noChromeMove.get(10) === MOVE_HIGHLIGHT,
  'without combatChrome, combat-move dests still paint',
)

const nullChromeMove = boardTerritoryHighlights(selectState, sources({ combatChrome: null }))
assert(
  nullChromeMove.get(9) === MOVE_HIGHLIGHT && nullChromeMove.get(10) === MOVE_HIGHLIGHT,
  'null combatChrome leaves combat-move dests painting',
)

// Fixture chrome as PlayerGameView builds from combatHighlights (no WASM).
const selectChrome = combatHighlights({
  phase: { kind: 'CombatSelectBattle' },
  pending: [
    { territory: 1, kind: 'StrategicBombing', trivial: false },
    { territory: 2, kind: 'Amphibious', trivial: false },
    { territory: 3, kind: 'Regular', trivial: false },
  ],
  resolvable: [{ territory: 2, kind: 'Amphibious', trivial: false }],
  selectedTerritoryId: 2,
  activeTerritoryId: null,
  retreatDestinationIds: [],
  relatedSeaIds: [50, 51],
})
const selectWired = boardTerritoryHighlights(
  selectState,
  sources({ combatChrome: { highlights: selectChrome } }),
)
assert(selectWired.get(1) === QUEUED_HIGHLIGHT, 'wired select: queued leftover')
assert(selectWired.get(2) === SELECTED_HIGHLIGHT, 'wired select: selected amphib land')
assert(selectWired.get(50) === SELECTED_HIGHLIGHT, 'wired select: amphib sea')
assert(selectWired.get(51) === SELECTED_HIGHLIGHT, 'wired select: second amphib sea')
assert(selectWired.get(3) === QUEUED_HIGHLIGHT, 'wired select: later regular queued')
assert(!selectWired.has(9), 'wired combat chrome wins over combat-move dests')

const decisionChrome = combatHighlights({
  phase: { kind: 'Combat', step: { kind: 'AttackerDecision' } },
  pending: [],
  resolvable: [],
  selectedTerritoryId: null,
  activeTerritoryId: 3,
  retreatDestinationIds: [10, 12],
  relatedSeaIds: [],
})
const decisionWired = boardTerritoryHighlights(
  decisionState,
  sources({ combatChrome: { highlights: decisionChrome } }),
)
assert(decisionWired.get(3) === SELECTED_HIGHLIGHT, 'wired decision: active battle')
assert(decisionWired.get(10) === RETREAT_HIGHLIGHT, 'wired decision: retreat dest')
assert(decisionWired.get(12) === RETREAT_HIGHLIGHT, 'wired decision: second retreat dest')

const mobWinsOverCombat = boardTerritoryHighlights(
  mobState,
  sources({
    canAct: true,
    combatChrome: { highlights: selectChrome },
    mobilizationChrome: {
      mode: 'units',
      highlights: mobPaints,
      selectedDestId: null,
      selectedSiteId: null,
      structureSelections: [],
    },
  }),
)
assert(
  mobWinsOverCombat.get(4) === MOVE_HIGHLIGHT && !mobWinsOverCombat.has(2),
  'acting mobilization chrome still wins when combat chrome is also present',
)

assert(MOVE_HIGHLIGHT.fill === 0x2e7d32 && !MOVE_HIGHLIGHT.hatch, 'legal move overlay is green')
const gradedPaints = paintsForGradedDestinations([1], [2], [3], MOVE_HIGHLIGHT)
assert(gradedPaints.get(1) === MOVE_HIGHLIGHT, 'graded legal paint')
assert(gradedPaints.get(2) === CONTINUATION_HIGHLIGHT, 'graded continuation paint')
assert(gradedPaints.get(3) === COMPANION_HIGHLIGHT, 'graded companion paint')
const gradedPriority = paintsForGradedDestinations([1], [1], [1], MOVE_HIGHLIGHT)
assert(gradedPriority.get(1) === MOVE_HIGHLIGHT, 'legal paint wins over continuation/companion')
assert(QUEUED_HIGHLIGHT.hatch, 'queued paint uses hatch')
assert(CHOOSABLE_HIGHLIGHT.fill === 0xf3e2d0, 'choosable peach')
assert(SELECTED_HIGHLIGHT.stroke === 0x243447, 'selected ink stroke')
assert(RETREAT_HIGHLIGHT.fill === 0xd5dde6, 'retreat slate')

console.log('boardHighlights.test.ts: ok')
