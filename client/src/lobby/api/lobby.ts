import { client } from './generated/client.gen'
import {
  claimSeat as claimSeatSdk,
  createDevSession as createDevSessionSdk,
  createRoom as createRoomSdk,
  deleteRankedTicket as deleteRankedTicketSdk,
  deleteSession as deleteSessionSdk,
  getDevAuthStatus as getDevAuthStatusSdk,
  getGameSeatRoster as getGameSeatRosterSdk,
  getRoom as getRoomSdk,
  getSession as getSessionSdk,
  leaveSeat as leaveSeatSdk,
  listMyGames as listMyGamesSdk,
  listProfiles as listProfilesSdk,
  listRankedQueues as listRankedQueuesSdk,
  listRooms as listRoomsSdk,
  login as loginSdk,
  loginOptions as loginOptionsSdk,
  putRankedTicket as putRankedTicketSdk,
  register as registerSdk,
  registerOptions as registerOptionsSdk,
  startRoom as startRoomSdk,
  updateRoomSettings as updateRoomSettingsSdk,
} from './generated/sdk.gen'
import type {
  ApiErrorBody,
  EnqueueRankedRequest,
  GameSeatRoster,
  Player,
  PlayerGame,
  ProfileSummary,
  RankedQueueTicket,
  RankedQueuesResponse,
  Room,
} from './types'
import type { DevAuthStatus, WebAuthnJson } from './generated/types.gen'

const API_BASE = import.meta.env.VITE_API_BASE_URL ?? ''

client.setConfig({
  baseUrl: API_BASE,
  credentials: 'include',
})

function lobbyWebSocketUrl(path: string): string {
  if (API_BASE) {
    const base = new URL(API_BASE, window.location.href)
    base.protocol = base.protocol === 'https:' ? 'wss:' : 'ws:'
    base.pathname = `${base.pathname.replace(/\/$/, '')}${path}`
    base.search = ''
    base.hash = ''
    return base.toString()
  }
  const { protocol, host } = window.location
  const wsProtocol = protocol === 'https:' ? 'wss:' : 'ws:'
  return `${wsProtocol}//${host}${path}`
}

/** WebSocket URL for live `RoomWsMessage` frames (`GET /lobby/rooms/{id}/ws`). */
export function roomWebSocketUrl(id: string): string {
  return lobbyWebSocketUrl(`/lobby/rooms/${encodeURIComponent(id)}/ws`)
}

/** WebSocket URL for live `PresenceWsMessage` frames (`GET /lobby/presence/ws`). */
export function presenceWebSocketUrl(): string {
  return lobbyWebSocketUrl('/lobby/presence/ws')
}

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

async function unwrap<T>(result: { data?: T; error?: unknown; response?: Response }): Promise<T> {
  const status = result.response?.status ?? 0
  if (result.error !== undefined || !result.response?.ok) {
    throw new ApiError(status, errorMessage(result.error, status))
  }
  return result.data as T
}

export async function registerOptions(name: string): Promise<WebAuthnJson> {
  return unwrap(await registerOptionsSdk({ body: { name } }))
}

export async function register(name: string, credential: WebAuthnJson): Promise<Player> {
  return unwrap(await registerSdk({ body: { name, credential } }))
}

export async function loginOptions(): Promise<WebAuthnJson> {
  return unwrap(await loginOptionsSdk())
}

export async function loginWithPasskey(credential: WebAuthnJson): Promise<Player> {
  return unwrap(await loginSdk({ body: { credential } }))
}

export async function currentPlayer(): Promise<Player> {
  return unwrap(await getSessionSdk())
}

export async function logout(): Promise<void> {
  const result = await deleteSessionSdk()
  const status = result.response?.status ?? 0
  if (result.error !== undefined || !result.response?.ok) {
    throw new ApiError(status, errorMessage(result.error, status))
  }
}

export async function getDevAuthStatus(): Promise<DevAuthStatus> {
  return unwrap(await getDevAuthStatusSdk())
}

export async function createDevSession(name: string): Promise<Player> {
  return unwrap(await createDevSessionSdk({ body: { name } }))
}

export async function listProfiles(): Promise<ProfileSummary[]> {
  return unwrap(await listProfilesSdk())
}

export async function listRooms(): Promise<Room[]> {
  return unwrap(await listRoomsSdk())
}

export async function createRoom(profileId: string): Promise<Room> {
  return unwrap(await createRoomSdk({ body: { settings: { profile_id: profileId } } }))
}

export async function getRoom(id: string): Promise<Room> {
  return unwrap(await getRoomSdk({ path: { id } }))
}

export async function updateRoomSettings(id: string, selections: Record<string, string>): Promise<Room> {
  return unwrap(await updateRoomSettingsSdk({ path: { id }, body: { selections } }))
}

export async function claimSeat(id: string, powerId: number): Promise<Room> {
  return unwrap(await claimSeatSdk({ path: { id }, body: { power_id: powerId } }))
}

export async function leaveSeat(id: string, powerId: number): Promise<void> {
  const result = await leaveSeatSdk({ path: { id, power_id: powerId } })
  const status = result.response?.status ?? 0
  if (result.error !== undefined || !result.response?.ok) {
    throw new ApiError(status, errorMessage(result.error, status))
  }
}

export async function startRoom(id: string, options?: { hotseat?: boolean }): Promise<{ game_id: string }> {
  return unwrap(await startRoomSdk({ path: { id }, body: { hotseat: options?.hotseat ?? false } }))
}

export async function listMyGames(): Promise<PlayerGame[]> {
  return unwrap(await listMyGamesSdk())
}

export async function getGameSeatRoster(gameId: string): Promise<GameSeatRoster> {
  return unwrap(await getGameSeatRosterSdk({ path: { id: gameId } }))
}

export async function listRankedQueues(): Promise<RankedQueuesResponse> {
  return unwrap(await listRankedQueuesSdk())
}

export async function putRankedTicket(body: EnqueueRankedRequest): Promise<RankedQueueTicket> {
  return unwrap(await putRankedTicketSdk({ body }))
}

export async function deleteRankedTicket(): Promise<void> {
  const result = await deleteRankedTicketSdk()
  const status = result.response?.status ?? 0
  if (result.error !== undefined || !result.response?.ok) {
    throw new ApiError(status, errorMessage(result.error, status))
  }
}
