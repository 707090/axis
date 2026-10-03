import { useMemo } from 'react'
import type { GameState, TerritoryId, TurnPhase } from '../api/types'
import type { MobilizationBoardChrome } from '../mobilization/MobilizationSubview'

/** Overlay paint for one territory (canvas lock colors). */
export type Highlight = {
  readonly fill: number
  readonly fillAlpha: number
  readonly stroke: number
  readonly strokeWidth: number
  readonly hatch: boolean
}

/** Legal (Ok) move destination — green. */
export const MOVE_HIGHLIGHT: Highlight = {
  fill: 0x2e7d32,
  fillAlpha: 0.42,
  stroke: 0x1b5e20,
  strokeWidth: 0.14,
  hatch: false,
}

/** NeedsContinuation destination — amber. */
export const CONTINUATION_HIGHLIGHT: Highlight = {
  fill: 0xf9a825,
  fillAlpha: 0.5,
  stroke: 0xf57f17,
  strokeWidth: 0.14,
  hatch: false,
}

/** NeedsCompanion destination — blue. */
export const COMPANION_HIGHLIGHT: Highlight = {
  fill: 0x1565c0,
  fillAlpha: 0.45,
  stroke: 0x0d47a1,
  strokeWidth: 0.14,
  hatch: false,
}

/** Strategic bombing legal destination tint (lavender; assault keeps {@link MOVE_HIGHLIGHT}). */
export const SBR_MOVE_HIGHLIGHT: Highlight = {
  fill: 0xe8d5e8,
  fillAlpha: 0.88,
  stroke: 0x8a5a8a,
  strokeWidth: 0.14,
  hatch: false,
}

/** Merge graded destination paints (legal / continuation / companion). */
export function paintsForGradedDestinations(
  legal: readonly TerritoryId[],
  needsContinuation: readonly TerritoryId[],
  needsCompanion: readonly TerritoryId[],
  legalPaint: Highlight = MOVE_HIGHLIGHT,
): Map<TerritoryId, Highlight> {
  const out = new Map<TerritoryId, Highlight>()
  for (const id of needsCompanion) out.set(id, COMPANION_HIGHLIGHT)
  for (const id of needsContinuation) out.set(id, CONTINUATION_HIGHLIGHT)
  for (const id of legal) out.set(id, legalPaint)
  return out
}

export const QUEUED_HIGHLIGHT: Highlight = {
  fill: 0xf6ebdf,
  fillAlpha: 0.92,
  stroke: 0xc47a3a,
  strokeWidth: 0.12,
  hatch: true,
}

export const CHOOSABLE_HIGHLIGHT: Highlight = {
  fill: 0xf3e2d0,
  fillAlpha: 0.88,
  stroke: 0xc47a3a,
  strokeWidth: 0.14,
  hatch: false,
}

/** Selected and active battles share this paint. */
export const SELECTED_HIGHLIGHT: Highlight = {
  fill: 0xe8c9a8,
  fillAlpha: 0.92,
  stroke: 0x243447,
  strokeWidth: 0.18,
  hatch: false,
}

export const RETREAT_HIGHLIGHT: Highlight = {
  fill: 0xd5dde6,
  fillAlpha: 0.88,
  stroke: 0x3a6ea5,
  strokeWidth: 0.14,
  hatch: false,
}

export const EMPTY_HIGHLIGHTS: ReadonlyMap<TerritoryId, Highlight> = new Map()

export type CombatBoardChrome = {
  readonly highlights: ReadonlyMap<TerritoryId, Highlight>
}

export type BoardHighlightSources = {
  readonly canAct: boolean
  /** When set (active mobilization chrome), these paints win over combat highlights. */
  readonly mobilizationChrome: MobilizationBoardChrome | null
  /** Conduct Combat overlays (pending/active/retreat). Wins over combat-move dests. */
  readonly combatChrome?: CombatBoardChrome | null
  /** Combat-move legal destinations; used when mobilization and combat chrome do not win. */
  readonly combatMoveHighlights?: ReadonlyMap<TerritoryId, Highlight>
}

export function paintsForIds(
  ids: readonly TerritoryId[],
  paint: Highlight,
): Map<TerritoryId, Highlight> {
  const out = new Map<TerritoryId, Highlight>()
  for (const id of ids) out.set(id, paint)
  return out
}

/**
 * Priority: acting mobilization chrome → combat family chrome → combat-move dests.
 */
export function mergeBoardHighlights(
  phase: TurnPhase,
  canAct: boolean,
  mobilization: ReadonlyMap<TerritoryId, Highlight> | null | undefined,
  combat: ReadonlyMap<TerritoryId, Highlight> | null | undefined,
  combatMove: ReadonlyMap<TerritoryId, Highlight> | null | undefined,
): ReadonlyMap<TerritoryId, Highlight> {
  if (canAct && phase.kind === 'Mobilization' && mobilization != null) return mobilization
  if (combat != null) return combat
  return combatMove ?? EMPTY_HIGHLIGHTS
}

export function boardTerritoryHighlights(
  state: GameState,
  sources: BoardHighlightSources,
): ReadonlyMap<TerritoryId, Highlight> {
  return mergeBoardHighlights(
    state.phase,
    sources.canAct,
    sources.canAct && state.phase.kind === 'Mobilization' && sources.mobilizationChrome
      ? sources.mobilizationChrome.highlights
      : null,
    sources.combatChrome?.highlights ?? null,
    sources.combatMoveHighlights ?? null,
  )
}

/** Memoized board highlights for PlayerGameView. */
export function useBoardHighlights(
  state: GameState,
  sources: BoardHighlightSources,
): ReadonlyMap<TerritoryId, Highlight> {
  const { canAct, mobilizationChrome, combatChrome, combatMoveHighlights } = sources
  return useMemo(
    () =>
      boardTerritoryHighlights(state, {
        canAct,
        mobilizationChrome,
        combatChrome,
        combatMoveHighlights,
      }),
    [state, canAct, mobilizationChrome, combatChrome, combatMoveHighlights],
  )
}
