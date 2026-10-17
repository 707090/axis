/**
 * Seat presence projection. Run:
 *   npx --yes tsx src/game/header/seatPresence.test.ts
 */
import type { GameSeatRoster } from '../../lobby/api/types'
import { projectOnlinePowers } from './seatPresenceProject'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

const roster: GameSeatRoster = {
  game_id: '00000000-0000-0000-0000-000000000099',
  seats: [
    {
      power_id: 0,
      player_id: '00000000-0000-0000-0000-000000000001',
      player_name: 'Alice',
    },
    {
      power_id: 1,
      player_id: '00000000-0000-0000-0000-000000000002',
      player_name: 'Bob',
    },
  ],
}

assert(projectOnlinePowers(null, new Set(['00000000-0000-0000-0000-000000000001'])).size === 0, 'null roster')
assert(
  projectOnlinePowers(roster, new Set()).size === 0,
  'nobody online',
)

const aliceOnly = projectOnlinePowers(
  roster,
  new Set(['00000000-0000-0000-0000-000000000001']),
)
assert(aliceOnly.size === 1 && aliceOnly.has(0 as never), 'alice power online')

const both = projectOnlinePowers(
  roster,
  new Set([
    '00000000-0000-0000-0000-000000000001',
    '00000000-0000-0000-0000-000000000002',
  ]),
)
assert(both.size === 2 && both.has(0 as never) && both.has(1 as never), 'both online')

assert(
  projectOnlinePowers(roster, new Set(['00000000-0000-0000-0000-000000000099'])).size === 0,
  'unknown player ignored',
)

console.log('seatPresence.test.ts: ok')
