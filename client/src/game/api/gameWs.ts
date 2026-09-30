import type { GameResponse, PhaseAction } from './types'

export type ParsedGameWsMessage =
  | { kind: 'Snapshot'; game: GameResponse }
  | { kind: 'Draft'; history_len: number; slug: string; action: PhaseAction | null }

/**
 * SeatApp / PlayerGameView sync + publish boundary. Dock does not take this type.
 * Inbound WS sets `slug`; local `updateDraft` publishes with `slug: null` (minted on send).
 */
export type DraftAction = {
  slug: string | null
  action: PhaseAction | null
}

const PUBLISHED_SLUG_CAP = 64

/** Bounded set of draft slugs this tab has published (in-flight echo suppression). */
export type PublishedSlugSet = {
  has(slug: string): boolean
  add(slug: string): void
  delete(slug: string): void
  clear(): void
}

export function createPublishedSlugSet(cap = PUBLISHED_SLUG_CAP): PublishedSlugSet {
  const order: string[] = []
  const set = new Set<string>()
  return {
    has(slug: string) {
      return set.has(slug)
    },
    add(slug: string) {
      if (set.has(slug)) return
      set.add(slug)
      order.push(slug)
      while (order.length > cap) {
        const oldest = order.shift()
        if (oldest !== undefined) set.delete(oldest)
      }
    },
    delete(slug: string) {
      if (!set.delete(slug)) return
      const index = order.indexOf(slug)
      if (index >= 0) order.splice(index, 1)
    },
    clear() {
      set.clear()
      order.length = 0
    },
  }
}

export function normalizeGame(game: GameResponse): GameResponse {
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

function isGameResponse(value: unknown): value is GameResponse {
  if (!value || typeof value !== 'object') return false
  const game = value as GameResponse
  return typeof game.id === 'string' && Array.isArray(game.history) && Boolean(game.state)
}

/** Parse a WS text frame into a `Snapshot` / `Draft` envelope, or `null` if invalid. */
export function parseGameWsMessage(data: string): ParsedGameWsMessage | null {
  try {
    const parsed = JSON.parse(data) as {
      kind?: unknown
      game?: unknown
      history_len?: unknown
      slug?: unknown
      action?: unknown
    }
    if (parsed?.kind === 'Snapshot') {
      if (!isGameResponse(parsed.game)) return null
      return { kind: 'Snapshot', game: normalizeGame(parsed.game) }
    }
    if (parsed?.kind === 'Draft') {
      const historyLen = parsed.history_len
      if (typeof historyLen !== 'number' || !Number.isFinite(historyLen)) {
        return null
      }
      if (typeof parsed.slug !== 'string' || parsed.slug.length === 0) {
        return null
      }
      const action = parsed.action == null ? null : (parsed.action as PhaseAction)
      return { kind: 'Draft', history_len: historyLen, slug: parsed.slug, action }
    }
    return null
  } catch {
    return null
  }
}

export function serializeGameWsDraft(
  historyLen: number,
  slug: string,
  action: PhaseAction | null,
): string {
  return JSON.stringify({
    kind: 'Draft',
    history_len: historyLen,
    slug,
    action,
  })
}

/** Opaque client id for one draft publish (echo / duplicate suppression). */
export function newDraftSlug(): string {
  if (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function') {
    return crypto.randomUUID()
  }
  return `draft-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`
}
