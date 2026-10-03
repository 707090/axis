import { useEffect, useMemo, useState } from 'react'
import type { GameState, MobilizationAction, TerritoryId, UnitStack } from '../api/types'
import { MOVE_HIGHLIGHT, paintsForIds, type Highlight } from '../board/boardHighlights'
import type { GameConfig } from '../board/gameConfig'
import { DockBreakout } from '../ui/DockBreakout'
import { Chip, chipFromUnit } from '../ui/Chip'
import { DockHeader } from '../ui/DockHeader'
import { DockProgressBar } from '../ui/DockProgressBar'
import { usePortraitLayout } from '../ui/useMediaQuery'
import { useGame } from '../GameContext'
import type { EngineQueries } from '../engine'
import {
  allDeployableZones,
  assignedAtSite,
  buildMobilizationPlacements,
  buildStructurePlacements,
  countsFromMobilizationPlacements,
  countAtPlacement,
  destinationsForSite,
  fetchMobilizationData,
  mobilizationIsComplete,
  pendingStructureSlots,
  placementKey,
  producersForZone,
  remainingForUnit,
  resolveProducer,
  siteCanDeployTo,
  structurePlacementsComplete,
  structureSelectionsFromPlacements,
  toggleStructurePick,
  unitAllowedAt,
  type MobilizeDest,
} from './mobilization'
import './MobilizationSubview.css'

export type MobilizationUiMode = 'units' | 'facilities'

export type MobilizationBoardChrome = {
  readonly mode: MobilizationUiMode
  readonly highlights: ReadonlyMap<TerritoryId, Highlight>
  readonly selectedDestId: TerritoryId | null
  readonly selectedSiteId: TerritoryId | null
  readonly structureSelections: readonly TerritoryId[]
}

export type MobilizationSubviewProps = {
  state: GameState
  busy: boolean
  canAct: boolean
  compact: boolean
  collapsed: boolean
  onExpandedChange: (expanded: boolean) => void
  onMobilize: (action: MobilizationAction) => void
  /** Local editor emit only (does not run on inbound setDraft). */
  updateDraft?: (action: MobilizationAction | null) => void
  /** Inbound hydrate when this seat can act (no emit). */
  setDraft?: { action: MobilizationAction | null } | null
  /** Notify board highlights / selection (draft overlay uses the draft action). */
  onBoardChromeChange?: (chrome: MobilizationBoardChrome) => void
  /** Parent-driven territory click (units: pick dest; facilities: toggle IC land). */
  boardClickTerritoryId?: TerritoryId | null
  onBoardClickHandled?: () => void
}

function destForSite(
  gameConfig: GameConfig,
  sites: ReturnType<typeof fetchMobilizationData>['territories'],
  siteId: TerritoryId,
  destId: TerritoryId | null,
): MobilizeDest | null {
  const site = sites.find((s) => s.territory === siteId)
  if (!site || destId === null) return null
  return destinationsForSite(gameConfig, site).find((d) => d.id === destId) ?? null
}

/**
 * Mobilization dock subview: Pending | Deployed trays, board-driven destinations,
 * desktop type-5 / mobile type-4 chips, New ICs mode.
 */
export function MobilizationSubview({
  state,
  busy,
  canAct,
  compact,
  collapsed,
  onExpandedChange,
  onMobilize,
  updateDraft,
  setDraft = null,
  onBoardChromeChange,
  boardClickTerritoryId,
  onBoardClickHandled,
}: MobilizationSubviewProps) {
  const { config: gameConfig, queries } = useGame()
  const portrait = usePortraitLayout()
  const stackTrays = compact && portrait
  const [uiMode, setUiMode] = useState<MobilizationUiMode>('units')
  const [siteId, setSiteId] = useState<TerritoryId | null>(null)
  const [destId, setDestId] = useState<TerritoryId | null>(null)
  const [counts, setCounts] = useState<Record<string, number>>({})
  const [structureSelections, setStructureSelections] = useState<TerritoryId[]>([])
  const [focusedId, setFocusedId] = useState<string | null>(null)

  const inMobilization = state.phase.kind === 'Mobilization'
  const data = useMemo(
    () => (inMobilization ? fetchMobilizationData(queries, gameConfig, state) : null),
    [inMobilization, queries, gameConfig, state],
  )

  const sites = data?.territories ?? []
  const pendingUnits = data?.pendingUnits ?? []
  const structureSlots = data ? pendingStructureSlots(data.pendingStructures) : []
  const structureSlotCount = data?.pendingStructuresCount ?? 0
  const eligibleStructures = data?.eligibleStructureTerritories ?? []

  const pendingTotal = pendingUnits.reduce((sum, stack) => sum + stack.count, 0)
  const placedTotal = Object.values(counts).reduce((sum, n) => sum + n, 0)

  // Reset draft when entering/leaving mobilization or on power change.
  useEffect(() => {
    setCounts({})
    setStructureSelections([])
    setFocusedId(null)
    setUiMode('units')
    const first = inMobilization ? data?.territories[0] : undefined
    const id = first?.territory ?? null
    setSiteId(id)
    setDestId(id)
  }, [inMobilization, state.current_power])

  // Multi-client setDraft: apply inbound payload only (no updateDraft / WS emit).
  useEffect(() => {
    if (!canAct || !inMobilization || !setDraft || !data) return
    if (setDraft.action === null) {
      setCounts({})
      setStructureSelections([])
      return
    }
    setCounts(countsFromMobilizationPlacements(setDraft.action.placements))
    setStructureSelections(
      structureSelectionsFromPlacements(
        pendingStructureSlots(data.pendingStructures),
        setDraft.action.structure_placements,
      ),
    )
  }, [canAct, inMobilization, setDraft, data])

  const site = sites.find((s) => s.territory === siteId) ?? null
  const dest =
    site && destId !== null ? destForSite(gameConfig, sites, site.territory, destId) : null
  const siteUsed = site ? assignedAtSite(site.territory, counts) : 0
  const siteRem = site ? site.capacity - siteUsed : 0

  // Auto-deselect focus when zone can't accept the unit.
  useEffect(() => {
    if (!focusedId || !dest || !data) {
      if (focusedId && !dest) setFocusedId(null)
      return
    }
    const stack = pendingUnits.find((s) => String(s.unit) === focusedId)
    if (!stack || !unitAllowedAt(gameConfig, stack.unit, dest, state, counts)) {
      setFocusedId(null)
    }
  }, [destId, siteId, focusedId, counts, dest, pendingUnits, state, data, gameConfig])

  // Board territory clicks from PlayerGameView.
  useEffect(() => {
    if (boardClickTerritoryId === null || boardClickTerritoryId === undefined) return
    const zoneId = boardClickTerritoryId
    if (uiMode === 'facilities') {
      if (eligibleStructures.includes(zoneId)) {
        setStructureSelections((prev) => {
          const next = toggleStructurePick(prev, zoneId, structureSlotCount)
          emitMobilizationDraft(counts, next)
          return next
        })
      }
      onBoardClickHandled?.()
      return
    }
    const producer = resolveProducer(gameConfig, sites, zoneId, siteId)
    if (!producer) {
      onBoardClickHandled?.()
      return
    }
    setSiteId(producer.territory)
    setDestId(zoneId)
    onBoardClickHandled?.()
  }, [
    boardClickTerritoryId,
    uiMode,
    eligibleStructures,
    structureSlotCount,
    sites,
    siteId,
    gameConfig,
    onBoardClickHandled,
  ])

  const draft = useMemo((): MobilizationAction => {
    return {
      placements: buildMobilizationPlacements(sites, pendingUnits, counts),
      structure_placements: buildStructurePlacements(structureSlots, structureSelections),
    }
  }, [sites, pendingUnits, counts, structureSlots, structureSelections])

  function emitMobilizationDraft(
    nextCounts: Record<string, number>,
    nextStructures: TerritoryId[],
  ) {
    if (!canAct || !inMobilization || !updateDraft) return
    updateDraft({
      placements: buildMobilizationPlacements(sites, pendingUnits, nextCounts),
      structure_placements: buildStructurePlacements(structureSlots, nextStructures),
    })
  }

  useEffect(() => {
    if (!onBoardChromeChange || !inMobilization) return
    const ids =
      uiMode === 'facilities'
        ? eligibleStructures
        : allDeployableZones(gameConfig, sites).map((z) => z.id)
    onBoardChromeChange({
      mode: uiMode,
      highlights: paintsForIds(ids, MOVE_HIGHLIGHT),
      selectedDestId: destId,
      selectedSiteId: siteId,
      structureSelections,
    })
  }, [
    onBoardChromeChange,
    inMobilization,
    uiMode,
    eligibleStructures,
    sites,
    destId,
    siteId,
    structureSelections,
    gameConfig,
  ])

  function adjust(stack: UnitStack, delta: number) {
    if (!site || !dest) return
    if (!unitAllowedAt(gameConfig, stack.unit, dest, state, counts)) return
    const key = placementKey(site.territory, dest.id, stack)
    const here = counts[key] ?? 0
    const rem = remainingForUnit(stack, counts)
    const used = assignedAtSite(site.territory, counts)
    const remCap = site.capacity - used
    let nextCounts: Record<string, number>
    if (delta > 0) {
      if (rem <= 0 || remCap <= 0) return
      if (!unitAllowedAt(gameConfig, stack.unit, dest, state, counts)) return
      nextCounts = { ...counts, [key]: here + 1 }
    } else {
      if (here <= 0) return
      const next = here - 1
      nextCounts = { ...counts }
      if (next <= 0) delete nextCounts[key]
      else nextCounts[key] = next
    }
    setCounts(nextCounts)
    emitMobilizationDraft(nextCounts, structureSelections)
  }

  function selectSite(nextSiteId: TerritoryId) {
    const next = sites.find((s) => s.territory === nextSiteId)
    if (!next) return
    setSiteId(nextSiteId)
    setDestId((prevDest) => {
      if (prevDest !== null && siteCanDeployTo(gameConfig, next, prevDest)) return prevDest
      return nextSiteId
    })
  }

  const unitsComplete =
    pendingTotal === 0 ||
    (mobilizationIsComplete(pendingUnits, counts) && placedTotal === pendingTotal)
  const structuresComplete = structurePlacementsComplete(structureSelections, structureSlotCount)
  const canSubmit = canAct && unitsComplete && structuresComplete && !busy

  function onConfirm() {
    if (!canSubmit) return
    onMobilize(draft)
    setCounts({})
    setStructureSelections([])
    setFocusedId(null)
  }

  if (!canAct || !inMobilization || !data) return null

  const chipMode = compact ? 'mobile' : 'desktop'
  const viaClause =
    dest && producersForZone(gameConfig, sites, dest.id).length > 1 && site
      ? ` via ${gameConfig.describeTerritory(site.territory).name}`
      : ''
  const deployedLabel = !dest
    ? 'Deployed to zone'
    : `Deployed to ${gameConfig.describeTerritory(dest.id).name}${viaClause}`

  const focusStack = pendingUnits.find((s) => String(s.unit) === focusedId) ?? null
  const focusHere =
    focusStack && site && dest
      ? countAtPlacement(site.territory, dest.id, focusStack, counts)
      : 0
  const focusCanPlace =
    !!focusStack &&
    !!dest &&
    !!site &&
    remainingForUnit(focusStack, counts) > 0 &&
    siteRem > 0 &&
    unitAllowedAt(gameConfig, focusStack.unit, dest, state, counts)
  const focusTitle =
    focusStack && dest
      ? producersForZone(gameConfig, sites, dest.id).length > 1 && site
        ? `${gameConfig.unitName(focusStack.unit)} → ${gameConfig.describeTerritory(dest.id).name} via ${gameConfig.describeTerritory(site.territory).name}`
        : `${gameConfig.unitName(focusStack.unit)} → ${gameConfig.describeTerritory(dest.id).name}`
      : undefined

  const confirmButton = (
    <button
      type="button"
      className="mobilization-dock-confirm"
      disabled={!canSubmit}
      onClick={(e) => {
        e.stopPropagation()
        onConfirm()
      }}
    >
      Confirm mobilization
    </button>
  )

  if (collapsed) {
    return (
      <>
        <DockProgressBar
          leftLabel={`${placedTotal} / ${pendingTotal} units`}
          rightLabel={`IC ${structureSelections.length}/${structureSlotCount}`}
          percent={pendingTotal > 0 ? Math.min(100, (100 * placedTotal) / pendingTotal) : 100}
        />
        <div className="dock-toolbar">
          <span className="dock-meta grow">Mobilize</span>
          {confirmButton}
        </div>
      </>
    )
  }

  return (
    <>
      {compact ? (
        <DockHeader
          title="Mobilize"
          meta={`${placedTotal}/${pendingTotal}`}
          onDone={() => onExpandedChange(false)}
        />
      ) : null}
      <div className="dock-toolbar">
        <div className="mobilization-dock-budget-wrap grow">
          <DockProgressBar
            leftLabel={`${placedTotal} / ${pendingTotal} units`}
            rightLabel={`IC ${structureSelections.length}/${structureSlotCount}`}
            percent={pendingTotal > 0 ? Math.min(100, (100 * placedTotal) / pendingTotal) : 100}
          />
        </div>
        <div className="mobilization-dock-categories">
          <button
            type="button"
            className={uiMode === 'units' ? 'mobilization-dock-pill is-active' : 'mobilization-dock-pill'}
            disabled={busy}
            onClick={() => setUiMode('units')}
          >
            Units
          </button>
          <button
            type="button"
            className={
              uiMode === 'facilities' ? 'mobilization-dock-pill is-active' : 'mobilization-dock-pill'
            }
            disabled={busy || structureSlotCount === 0}
            onClick={() => setUiMode('facilities')}
          >
            New ICs
          </button>
        </div>
      </div>

      {uiMode === 'facilities' ? (
        <div className="mobilization-dock-facilities">
          <div className="mobilization-dock-section-label">
            New ICs · {structureSelections.length}/{structureSlotCount}
          </div>
          <div className="mobilization-dock-structure-slots">
            {Array.from({ length: structureSlotCount }, (_, index) => {
              const tid = structureSelections[index]
              const name = tid !== undefined ? gameConfig.describeTerritory(tid).name : '—'
              const label = structureSlots[index] !== undefined
                ? gameConfig.structureName(structureSlots[index]!)
                : 'IC'
              return (
                <button
                  key={index}
                  type="button"
                  className={
                    tid !== undefined
                      ? 'mobilization-dock-pill is-active'
                      : 'mobilization-dock-pill'
                  }
                  disabled={busy || tid === undefined}
                  onClick={() => {
                    if (tid === undefined) return
                    setStructureSelections((prev) => {
                      const next = prev.filter((id) => id !== tid)
                      emitMobilizationDraft(counts, next)
                      return next
                    })
                  }}
                >
                  {label} {index + 1} → {name}
                </button>
              )
            })}
          </div>
          {structureSlotCount > 0 && eligibleStructures.length === 0 ? (
            <p className="dock-meta">No eligible territories for new structures.</p>
          ) : null}
        </div>
      ) : (
        <>
          <div className="mobilization-dock-sites">
            {sites.map((s) => {
              const used = assignedAtSite(s.territory, counts)
              return (
                <button
                  key={s.territory}
                  type="button"
                  className={
                    siteId === s.territory
                      ? 'mobilization-dock-pill is-active'
                      : 'mobilization-dock-pill'
                  }
                  disabled={busy}
                  onClick={() => selectSite(s.territory)}
                >
                  {gameConfig.describeTerritory(s.territory).name} {used}/{s.capacity}
                  {s.can_mobilize_sea ? ' · sea' : ''}
                </button>
              )
            })}
          </div>

          <div
            className={
              stackTrays ? 'mobilization-dock-trays is-stacked' : 'mobilization-dock-trays'
            }
          >
            <div className="mobilization-dock-tray">
              <div className="mobilization-dock-section-label">Pending</div>
              <div className="mobilization-dock-chips">
                {pendingUnits.map((stack) => {
                  const rem = remainingForUnit(stack, counts)
                  const here =
                    site && dest ? countAtPlacement(site.territory, dest.id, stack, counts) : 0
                  const compatible =
                    dest !== null && unitAllowedAt(gameConfig, stack.unit, dest, state, counts)
                  const canPlace =
                    dest !== null && rem > 0 && siteRem > 0 && compatible
                  const canUndeploy = dest !== null && here > 0 && compatible
                  const item = chipFromUnit(gameConfig, stack.unit, {
                    id: String(stack.unit),
                    costLabel: gameConfig.unitAbbrev(stack.unit),
                  })
                  return (
                    <Chip
                      key={`p-${stack.unit}`}
                      item={item}
                      qty={rem}
                      canAdd={canPlace}
                      canRemove={canUndeploy}
                      enabled={compatible && dest !== null}
                      busy={busy}
                      mode={chipMode}
                      focused={focusedId === String(stack.unit)}
                      onAdjust={
                        chipMode === 'desktop' ? (delta) => adjust(stack, delta) : undefined
                      }
                      onFocus={
                        chipMode === 'mobile'
                          ? () =>
                              setFocusedId(
                                focusedId === String(stack.unit) ? null : String(stack.unit),
                              )
                          : undefined
                      }
                    />
                  )
                })}
              </div>
            </div>

            <div className="mobilization-dock-tray-divider" aria-hidden="true" />

            <div className="mobilization-dock-tray">
              <div className="mobilization-dock-section-label-row">
                <span className="mobilization-dock-section-label">{deployedLabel}</span>
                {site ? (
                  <span className="dock-meta">
                    {siteUsed}/{site.capacity}
                  </span>
                ) : null}
              </div>
              <div className="mobilization-dock-chips">
                {dest && site
                  ? pendingUnits
                      .map((stack) => ({
                        stack,
                        here: countAtPlacement(site.territory, dest.id, stack, counts),
                      }))
                      .filter((row) => row.here > 0)
                      .map(({ stack, here }) => {
                        const rem = remainingForUnit(stack, counts)
                        const compatible = unitAllowedAt(gameConfig, stack.unit, dest, state, counts)
                        const canPlace = rem > 0 && siteRem > 0 && compatible
                        const item = chipFromUnit(gameConfig, stack.unit, {
                          id: `d-${stack.unit}`,
                          costLabel: gameConfig.unitAbbrev(stack.unit),
                        })
                        return (
                          <Chip
                            key={`d-${stack.unit}`}
                            item={item}
                            qty={here}
                            canAdd={canPlace}
                            canRemove={here > 0}
                            enabled={compatible}
                            busy={busy}
                            mode={chipMode}
                            focused={focusedId === String(stack.unit)}
                            onAdjust={
                              chipMode === 'desktop'
                                ? (delta) => adjust(stack, delta)
                                : undefined
                            }
                            onFocus={
                              chipMode === 'mobile'
                                ? () =>
                                    setFocusedId(
                                      focusedId === String(stack.unit)
                                        ? null
                                        : String(stack.unit),
                                    )
                                : undefined
                            }
                          />
                        )
                      })
                  : null}
              </div>
            </div>
          </div>

          {compact ? (
            <DockBreakout
              item={
                focusStack
                  ? chipFromUnit(gameConfig, focusStack.unit, {
                      id: String(focusStack.unit),
                      costLabel: '',
                    })
                  : null
              }
              title={focusTitle}
              qty={focusHere}
              canAdd={focusCanPlace}
              canRemove={focusHere > 0}
              busy={busy}
              onAdjust={(delta) => {
                if (!focusStack) return
                adjust(focusStack, delta)
              }}
            />
          ) : null}
        </>
      )}

      {confirmButton}
    </>
  )
}

/** Highlight set for the board while the dock is active. */
export function mobilizationHighlightIds(
  queries: EngineQueries,
  gameConfig: GameConfig,
  state: GameState,
  mode: MobilizationUiMode,
): TerritoryId[] {
  if (state.phase.kind !== 'Mobilization') return []
  const data = fetchMobilizationData(queries, gameConfig, state)
  if (mode === 'facilities') return [...data.eligibleStructureTerritories]
  return allDeployableZones(gameConfig, data.territories).map((z) => z.id)
}
