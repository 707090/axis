import { useEffect, useState } from 'react'
import type { PowerId } from '../api/types'
import type { GameSeatRoster } from '../../lobby/api/types'
import { getGameSeatRoster } from '../../lobby/api/lobby'
import { useOnlinePlayerIds } from '../../lobby/presence/PresenceContext'
import { projectOnlinePowers } from './seatPresenceProject'

export { projectOnlinePowers } from './seatPresenceProject'

/**
 * Powers whose seat player is currently online (lobby account presence × seat roster).
 * Empty until the roster loads or while PresenceProvider is absent.
 */
export function useSeatOnlinePowers(gameId: string): ReadonlySet<PowerId> {
  const onlinePlayerIds = useOnlinePlayerIds()
  const [roster, setRoster] = useState<GameSeatRoster | null>(null)

  useEffect(() => {
    let cancelled = false
    setRoster(null)
    void getGameSeatRoster(gameId)
      .then((next) => {
        if (!cancelled) setRoster(next)
      })
      .catch(() => {
        if (!cancelled) setRoster(null)
      })
    return () => {
      cancelled = true
    }
  }, [gameId])

  return projectOnlinePowers(roster, onlinePlayerIds)
}
