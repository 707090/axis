import { useEffect, useMemo, useState } from 'react'
import type { GameState, PhaseAction, TerritoryId, UnitStack } from '../api/types'
import {
  describeTerritory,
  structureName,
  unitAbbrev,
  unitName,
} from '../board/catalog'
import { PurchaseBreakout } from '../purchase/PurchaseBreakout'
import { PurchaseChip, type PurchaseChipItem } from '../purchase/PurchaseChip'
import { unitSilhouetteByName } from '../units/silhouettes'
import {
  allDeployableZones,
  assignedAtSite,
  buildMobilizationPlacements,
  buildStructurePlacements,
  countAtPlacement,
  destinationsForSite,
  draftStacksAtDest,
  fetchMobilizationData,
  mobilizationIsComplete,
  pendingStructureSlots,
  placementKey,
  producersForZone,
  remainingForUnit,
  resolveProducer,
  siteCanDeployTo,
  structurePlacementsComplete,
  toggleStructurePick,
  unitAllowedAt,
  type MobilizeDest,
} from './mobilization'
import './MobilizationDock.css'

export type MobilizationUiMode = 'units' | 'facilities'

export type MobilizationBoardChrome = {
  readonly mode: MobilizationUiMode
  readonly highlightedTerritoryIds: readonly TerritoryId[]
  readonly selectedDestId: TerritoryId | null
  readonly selectedSiteId: TerritoryId | null
  readonly structureSelections: readonly TerritoryId[]
  readonly draftByDest: ReadonlyMap<TerritoryId, { unit: number; count: number }[]>
}

export type MobilizationDockProps = {
  state: GameState
  busy: boolean
  canAct: boolean
  onMobilize: (action: PhaseAction) => void
  onDraftChange?: (action: PhaseAction | null) => void
  onExpandedChange?: (expanded: boolean) => void
  /** Notify board highlights / draft overlay / selection. */
  onBoardChromeChange?: (chrome: MobilizationBoardChrome) => void
  /** Parent-driven territory click (units: pick dest; facilities: toggle IC land). */
  boardClickTerritoryId?: TerritoryId | null
  onBoardClickHandled?: () => void
}

const COMPACT_MQ = '(max-width: 900px), (max-height: 560px)'
const PORTRAIT_MQ = '(orientation: portrait)'

function useCompactLayout(): boolean {
  const [compact, setCompact] = useState(() =>
    typeof window !== 'undefined' ? window.matchMedia(COMPACT_MQ).matches : false,
  )
  useEffect(() => {
    const mq = window.matchMedia(COMPACT_MQ)
    const onChange = () => setCompact(mq.matches)
    onChange()
    mq.addEventListener('change', onChange)
    return () => mq.removeEventListener('change', onChange)
  }, [])
  return compact
}

function usePortraitLayout(): boolean {
  const [portrait, setPortrait] = useState(() =>
    typeof window !== 'undefined' ? window.matchMedia(PORTRAIT_MQ).matches : true,
  )
  useEffect(() => {
    const mq = window.matchMedia(PORTRAIT_MQ)
    const onChange = () => setPortrait(mq.matches)
    onChange()
    mq.addEventListener('change', onChange)
    return () => mq.removeEventListener('change', onChange)
  }, [])
  return portrait
}

function ProgressBar({
  placed,
  pending,
  structuresPlaced,
  structureSlots,
}: {
  placed: number
  pending: number
  structuresPlaced: number
  structureSlots: number
}) {
  const pct = pending > 0 ? Math.min(100, (100 * placed) / pending) : 100
  return (
    <div className="mobilization-dock-budget">
      <div className="mobilization-dock-budget-labels">
        <span>
          {placed} / {pending} units
        </span>
        <span>
          IC {structuresPlaced}/{structureSlots}
        </span>
      </div>
      <div className="mobilization-dock-bar" aria-hidden="true">
        <i style={{ width: `${pct}%` }} />
      </div>
    </div>
  )
}

function chipWide(name: string): boolean {
  return unitSilhouetteByName(name)?.aspect === 2
}

function destForSite(
  sites: ReturnType<typeof fetchMobilizationData>['territories'],
  siteId: TerritoryId,
  destId: TerritoryId | null,
): MobilizeDest | null {
  const site = sites.find((s) => s.territory === siteId)
  if (!site || destId === null) return null
  return destinationsForSite(site).find((d) => d.id === destId) ?? null
}

/**
 * Bottom mobilization dock: Pending | Deployed trays, board-driven destinations,
 * desktop type-5 / mobile type-4 chips, New ICs mode.
 */
export function MobilizationDock({
  state,
  busy,
  canAct,
  onMobilize,
  onDraftChange,
  onExpandedChange,
  onBoardChromeChange,
  boardClickTerritoryId,
  onBoardClickHandled,
}: MobilizationDockProps) {
  const compact = useCompactLayout()
  const portrait = usePortraitLayout()
  const stackTrays = compact && portrait
  const [expanded, setExpanded] = useState(!compact)
  const [uiMode, setUiMode] = useState<MobilizationUiMode>('units')
  const [siteId, setSiteId] = useState<TerritoryId | null>(null)
  const [destId, setDestId] = useState<TerritoryId | null>(null)
  const [counts, setCounts] = useState<Record<string, number>>({})
  const [structureSelections, setStructureSelections] = useState<TerritoryId[]>([])
  const [focusedId, setFocusedId] = useState<string | null>(null)

  const inMobilization = state.phase === 'Mobilization'
  const data = useMemo(
    () => (inMobilization ? fetchMobilizationData(state) : null),
    [inMobilization, state],
  )

  const sites = data?.territories ?? []
  const pendingUnits = data?.pendingUnits ?? []
  const structureSlots = data ? pendingStructureSlots(data.pendingStructures) : []
  const structureSlotCount = data?.pendingStructuresCount ?? 0
  const eligibleStructures = data?.eligibleStructureTerritories ?? []

  const pendingTotal = pendingUnits.reduce((sum, stack) => sum + stack.count, 0)
  const placedTotal = Object.values(counts).reduce((sum, n) => sum + n, 0)

  // Seed default site/dest when entering mobilization.
  useEffect(() => {
    if (!inMobilization || !data) {
      setCounts({})
      setStructureSelections([])
      setFocusedId(null)
      setUiMode('units')
      setSiteId(null)
      setDestId(null)
      return
    }
    setCounts({})
    setStructureSelections([])
    setFocusedId(null)
    setUiMode('units')
    const first = data.territories[0]
    if (first) {
      setSiteId(first.territory)
      setDestId(first.territory)
    } else {
      setSiteId(null)
      setDestId(null)
    }
  }, [inMobilization, state.current_power])

  useEffect(() => {
    if (!compact) {
      setExpanded(true)
      onExpandedChange?.(false)
    }
  }, [compact, onExpandedChange])

  function setExpandedNotify(next: boolean) {
    setExpanded(next)
    onExpandedChange?.(compact && next)
  }

  const site = sites.find((s) => s.territory === siteId) ?? null
  const dest = site && destId !== null ? destForSite(sites, site.territory, destId) : null
  const siteUsed = site ? assignedAtSite(site.territory, counts) : 0
  const siteRem = site ? site.capacity - siteUsed : 0

  // Auto-deselect focus when zone can't accept the unit.
  useEffect(() => {
    if (!focusedId || !dest || !data) {
      if (focusedId && !dest) setFocusedId(null)
      return
    }
    const stack = pendingUnits.find((s) => String(s.unit) === focusedId)
    if (!stack || !unitAllowedAt(stack.unit, dest, state, counts)) {
      setFocusedId(null)
    }
  }, [destId, siteId, focusedId, counts, dest, pendingUnits, state, data])

  // Board territory clicks from PlayerGameView.
  useEffect(() => {
    if (boardClickTerritoryId === null || boardClickTerritoryId === undefined) return
    const zoneId = boardClickTerritoryId
    if (uiMode === 'facilities') {
      if (eligibleStructures.includes(zoneId)) {
        setStructureSelections((prev) => toggleStructurePick(prev, zoneId, structureSlotCount))
      }
      onBoardClickHandled?.()
      return
    }
    const producer = resolveProducer(sites, zoneId, siteId)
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
    onBoardClickHandled,
  ])

  const draft = useMemo((): PhaseAction => {
    return {
      kind: 'Mobilization',
      placements: buildMobilizationPlacements(sites, pendingUnits, counts),
      structure_placements: buildStructurePlacements(structureSlots, structureSelections),
    }
  }, [sites, pendingUnits, counts, structureSlots, structureSelections])

  useEffect(() => {
    if (!onDraftChange) return
    if (!canAct || !inMobilization) {
      onDraftChange(null)
      return
    }
    onDraftChange(draft)
  }, [canAct, inMobilization, draft, onDraftChange])

  useEffect(() => {
    if (!onBoardChromeChange || !inMobilization) return
    const highlighted =
      uiMode === 'facilities'
        ? eligibleStructures
        : allDeployableZones(sites).map((z) => z.id)
    const draftByDest = new Map<TerritoryId, { unit: number; count: number }[]>()
    for (const zone of allDeployableZones(sites)) {
      const rows = draftStacksAtDest(counts, zone.id).map((r) => ({
        unit: r.unit,
        count: r.count,
      }))
      if (rows.length > 0) draftByDest.set(zone.id, rows)
    }
    onBoardChromeChange({
      mode: uiMode,
      highlightedTerritoryIds: highlighted,
      selectedDestId: destId,
      selectedSiteId: siteId,
      structureSelections,
      draftByDest,
    })
  }, [
    onBoardChromeChange,
    inMobilization,
    uiMode,
    eligibleStructures,
    sites,
    counts,
    destId,
    siteId,
    structureSelections,
  ])

  function adjust(stack: UnitStack, delta: number) {
    if (!site || !dest) return
    if (!unitAllowedAt(stack.unit, dest, state, counts)) return
    const key = placementKey(site.territory, dest.id, stack)
    setCounts((prev) => {
      const here = prev[key] ?? 0
      const rem = remainingForUnit(stack, prev)
      const used = assignedAtSite(site.territory, prev)
      const remCap = site.capacity - used
      if (delta > 0) {
        if (rem <= 0 || remCap <= 0) return prev
        if (!unitAllowedAt(stack.unit, dest, state, prev)) return prev
        return { ...prev, [key]: here + 1 }
      }
      if (here <= 0) return prev
      const next = here - 1
      const copy = { ...prev }
      if (next <= 0) delete copy[key]
      else copy[key] = next
      return copy
    })
  }

  function selectSite(nextSiteId: TerritoryId) {
    const next = sites.find((s) => s.territory === nextSiteId)
    if (!next) return
    setSiteId(nextSiteId)
    setDestId((prevDest) => {
      if (prevDest !== null && siteCanDeployTo(next, prevDest)) return prevDest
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
    dest && producersForZone(sites, dest.id).length > 1 && site
      ? ` via ${describeTerritory(site.territory).name}`
      : ''
  const deployedLabel = !dest
    ? 'Deployed to zone'
    : `Deployed to ${describeTerritory(dest.id).name}${viaClause}`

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
    unitAllowedAt(focusStack.unit, dest, state, counts)
  const focusTitle =
    focusStack && dest
      ? producersForZone(sites, dest.id).length > 1 && site
        ? `${unitName(focusStack.unit)} → ${describeTerritory(dest.id).name} via ${describeTerritory(site.territory).name}`
        : `${unitName(focusStack.unit)} → ${describeTerritory(dest.id).name}`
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

  if (compact && !expanded) {
    return (
      <div
        className="mobilization-dock mobilization-dock-collapsed"
        data-mobilization-dock=""
        role="button"
        tabIndex={0}
        title="Tap to open mobilize panel"
        onClick={() => setExpandedNotify(true)}
        onKeyDown={(e) => {
          if (e.key === 'Enter' || e.key === ' ') {
            e.preventDefault()
            setExpandedNotify(true)
          }
        }}
      >
        <ProgressBar
          placed={placedTotal}
          pending={pendingTotal}
          structuresPlaced={structureSelections.length}
          structureSlots={structureSlotCount}
        />
        <div className="mobilization-dock-toolbar">
          <span className="mobilization-dock-meta grow">Mobilize</span>
          {confirmButton}
        </div>
      </div>
    )
  }

  return (
    <div className="mobilization-dock" data-mobilization-dock="">
      {compact ? (
        <div className="mobilization-dock-header">
          <strong>Mobilize</strong>
          <span className="mobilization-dock-meta">
            {placedTotal}/{pendingTotal}
          </span>
          <button type="button" className="mobilization-dock-done" onClick={() => setExpandedNotify(false)}>
            Done
          </button>
        </div>
      ) : null}

      <div className="mobilization-dock-toolbar">
        <div className="mobilization-dock-budget-wrap grow">
          <ProgressBar
            placed={placedTotal}
            pending={pendingTotal}
            structuresPlaced={structureSelections.length}
            structureSlots={structureSlotCount}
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
              const name = tid !== undefined ? describeTerritory(tid).name : '—'
              const label = structureSlots[index] !== undefined
                ? structureName(structureSlots[index]!)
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
                    setStructureSelections((prev) => prev.filter((id) => id !== tid))
                  }}
                >
                  {label} {index + 1} → {name}
                </button>
              )
            })}
          </div>
          {structureSlotCount > 0 && eligibleStructures.length === 0 ? (
            <p className="mobilization-dock-meta">No eligible territories for new structures.</p>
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
                  {describeTerritory(s.territory).name} {used}/{s.capacity}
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
                    dest !== null && unitAllowedAt(stack.unit, dest, state, counts)
                  const canPlace =
                    dest !== null && rem > 0 && siteRem > 0 && compatible
                  const canUndeploy = dest !== null && here > 0 && compatible
                  const name = unitName(stack.unit)
                  const item: PurchaseChipItem = {
                    id: String(stack.unit),
                    name,
                    costLabel: unitAbbrev(stack.unit),
                    wide: chipWide(name),
                  }
                  return (
                    <PurchaseChip
                      key={`p-${stack.unit}`}
                      item={item}
                      qty={rem}
                      canAdd={canPlace}
                      canRemove={canUndeploy}
                      compatible={compatible && dest !== null}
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
                  <span className="mobilization-dock-meta">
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
                        const compatible = unitAllowedAt(stack.unit, dest, state, counts)
                        const canPlace = rem > 0 && siteRem > 0 && compatible
                        const name = unitName(stack.unit)
                        const item: PurchaseChipItem = {
                          id: `d-${stack.unit}`,
                          name,
                          costLabel: unitAbbrev(stack.unit),
                          wide: chipWide(name),
                        }
                        return (
                          <PurchaseChip
                            key={`d-${stack.unit}`}
                            item={item}
                            qty={here}
                            canAdd={canPlace}
                            canRemove={here > 0}
                            compatible={compatible}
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
            <PurchaseBreakout
              item={
                focusStack
                  ? {
                      id: String(focusStack.unit),
                      name: unitName(focusStack.unit),
                      costLabel: '',
                      wide: chipWide(unitName(focusStack.unit)),
                    }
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
    </div>
  )
}

/** Highlight set for the board while the dock is active. */
export function mobilizationHighlightIds(
  state: GameState,
  mode: MobilizationUiMode,
): TerritoryId[] {
  if (state.phase !== 'Mobilization') return []
  const data = fetchMobilizationData(state)
  if (mode === 'facilities') return [...data.eligibleStructureTerritories]
  return allDeployableZones(data.territories).map((z) => z.id)
}
