import { useEffect, useMemo, useState } from 'react'
import type { GameState, PhaseAction, UnitId } from '../api/types'
import type { GameConfig } from '../board/gameConfig'
import { bombardSelection } from '../engine'
import { useGame } from '../GameContext'
import { chipFromUnit, type ChipItem } from '../ui/Chip'
import { DockHeader } from '../ui/DockHeader'
import { DockProgressBar } from '../ui/DockProgressBar'
import { UnitTransfer, type UnitTransferChipPair } from '../ui/UnitTransfer'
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
  onAction: (action: PhaseAction) => boolean | Promise<boolean>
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
        <DockHeader title={title} meta={landName} onCollapse={() => onExpandedChange(false)} />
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
  compact,
  focusedId,
  setFocusedId,
  onAdjust,
}: BombardSeaBlockProps) {
  const { config: gameConfig } = useGame()
  const assigned = seaSelectedTotal(section, counts)
  const cap = section.unloadCap
  const seaName = gameConfig.describeTerritory(section.sea).name
  const focusRow = section.stacks.find((row) => row.key === focusedId) ?? null
  const focusItem = focusRow ? chipItem(gameConfig, focusRow) : null
  const focusSelected = focusRow ? selectedOnRow(counts, focusRow.key) : 0
  const stepperTitle = focusRow
    ? `${focusItem?.name ?? ''} · ${seaName} · at sea ${atSeaRemaining(focusRow, counts)} · battlefield ${focusSelected}`
    : undefined

  const pairs: UnitTransferChipPair[] = section.stacks.map((row) => {
    const rem = atSeaRemaining(row, counts)
    const here = selectedOnRow(counts, row.key)
    const seaEnabled = canAct && bombardChipEnabled(row, counts, 'sea')
    const bfEnabled = canAct && bombardChipEnabled(row, counts, 'battlefield')
    return {
      id: row.key,
      item: chipItem(gameConfig, row),
      fromQty: rem,
      toQty: here,
      from: {
        canAdd: canPlaceBombard(section, row, counts, 'sea'),
        canRemove: canUndeployBombard(row, counts, 'sea'),
        enabled: seaEnabled,
        title: row.moved && rem === 0 ? BOMBARD_MOVED_LOCK_TOOLTIP : undefined,
      },
      to: {
        canAdd: canPlaceBombard(section, row, counts, 'battlefield'),
        canRemove: canUndeployBombard(row, counts, 'battlefield'),
        enabled: bfEnabled,
        title: row.moved ? BOMBARD_MOVED_LOCK_TOOLTIP : undefined,
      },
    }
  })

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

      <UnitTransfer
        fromLabel="Currently at sea"
        toLabel="Battlefield"
        toMeta={`${assigned}/${cap} firers`}
        pairs={pairs}
        compact={compact}
        busy={controlsLocked}
        focusedId={focusedId}
        onFocusedIdChange={setFocusedId}
        onAdjust={onAdjust}
        stepperTitle={stepperTitle}
      />
    </div>
  )
}
