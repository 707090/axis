import { useEffect, useMemo, useState } from 'react'
import clsx from 'clsx'
import type { GameState, PhaseAction, UnitId } from '../api/types'
import type { GameConfig } from '../board/gameConfig'
import { bombardSelection } from '../engine'
import { useGame } from '../GameContext'
import { ChipStepper } from '../ui/ChipStepper'
import { Chip, chipFromUnit, type ChipItem } from '../ui/Chip'
import { DockHeader } from '../ui/DockHeader'
import { DockProgressBar } from '../ui/DockProgressBar'
import { BattleReadoutView } from './BattleReadoutView'
import {
  BOMBARD_MOVED_LOCK_TOOLTIP,
  adjustBombardCount,
  atSeaRemaining,
  bombardChipEnabled,
  bombardChipLabel,
  bombardConfirmLabel,
  bombardSelectionValid,
  buildBombardAction,
  canPlaceBombard,
  canUndeployBombard,
  countsFromBombardAction,
  defaultFillCounts,
  isBombardSelectPhase,
  seaSelectedTotal,
  sectionsFromQuery,
  selectedOnRow,
  totalSelected,
  type BombardChipRow,
  type BombardSeaSection,
} from './bombard'
import './CombatBombardSubview.css'

export type CombatBombardSubviewProps = {
  state: GameState
  busy: boolean
  /** False when the UI perspective is not the seat entitled to act. */
  canAct: boolean
  compact: boolean
  collapsed: boolean
  onExpandedChange: (expanded: boolean) => void
  onAction: (action: PhaseAction) => void | Promise<void>
  /** Local editor emit only (does not run on inbound setDraft). */
  updateDraft?: (action: PhaseAction | null) => void
  /** Inbound hydrate when this seat can act (no emit). */
  setDraft?: { action: PhaseAction | null } | null
}

/** Catalog `Bombard.attack` for default-fill ordering (0 when missing). */
function unitBombardAttack(gameConfig: GameConfig, unitId: UnitId): number {
  const unit = gameConfig.catalogs.units[unitId]
  if (!unit) return 0
  for (const entry of unit.abilities) {
    const base = entry.ability as { ability?: string; attack?: number } | undefined
    if (
      base &&
      typeof base === 'object' &&
      base.ability === 'Bombard' &&
      typeof base.attack === 'number'
    ) {
      return base.attack
    }
  }
  return 0
}

function chipItem(gameConfig: GameConfig, row: BombardChipRow): ChipItem {
  const name = gameConfig.unitName(row.unit)
  const abbrev = gameConfig.unitAbbrev(row.unit)
  return chipFromUnit(gameConfig, row.unit, {
    id: row.key,
    name: row.moved ? `${name} (moved)` : name,
    costLabel: bombardChipLabel(abbrev, row.moved),
  })
}

/** Combat-family dock subview for shore-bombardment firer selection. */
export function CombatBombardSubview({
  state,
  busy,
  canAct,
  compact,
  collapsed,
  onExpandedChange,
  onAction,
  updateDraft,
  setDraft = null,
}: CombatBombardSubviewProps) {
  const { config: gameConfig, queries } = useGame()
  const inBombard = isBombardSelectPhase(state.phase)
  const landId = state.active_battle?.territory

  const query = useMemo(() => {
    if (!inBombard) return { land: 0, seas: [] }
    return bombardSelection(queries, state)
  }, [inBombard, queries, state])

  const sections = useMemo(
    () => sectionsFromQuery(query, (unitId) => unitBombardAttack(gameConfig, unitId)),
    [query, gameConfig],
  )
  const sectionKey = sections
    .map(
      (section) =>
        `${section.sea}:${section.unloadCap}:${section.minArrived}:${section.stacks
          .map((row) => `${row.key}:${row.available}`)
          .join(',')}`,
    )
    .join('|')

  const [counts, setCounts] = useState<Record<string, number>>(() => defaultFillCounts(sections))
  const [focusedId, setFocusedId] = useState<string | null>(null)

  useEffect(() => {
    setCounts(defaultFillCounts(sections))
    setFocusedId(null)
  }, [state.phase, landId, sectionKey])

  // Multi-client setDraft: apply inbound payload only (no updateDraft / WS emit).
  useEffect(() => {
    if (!canAct || !inBombard || !setDraft) return
    if (setDraft.action === null) {
      setCounts(defaultFillCounts(sections))
      return
    }
    setCounts(countsFromBombardAction(sections, setDraft.action))
  }, [canAct, inBombard, setDraft, sections])

  const draftAction = useMemo(() => {
    if (!inBombard || landId === undefined) return null
    if (!bombardSelectionValid(sections, counts)) return null
    return buildBombardAction(landId, sections, counts)
  }, [inBombard, landId, sections, counts])

  function emitBombardDraft(nextCounts: Record<string, number>) {
    if (!canAct || !inBombard || !updateDraft || landId === undefined) return
    if (!bombardSelectionValid(sections, nextCounts)) {
      updateDraft(null)
      return
    }
    updateDraft(buildBombardAction(landId, sections, nextCounts))
  }

  if (!inBombard || !state.active_battle || landId === undefined) {
    return null
  }

  const landName = gameConfig.describeTerritory(landId).name
  const selectedTotal = totalSelected(sections, counts)
  const valid = bombardSelectionValid(sections, counts)
  const title = 'Shore bombardment'
  const chipMode = compact ? 'mobile' : 'desktop'
  const controlsLocked = busy || !canAct
  const confirmLabel = bombardConfirmLabel(selectedTotal)

  function adjust(key: string, delta: number) {
    if (!canAct || busy) return
    const next = adjustBombardCount(sections, counts, key, delta)
    setCounts(next)
    emitBombardDraft(next)
  }

  async function onConfirm() {
    if (!canAct || !valid || !draftAction) return
    await onAction(draftAction)
  }

  const confirmButton = (
    <button
      type="button"
      className="bombard-confirm"
      disabled={busy || !canAct || !valid}
      onClick={(e) => {
        e.stopPropagation()
        void onConfirm()
      }}
    >
      {confirmLabel}
    </button>
  )

  if (collapsed) {
    return (
      <div className="dock-toolbar">
        <span className="dock-meta grow">
          {selectedTotal === 0
            ? 'Skip bombardment'
            : `${selectedTotal} firer${selectedTotal === 1 ? '' : 's'}`}
        </span>
        {confirmButton}
      </div>
    )
  }

  return (
    <>
      {compact ? (
        <DockHeader title={title} meta={landName} onDone={() => onExpandedChange(false)} />
      ) : (
        <div className="dock-toolbar">
          <strong className="dock-title">{title}</strong>
          <span className="dock-meta grow">{landName}</span>
        </div>
      )}

      <BattleReadoutView state={state} />

      {!canAct ? <p className="muted">It&apos;s not your turn — viewing only.</p> : null}

      <p className="bombard-context">
        Select firers per unload sea (cap = units unloaded from that sea).
      </p>

      <div className="bombard-dock-scroll">
        {sections.length === 0 ? (
          <p className="muted">No invading seas need bombardment.</p>
        ) : (
          sections.map((section) => (
            <BombardSeaBlock
              key={section.sea}
              section={section}
              counts={counts}
              canAct={canAct}
              controlsLocked={controlsLocked}
              chipMode={chipMode}
              compact={compact}
              focusedId={focusedId}
              setFocusedId={setFocusedId}
              onAdjust={adjust}
            />
          ))
        )}
      </div>

      {confirmButton}
    </>
  )
}

type BombardSeaBlockProps = {
  section: BombardSeaSection
  counts: Record<string, number>
  canAct: boolean
  controlsLocked: boolean
  chipMode: 'desktop' | 'mobile'
  compact: boolean
  focusedId: string | null
  setFocusedId: (id: string | null) => void
  onAdjust: (key: string, delta: number) => void
}

function BombardSeaBlock({
  section,
  counts,
  canAct,
  controlsLocked,
  chipMode,
  compact,
  focusedId,
  setFocusedId,
  onAdjust,
}: BombardSeaBlockProps) {
  const { config: gameConfig } = useGame()
  const assigned = seaSelectedTotal(section, counts)
  const cap = section.unloadCap
  const seaName = gameConfig.describeTerritory(section.sea).name
  const showTicker = compact && focusedId !== null && section.stacks.some((row) => row.key === focusedId)
  const focusRow = section.stacks.find((row) => row.key === focusedId) ?? null
  const focusItem = focusRow ? chipItem(gameConfig, focusRow) : null
  const focusSelected = focusRow ? selectedOnRow(counts, focusRow.key) : 0
  const focusCanPlace = focusRow
    ? canPlaceBombard(section, focusRow, counts, 'sea')
    : false
  const focusCanUndeploy = focusRow
    ? canUndeployBombard(focusRow, counts, 'battlefield')
    : false

  return (
    <div className="bombard-sea-section">
      <div className="bombard-sea-heading">
        {seaName} · unload / bombard
      </div>
      <DockProgressBar
        className="bombard-sea-progress"
        leftLabel={`${assigned} / ${cap} on battlefield`}
        rightLabel={assigned < cap ? `${cap - assigned} left` : ''}
        percent={cap > 0 ? Math.min(100, (100 * assigned) / cap) : 100}
      />

      <div className={clsx('bombard-trays', { 'is-stacked': compact })}>
        <div className="bombard-tray">
          <div className="bombard-tray-label">Currently at sea</div>
          <div className="bombard-tray-chips">
            {section.stacks.map((row) => {
              const rem = atSeaRemaining(row, counts)
              const enabled = canAct && bombardChipEnabled(row, counts, 'sea')
              const locked = row.moved && rem === 0
              const item = chipItem(gameConfig, row)
              return (
                <Chip
                  key={`sea-${row.key}`}
                  item={item}
                  qty={rem}
                  canAdd={canPlaceBombard(section, row, counts, 'sea')}
                  canRemove={canUndeployBombard(row, counts, 'sea')}
                  enabled={enabled}
                  busy={controlsLocked}
                  mode={chipMode}
                  focused={enabled && focusedId === row.key}
                  title={locked ? BOMBARD_MOVED_LOCK_TOOLTIP : undefined}
                  onAdjust={chipMode === 'desktop' ? (delta) => onAdjust(row.key, delta) : undefined}
                  onFocus={
                    chipMode === 'mobile'
                      ? () => setFocusedId(focusedId === row.key ? null : row.key)
                      : undefined
                  }
                />
              )
            })}
          </div>
        </div>

        <div className="bombard-tray-divider" aria-hidden="true" />

        <div className="bombard-tray">
          <div className="bombard-tray-label-row">
            <span className="bombard-tray-label">Battlefield</span>
            <span className="dock-meta">
              {assigned}/{cap} firers
            </span>
          </div>
          <div className="bombard-tray-chips">
            {section.stacks
              .filter((row) => selectedOnRow(counts, row.key) > 0)
              .map((row) => {
                const here = selectedOnRow(counts, row.key)
                const enabled = canAct && bombardChipEnabled(row, counts, 'battlefield')
                const item = chipItem(gameConfig, row)
                return (
                  <Chip
                    key={`bf-${row.key}`}
                    item={item}
                    qty={here}
                    canAdd={canPlaceBombard(section, row, counts, 'battlefield')}
                    canRemove={canUndeployBombard(row, counts, 'battlefield')}
                    enabled={enabled}
                    busy={controlsLocked}
                    mode={chipMode}
                    focused={enabled && focusedId === row.key}
                    title={row.moved ? BOMBARD_MOVED_LOCK_TOOLTIP : undefined}
                    onAdjust={
                      chipMode === 'desktop' ? (delta) => onAdjust(row.key, delta) : undefined
                    }
                    onFocus={
                      chipMode === 'mobile'
                        ? () => setFocusedId(focusedId === row.key ? null : row.key)
                        : undefined
                    }
                  />
                )
              })}
          </div>
        </div>
      </div>

      {showTicker ? (
        <ChipStepper
          item={focusItem}
          title={
            focusRow
              ? `${focusItem?.name ?? ''} · ${seaName} · at sea ${atSeaRemaining(focusRow, counts)} · battlefield ${focusSelected}`
              : undefined
          }
          qty={focusSelected}
          canAdd={focusCanPlace}
          canRemove={focusCanUndeploy}
          busy={controlsLocked || (focusRow?.moved === true && focusSelected > 0)}
          onAdjust={(delta) => {
            if (!focusRow) return
            onAdjust(focusRow.key, delta)
          }}
        />
      ) : null}
    </div>
  )
}
