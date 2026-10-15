/**
 * Header play round from committed action history and catalog power count:
 * `floor(len(history) / powers.size) + 1` (round 1 at game start).
 */
export function playRound(historyLength: number, powerCount: number): number {
  return powerCount > 0 ? Math.floor(historyLength / powerCount) + 1 : 0
}
