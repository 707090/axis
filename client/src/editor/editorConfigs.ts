import type { GameConfig as GameConfigDocument } from '../game/api/types'
import { GameConfig } from '../game/board/gameConfig'

const API_BASE = import.meta.env.VITE_API_BASE_URL ?? ''

export type EditorConfigSummary = {
  id: string
  name: string
}

export type EditorConfigDocument = {
  config: GameConfigDocument
}

async function readError(res: Response): Promise<string> {
  try {
    const body = (await res.json()) as { error?: string }
    if (body?.error) return body.error
  } catch {
    /* keep status text */
  }
  return `${res.status} ${res.statusText}`
}

/** Profiles from the server config library (`GET /configs`). */
export async function listEditorConfigs(): Promise<EditorConfigSummary[]> {
  const res = await fetch(`${API_BASE}/configs`)
  if (!res.ok) {
    throw new Error(`Failed to list game configs: ${await readError(res)}`)
  }
  const data = (await res.json()) as unknown
  if (!Array.isArray(data)) {
    throw new Error('Game config list is not an array')
  }
  return data.flatMap((entry) => {
    if (!entry || typeof entry !== 'object') return []
    const id = (entry as { id?: unknown }).id
    const name = (entry as { name?: unknown }).name
    if (typeof id !== 'string' || id.length === 0 || typeof name !== 'string') return []
    return [{ id, name }]
  })
}

/**
 * Default-option composition of one profile (`GET /configs/{id}`):
 * name, rules (board edges), setup, geometry, and locale-keyed strings.
 */
export async function loadEditorConfig(id: string): Promise<EditorConfigDocument> {
  const res = await fetch(`${API_BASE}/configs/${encodeURIComponent(id)}`)
  if (!res.ok) {
    throw new Error(`Failed to load game config ${id}: ${await readError(res)}`)
  }
  const data = (await res.json()) as Partial<EditorConfigDocument>
  if (
    typeof data.config?.name !== 'string' ||
    data.config.name.length === 0 ||
    !data.config.rules ||
    !data.config.setup
  ) {
    throw new Error(`Game config ${id} is missing name, rules, or setup`)
  }
  // TODO: https://trello.com/c/PDb7Gf3m/115-request-scoped-locale-for-game-config-strings — stop hardcoding en
  GameConfig.stringsFor(data.config.strings, 'en')
  return { config: data.config }
}
