/**
 * Presence WS parse helpers. Run:
 *   npx --yes tsx src/lobby/api/presenceWs.test.ts
 */
import { parsePresenceWsMessage } from './presenceWs'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

const snapshot = parsePresenceWsMessage(
  JSON.stringify({
    kind: 'Snapshot',
    online: ['00000000-0000-0000-0000-000000000001'],
  }),
)
assert(snapshot?.kind === 'Snapshot', 'snapshot kind')
assert(snapshot.online.length === 1, 'snapshot online length')

const update = parsePresenceWsMessage(
  JSON.stringify({
    kind: 'Update',
    player_id: '00000000-0000-0000-0000-000000000002',
    online: false,
  }),
)
assert(update?.kind === 'Update', 'update kind')
assert(update.online === false, 'update online')

assert(parsePresenceWsMessage('{') === null, 'invalid json')
assert(
  parsePresenceWsMessage(JSON.stringify({ kind: 'Snapshot', online: [1] })) === null,
  'non-string online ids rejected',
)
assert(
  parsePresenceWsMessage(JSON.stringify({ kind: 'Update', player_id: 'x' })) === null,
  'update missing online rejected',
)

console.log('presenceWs.test.ts: ok')
