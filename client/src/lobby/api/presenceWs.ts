export type ParsedPresenceWsMessage =
  | { kind: 'Snapshot'; online: string[] }
  | { kind: 'Update'; player_id: string; online: boolean }

function isPlayerIdList(value: unknown): value is string[] {
  return Array.isArray(value) && value.every((id) => typeof id === 'string')
}

/** Parse a presence WS text frame, or `null` if invalid. */
export function parsePresenceWsMessage(data: string): ParsedPresenceWsMessage | null {
  try {
    const parsed = JSON.parse(data) as {
      kind?: unknown
      online?: unknown
      player_id?: unknown
    }
    if (parsed?.kind === 'Snapshot') {
      if (!isPlayerIdList(parsed.online)) return null
      return { kind: 'Snapshot', online: parsed.online }
    }
    if (parsed?.kind === 'Update') {
      if (typeof parsed.player_id !== 'string' || typeof parsed.online !== 'boolean') {
        return null
      }
      return { kind: 'Update', player_id: parsed.player_id, online: parsed.online }
    }
    return null
  } catch {
    return null
  }
}
