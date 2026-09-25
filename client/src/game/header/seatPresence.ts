import type { PowerId } from '../api/types'
import { catalogEntryIds, ruleset } from '../board/catalog'

/**
 * Powers whose seat player is currently connected for header roster / acting-block dots.
 *
 * TODO(https://trello.com/c/5dkrWXf0): wire real seat presence from game WS.
 */
export function seatOnlinePowers(_gameId: string): ReadonlySet<PowerId> {
  return new Set(catalogEntryIds(ruleset.catalogs.powers) as PowerId[])
}
