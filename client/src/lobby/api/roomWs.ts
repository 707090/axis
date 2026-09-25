import type { Room } from './types'

export type ParsedRoomWsMessage = { kind: 'Snapshot'; room: Room }

function isRoom(value: unknown): value is Room {
  if (!value || typeof value !== 'object') return false
  const room = value as Room
  return typeof room.id === 'string' && Array.isArray(room.seats) && Boolean(room.settings)
}

/** Parse a room WS text frame into a Snapshot envelope, or `null` if invalid. */
export function parseRoomWsMessage(data: string): ParsedRoomWsMessage | null {
  try {
    const parsed = JSON.parse(data) as { kind?: unknown; room?: unknown }
    if (parsed?.kind === 'Snapshot') {
      if (!isRoom(parsed.room)) return null
      return { kind: 'Snapshot', room: parsed.room }
    }
    return null
  } catch {
    return null
  }
}
