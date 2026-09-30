/**
 * WebSocket envelope parse helpers (no WASM). Run:
 *   npx --yes tsx src/game/api/gameWs.test.ts
 */
import type { GameResponse, PhaseAction } from './types'
import { createPublishedSlugSet, parseGameWsMessage, serializeGameWsDraft } from './gameWs'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

const game = {
  id: '00000000-0000-0000-0000-000000000001',
  history: [],
  state: { phase: 'Purchase' },
  roll_log: [],
} as unknown as GameResponse

const snapshot = parseGameWsMessage(
  JSON.stringify({ kind: 'Snapshot', game }),
)
assert(snapshot?.kind === 'Snapshot', 'snapshot kind')
assert(snapshot.game.id === game.id, 'snapshot game id')
assert(Array.isArray(snapshot.game.roll_log), 'snapshot normalizes roll_log')

assert(
  parseGameWsMessage(JSON.stringify({ id: game.id, history: [], state: {} })) === null,
  'legacy unwrapped body is invalid',
)
assert(parseGameWsMessage('{') === null, 'invalid json')

const draftJson = serializeGameWsDraft(3, 'slug-a', {
  kind: 'CombatMove',
  moves: [],
  strategic_bombing_moves: [],
  disengaged_territories: [],
} as PhaseAction)
const draft = parseGameWsMessage(draftJson)
assert(draft?.kind === 'Draft', 'draft kind')
assert(draft.history_len === 3, 'draft history_len')
assert(draft.slug === 'slug-a', 'draft slug')
assert(draft.action?.kind === 'CombatMove', 'draft action kind')

assert(
  parseGameWsMessage(
    JSON.stringify({ kind: 'Draft', history_len: 0, action: null }),
  ) === null,
  'draft without slug is invalid',
)
assert(
  parseGameWsMessage(
    JSON.stringify({ kind: 'Draft', history_len: 0, slug: '', action: null }),
  ) === null,
  'empty slug is invalid',
)

const cleared = parseGameWsMessage(serializeGameWsDraft(0, 'clear-1', null))
assert(cleared?.kind === 'Draft', 'cleared draft kind')
assert(cleared.slug === 'clear-1', 'cleared draft slug')
assert(cleared.action === null, 'cleared draft action')

const published = createPublishedSlugSet(3)
published.add('a')
published.add('b')
published.add('c')
assert(published.has('a') && published.has('b') && published.has('c'), 'slug set membership')
published.add('d')
assert(!published.has('a'), 'slug set evicts oldest over cap')
assert(published.has('d'), 'slug set keeps newest')
published.delete('b')
assert(!published.has('b'), 'slug set delete')
published.clear()
assert(!published.has('c') && !published.has('d'), 'slug set clear')

console.log('gameWs tests ok')
