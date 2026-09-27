import { client } from './generated/client.gen'
import {
  deleteGame as deleteGameSdk,
  dumpGameState as dumpGameStateSdk,
  getGame as getGameSdk,
  listGames as listGamesSdk,
  playAction as playActionSdk,
} from './generated/sdk.gen'
import type {
  ApiErrorBody,
  GameResponse,
  GameState,
  GameStateDumpBody,
  GameStateDumpResponse,
  GameSummary,
  SignedPhaseAction,
} from './types'
import { normalizeGame } from './gameWs'

export { parseGameWsMessage, serializeGameWsDraft, newDraftSlug } from './gameWs'
export type { ParsedGameWsMessage } from './gameWs'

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

async function unwrap<T>(result: {
  data?: T
  error?: unknown
  response: Response
}): Promise<T> {
  if (result.error !== undefined || !result.response.ok) {
    throw new ApiError(
      result.response.status,
      errorMessage(result.error, result.response.status),
    )
  }
  return result.data as T
}

async function unwrapGame(result: {
  data?: GameResponse
  error?: unknown
  response: Response
}): Promise<GameResponse> {
  return normalizeGame(await unwrap(result))
}

/** WebSocket URL for live `GameWsMessage` frames (`GET /games/{id}/ws`). */
export function gameWebSocketUrl(id: string): string {
  const path = `/games/${encodeURIComponent(id)}/ws`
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

export async function listGames(): Promise<GameSummary[]> {
  return unwrap(await listGamesSdk())
}

export async function getGame(id: string): Promise<GameResponse> {
  return unwrapGame(await getGameSdk({ path: { id } }))
}

export async function deleteGame(id: string): Promise<void> {
  const result = await deleteGameSdk({ path: { id } })
  if (result.error !== undefined || !result.response.ok) {
    throw new ApiError(result.response.status, errorMessage(result.error, result.response.status))
  }
}

export async function playAction(
  id: string,
  body: SignedPhaseAction,
): Promise<GameResponse> {
  return unwrapGame(
    await playActionSdk({
      path: { id },
      body,
    }),
  )
}

export async function dumpGameState(state: GameStateDumpBody | GameState): Promise<GameStateDumpResponse> {
  return unwrap(
    await dumpGameStateSdk({
      body: state as GameStateDumpBody,
    }),
  )
}
