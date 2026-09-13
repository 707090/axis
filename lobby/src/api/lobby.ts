import { client } from './generated/client.gen'
import {
  claimSeat as claimSeatSdk,
  createRoom as createRoomSdk,
  createSession as createSessionSdk,
  getRoom as getRoomSdk,
  getSession as getSessionSdk,
  leaveSeat as leaveSeatSdk,
  listMyGames as listMyGamesSdk,
  listRooms as listRoomsSdk,
  listRulesets as listRulesetsSdk,
  startRoom as startRoomSdk,
} from './generated/sdk.gen'
import type { ApiErrorBody, Player, PlayerGame, Room, RulesetSummary } from './types'

const API_BASE = import.meta.env.VITE_API_BASE_URL ?? ''

client.setConfig({
  baseUrl: API_BASE,
})

export class ApiError extends Error {
  status: number

  constructor(status: number, message: string) {
    super(message)
    this.name = 'ApiError'
    this.status = status
  }
}

function errorMessage(error: unknown, status: number): string {
  if (error && typeof error === 'object' && 'error' in error) {
    return String((error as ApiErrorBody).error)
  }
  return `HTTP ${status}`
}

async function unwrap<T>(result: { data?: T; error?: unknown; response: Response }): Promise<T> {
  if (result.error !== undefined || !result.response.ok) {
    throw new ApiError(result.response.status, errorMessage(result.error, result.response.status))
  }
  return result.data as T
}

function playerHeaders(name: string): { 'X-Player-Name': string } {
  return { 'X-Player-Name': name }
}

export async function login(name: string): Promise<Player> {
  return unwrap(
    await createSessionSdk({
      body: { name },
    }),
  )
}

export async function currentPlayer(name: string): Promise<Player> {
  return unwrap(
    await getSessionSdk({
      headers: playerHeaders(name),
    }),
  )
}

export async function listRulesets(name: string): Promise<RulesetSummary[]> {
  return unwrap(
    await listRulesetsSdk({
      headers: playerHeaders(name),
    }),
  )
}

export async function listRooms(name: string): Promise<Room[]> {
  return unwrap(
    await listRoomsSdk({
      headers: playerHeaders(name),
    }),
  )
}

export async function createRoom(name: string, rulesetId: string): Promise<Room> {
  return unwrap(
    await createRoomSdk({
      headers: playerHeaders(name),
      body: { settings: { ruleset_id: rulesetId } },
    }),
  )
}

export async function getRoom(name: string, id: string): Promise<Room> {
  return unwrap(
    await getRoomSdk({
      headers: playerHeaders(name),
      path: { id },
    }),
  )
}

export async function claimSeat(name: string, id: string, powerId: number): Promise<Room> {
  return unwrap(
    await claimSeatSdk({
      headers: playerHeaders(name),
      path: { id },
      body: { power_id: powerId },
    }),
  )
}

export async function leaveSeat(name: string, id: string, powerId: number): Promise<void> {
  const result = await leaveSeatSdk({
    headers: playerHeaders(name),
    path: { id, power_id: powerId },
  })
  if (result.error !== undefined || !result.response.ok) {
    throw new ApiError(result.response.status, errorMessage(result.error, result.response.status))
  }
}

export async function startRoom(name: string, id: string): Promise<{ game_id: string }> {
  return unwrap(
    await startRoomSdk({
      headers: playerHeaders(name),
      path: { id },
    }),
  )
}

export async function listMyGames(name: string): Promise<PlayerGame[]> {
  return unwrap(
    await listMyGamesSdk({
      headers: playerHeaders(name),
    }),
  )
}
