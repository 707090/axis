import type { PowerId } from '../api/types'
import type { GameSeatRoster } from '../../lobby/api/types'

const EMPTY_ONLINE: ReadonlySet<PowerId> = new Set()

/** Project lobby account presence onto game seats for header online dots. */
export function projectOnlinePowers(
  roster: GameSeatRoster | null,
  onlinePlayerIds: ReadonlySet<string>,
): ReadonlySet<PowerId> {
  if (!roster) return EMPTY_ONLINE
  const online = new Set<PowerId>()
  for (const seat of roster.seats) {
    if (onlinePlayerIds.has(seat.player_id)) {
      online.add(seat.power_id as PowerId)
    }
  }
  return online
}
