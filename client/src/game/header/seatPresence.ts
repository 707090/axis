import type { PowerId } from '../api/types'
import { catalogEntryIds, type GameConfig } from '../board/gameConfig'

/**
 * Powers whose seat player is currently connected for header roster / acting-block dots.
 *
 * TODO(https://trello.com/c/5dkrWXf0): wire real seat presence from game WS.
 */
export function seatOnlinePowers(
  gameConfig: GameConfig,
  _gameId: string,
): ReadonlySet<PowerId> {
  return new Set(catalogEntryIds(gameConfig.rules.powers ?? {}) as PowerId[])
}
