/**
 * Header play round from committed action history and catalog power count:
 * `floor(len(history) / powers.size)`.
 */
export function playRound(historyLength: number, powerCount: number): number {
  return powerCount > 0 ? Math.floor(historyLength / powerCount) : 0
}
