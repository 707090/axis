/**
 * Board highlight merge and overlay paint (no WASM). Run:
 *   npx --yes tsx src/game/board/boardHighlights.test.ts
 */
import type { GameState, TerritoryId } from '../api/types'
import {
  boardTerritoryHighlights,
  CHOOSABLE_HIGHLIGHT,
  mergeBoardHighlights,
  MOVE_HIGHLIGHT,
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
  mergeBoardHighlights('Mobilization', true, mobPaints, combat, movePaints) === mobPaints,
  'acting mobilization chrome wins over combat chrome',
)

assert(
  mergeBoardHighlights('Mobilization', false, mobPaints, combat, movePaints) === combat,
  'observer skips mobilization chrome and uses combat chrome',
)

assert(
  mergeBoardHighlights('CombatSelectBattle', true, null, combat, movePaints) === combat,
  'combat family chrome is used during Conduct Combat',
)

assert(
  mergeBoardHighlights('CombatMove', true, null, null, movePaints) === movePaints,
  'combat-move dests are a merge input, not a null fallthrough',
)

assert(
  mergeBoardHighlights('CombatMove', true, null, combat, movePaints) === combat,
  'explicit combat chrome still wins if provided',
)

const emptyMob = new Map<TerritoryId, Highlight>()
assert(
  mergeBoardHighlights('Mobilization', true, emptyMob, combat, movePaints) === emptyMob,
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

const moveState = { phase: 'CombatMove' } as GameState
const selectState = { phase: 'CombatSelectBattle' } as GameState
const mobState = { phase: 'Mobilization' } as GameState

const moveMapped = boardTerritoryHighlights(moveState, sources())
assert(moveMapped.size === 2 && moveMapped.get(9) === MOVE_HIGHLIGHT, 'combat-move dests paint as move')
assert(moveMapped.get(10) === MOVE_HIGHLIGHT, 'preserves combat-move ids')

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
  'without combatChrome, combat-move dests still paint (dock chrome wired later)',
)

assert(MOVE_HIGHLIGHT.fill === 0xc62828 && !MOVE_HIGHLIGHT.hatch, 'combat-move overlay stays red')
assert(QUEUED_HIGHLIGHT.hatch, 'queued paint uses hatch')
assert(CHOOSABLE_HIGHLIGHT.fill === 0xf3e2d0, 'choosable peach')
assert(SELECTED_HIGHLIGHT.stroke === 0x243447, 'selected ink stroke')
assert(RETREAT_HIGHLIGHT.fill === 0xd5dde6, 'retreat slate')

console.log('boardHighlights.test.ts: ok')
