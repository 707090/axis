/**
 * Presence WS parse helpers. Run:
 *   npx --yes tsx src/lobby/api/presenceWs.test.ts
 */
import { parsePresenceWsMessage } from './presenceWs'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

const alice = '00000000-0000-0000-0000-000000000001'
const bob = '00000000-0000-0000-0000-000000000002'

const snapshot = parsePresenceWsMessage(
  JSON.stringify({
    kind: 'Snapshot',
    statuses: { [alice]: 'online' },
  }),
)
assert(snapshot?.kind === 'Snapshot', 'snapshot kind')
assert(snapshot.statuses[alice] === 'online', 'snapshot statuses map')

const update = parsePresenceWsMessage(
  JSON.stringify({
    kind: 'Update',
    player_id: bob,
    status: 'offline',
  }),
)
assert(update?.kind === 'Update', 'update kind')
assert(update.status === 'offline', 'update status singular')

assert(parsePresenceWsMessage('{') === null, 'invalid json')
assert(
  parsePresenceWsMessage(JSON.stringify({ kind: 'Snapshot', online: [alice] })) === null,
  'legacy online array rejected',
)
assert(
  parsePresenceWsMessage(JSON.stringify({ kind: 'Update', player_id: bob, online: true })) === null,
  'legacy online boolean rejected',
)
assert(
  parsePresenceWsMessage(JSON.stringify({ kind: 'Snapshot', statuses: { [alice]: 'away' } })) === null,
  'unknown status rejected',
)

console.log('presenceWs.test.ts: ok')
