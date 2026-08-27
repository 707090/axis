import type { ApiErrorBody, GameResponse, GameSummary, PhaseActionIds } from './types'

const API_BASE = import.meta.env.VITE_API_BASE_URL ?? ''

export class ApiError extends Error {
  status: number

  constructor(status: number, message: string) {
    super(message)
    this.name = 'ApiError'
    this.status = status
  }
}

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const response = await fetch(`${API_BASE}${path}`, {
    ...init,
    headers: {
      ...(init?.body ? { 'Content-Type': 'application/json' } : {}),
      ...init?.headers,
    },
  })

  if (response.status === 204) {
    return undefined as T
  }

  const text = await response.text()
  const body = text ? (JSON.parse(text) as unknown) : null

  if (!response.ok) {
    const message =
      body && typeof body === 'object' && body !== null && 'error' in body
        ? String((body as ApiErrorBody).error)
        : `HTTP ${response.status}`
    throw new ApiError(response.status, message)
  }

  return body as T
}

export function listGames(): Promise<GameSummary[]> {
  return request<GameSummary[]>('/games')
}

export function createGame(): Promise<GameResponse> {
  return request<GameResponse>('/games', { method: 'POST' })
}

export function getGame(id: string): Promise<GameResponse> {
  return request<GameResponse>(`/games/${id}`)
}

export function deleteGame(id: string): Promise<void> {
  return request<void>(`/games/${id}`, { method: 'DELETE' })
}

export function playAction(id: string, action: PhaseActionIds): Promise<GameResponse> {
  return request<GameResponse>(`/games/${id}/actions`, {
    method: 'POST',
    body: JSON.stringify(action),
  })
}
