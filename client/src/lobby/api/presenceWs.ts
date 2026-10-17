export type PresenceStatus = 'online' | 'offline'

export type ParsedPresenceWsMessage =
  | { kind: 'Snapshot'; statuses: Record<string, PresenceStatus> }
  | { kind: 'Update'; player_id: string; status: PresenceStatus }

function isPresenceStatus(value: unknown): value is PresenceStatus {
  return value === 'online' || value === 'offline'
}

function isStatusMap(value: unknown): value is Record<string, PresenceStatus> {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return false
  return Object.values(value).every(isPresenceStatus)
}

/** Parse a presence WS text frame, or `null` if invalid. */
export function parsePresenceWsMessage(data: string): ParsedPresenceWsMessage | null {
  try {
    const parsed = JSON.parse(data) as {
      kind?: unknown
      statuses?: unknown
      player_id?: unknown
      status?: unknown
    }
    if (parsed?.kind === 'Snapshot') {
      if (!isStatusMap(parsed.statuses)) return null
      return { kind: 'Snapshot', statuses: parsed.statuses }
    }
    if (parsed?.kind === 'Update') {
      if (typeof parsed.player_id !== 'string' || !isPresenceStatus(parsed.status)) {
        return null
      }
      return { kind: 'Update', player_id: parsed.player_id, status: parsed.status }
    }
    return null
  } catch {
    return null
  }
}
