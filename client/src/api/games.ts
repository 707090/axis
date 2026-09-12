import { client } from './generated/client.gen'
import {
  createGame as createGameSdk,
  deleteGame as deleteGameSdk,
  dumpGameState as dumpGameStateSdk,
  getGame as getGameSdk,
  listGames as listGamesSdk,
  playAction as playActionSdk,
} from './generated/sdk.gen'
import type {
  ApiErrorBody,
  CreateGameRequest,
  GameResponse,
  GameState,
  GameStateDumpResponse,
  GameSummary,
  SignedPhaseAction,
} from './types'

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

function normalizeGame(game: GameResponse): GameResponse {
  return {
    ...game,
    // Preserve public combat sub-seeds from PR #9 (live battle + full-game log).
    roll_log: game.roll_log ?? [],
    state: {
      ...game.state,
      active_battle: game.state.active_battle ?? null,
    },
  }
}

async function unwrapGame(result: {
  data?: GameResponse
  error?: unknown
  response: Response
}): Promise<GameResponse> {
  return normalizeGame(await unwrap(result))
}

/** WebSocket URL for live `GameResponse` snapshots (`GET /games/{id}/ws`). */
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

/** Parse a WS text frame into a normalized `GameResponse`, or `null` if invalid. */
export function parseGameWsMessage(data: string): GameResponse | null {
  try {
    const parsed = JSON.parse(data) as GameResponse
    if (
      typeof parsed?.id !== 'string' ||
      !Array.isArray(parsed?.history) ||
      !parsed.state
    ) {
      return null
    }
    return normalizeGame(parsed)
  } catch {
    return null
  }
}

export async function listGames(): Promise<GameSummary[]> {
  return unwrap(await listGamesSdk())
}

export async function createGame(body: CreateGameRequest): Promise<GameResponse> {
  return unwrapGame(await createGameSdk({ body }))
}

export async function getGame(id: string): Promise<GameResponse> {
  return unwrapGame(await getGameSdk({ path: { id } }))
}

export async function deleteGame(id: string): Promise<void> {
  await unwrap(await deleteGameSdk({ path: { id } }))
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

export async function dumpGameState(state: GameState): Promise<GameStateDumpResponse> {
  return unwrap(
    await dumpGameStateSdk({
      body: state,
    }),
  )
}
