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
  PhaseAction,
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

async function unwrapGame(result: {
  data?: GameResponse
  error?: unknown
  response: Response
}): Promise<GameResponse> {
  const game = await unwrap(result)
  return {
    ...game,
    state: {
      ...game.state,
      active_battle: game.state.active_battle ?? null,
    },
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

/** Convenience: sign and submit a phase action using the given private key. */
export async function playSignedAction(
  id: string,
  historyLen: number,
  action: PhaseAction,
  signature: string,
): Promise<GameResponse> {
  return playAction(id, {
    action,
    history_len: historyLen,
    signature,
  })
}

export async function dumpGameState(state: GameState): Promise<GameStateDumpResponse> {
  return unwrap(
    await dumpGameStateSdk({
      body: state,
    }),
  )
}
