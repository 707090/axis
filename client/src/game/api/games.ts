import { client } from './generated/client.gen'
import {
  dumpGameState as dumpGameStateSdk,
  getGame as getGameSdk,
  playAction as playActionSdk,
} from './generated/sdk.gen'
import type {
  ApiErrorBody,
  ApiPlayActionErrorBody,
  GameConfig,
  GameResponse,
  GameState,
  GameStateDumpBody,
  GameStateDumpResponse,
  NextPhaseError,
  SignedPhaseAction,
} from './types'
import { normalizeGame } from './gameWs'

export {
  parseGameWsMessage,
  serializeGameWsDraft,
  newDraftSlug,
  createPublishedSlugSet,
} from './gameWs'
export type { ParsedGameWsMessage, DraftAction, PublishedSlugSet } from './gameWs'

const API_BASE = import.meta.env.VITE_API_BASE_URL ?? ''

client.setConfig({
  baseUrl: API_BASE,
})

export class ApiError extends Error {
  status: number
  /** Typed play-action rules error when the response was `PlayActionErrorBody`. */
  playError?: NextPhaseError

  constructor(status: number, message: string, playError?: NextPhaseError) {
    super(message)
    this.name = 'ApiError'
    this.status = status
    this.playError = playError
  }
}

function isPlayActionErrorBody(error: unknown): error is ApiPlayActionErrorBody {
  return (
    !!error &&
    typeof error === 'object' &&
    'error' in error &&
    typeof (error as ApiPlayActionErrorBody).error === 'object' &&
    (error as ApiPlayActionErrorBody).error !== null &&
    'kind' in ((error as ApiPlayActionErrorBody).error as object)
  )
}

function errorMessage(error: unknown, status: number): string {
  if (isPlayActionErrorBody(error)) {
    return `HTTP ${status}`
  }
  if (error && typeof error === 'object' && 'error' in error) {
    return String((error as ApiErrorBody).error)
  }
  return `HTTP ${status}`
}

async function unwrap<T>(result: {
  data?: T
  error?: unknown
  response?: Response
}): Promise<T> {
  const status = result.response?.status ?? 0
  if (result.error !== undefined || !result.response?.ok) {
    throw new ApiError(
      status,
      errorMessage(result.error, status),
      isPlayActionErrorBody(result.error) ? result.error.error : undefined,
    )
  }
  return result.data as T
}

async function unwrapGame(result: {
  data?: GameResponse
  error?: unknown
  response?: Response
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

export async function getGame(id: string): Promise<GameResponse> {
  return unwrapGame(await getGameSdk({ path: { id } }))
}

/**
 * Composed game-config document for a live game (`GET /games/{id}/config`).
 * Same shape as `GameConfig.fromDocument` — name, rules, setup, optional geometry,
 * and locale-projected `strings`.
 */
export async function getGameConfig(id: string, locale = 'en'): Promise<GameConfig> {
  // TODO: https://trello.com/c/PDb7Gf3m/115-request-scoped-locale-for-game-config-strings — stop hardcoding en
  const path = `/games/${encodeURIComponent(id)}/config?locale=${encodeURIComponent(locale)}`
  const res = await fetch(`${API_BASE}${path}`)
  if (!res.ok) {
    let message = `HTTP ${res.status}`
    try {
      const body = (await res.json()) as ApiErrorBody
      if (body?.error) message = String(body.error)
    } catch {
      /* keep status message */
    }
    throw new ApiError(res.status, message)
  }
  const data = (await res.json()) as Partial<GameConfig>
  if (typeof data.name !== 'string' || data.name.length === 0) {
    throw new ApiError(500, `Game config for ${id} is missing name`)
  }
  if (!data.rules || typeof data.rules !== 'object') {
    throw new ApiError(500, `Game config for ${id} is missing rules`)
  }
  if (!data.setup || typeof data.setup !== 'object') {
    throw new ApiError(500, `Game config for ${id} is missing setup`)
  }
  return data as GameConfig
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
