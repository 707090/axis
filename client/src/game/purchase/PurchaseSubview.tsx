import { useEffect, useMemo, useRef, useState } from 'react'
import type { GameState, Purchases } from '../api/types'
import {
  catalogEntryIds,
  describeTerritory,
  ruleset,
  structureCost,
  structureName,
  unitCost,
} from '../board/catalog'
import type { Geometry } from '../board/geometry'
import { mobilizationSites } from '../engine'
import { pendingPurchaseChips } from '../header/pendingPurchaseChips'
import { DockBreakout } from '../ui/DockBreakout'
import {
  Chip,
  chipFromStructure,
  chipFromUnit,
  type ChipItem,
} from '../ui/Chip'
import { DockHeader } from '../ui/DockHeader'
import { DockProgressBar } from '../ui/DockProgressBar'
import {
  PURCHASE_CATEGORIES,
  buildPurchaseOrders,
  countsFromPurchaseOrders,
  damagedOwnedStructures,
  deployCapsFromSites,
  maxAffordableCount,
  maxPurchasableCount,
  maxRepairPoints,
  purchaseOrdersCost,
  purchaseOrdersEqual,
  repairKey,
  seaUnitCount,
  unitCountTotal,
  unitPurchaseCategory,
  type PurchaseCategory,
} from './purchase'
import './PurchaseSubview.css'

export type PurchaseSubviewProps = {
  geometry: Geometry
  state: GameState
  busy: boolean
  canAct: boolean
  compact: boolean
  collapsed: boolean
  onExpandedChange: (expanded: boolean) => void
  onPurchase: (orders: Purchases) => void
  /** Live purchase draft for WebSocket publish (same channel as move drafts). */
  onDraftChange?: (orders: Purchases | null) => void
  /** Opponent purchase draft while observing (read-only). */
  observerOrders?: Purchases | null
  /** Multi-client hydrate when this seat can act (`seq` bumps per inbound Draft). */
  syncedDraft?: { seq: number; orders: Purchases | null } | null
}

const UNIT_IDS = catalogEntryIds(ruleset.catalogs.units)
const STRUCTURE_IDS = catalogEntryIds(ruleset.catalogs.structures)
const UNIT_COUNT = UNIT_IDS.length === 0 ? 0 : Math.max(...UNIT_IDS) + 1
const STRUCTURE_COUNT = STRUCTURE_IDS.length === 0 ? 0 : Math.max(...STRUCTURE_IDS) + 1
const EMPTY_ORDERS: Purchases = { units: [], structures: [], repairs: {} }

function emptyUnitCounts(): number[] {
  return Array(UNIT_COUNT).fill(0)
}

function emptyStructureCounts(): number[] {
  return Array(STRUCTURE_COUNT).fill(0)
}

/**
 * Dock subview for the Purchase phase: category chips, budget bar, desktop type-5 /
 * mobile type-4 interactions, IPC + deploy (+ sea) hard limits.
 */
export function PurchaseSubview({
  geometry,
  state,
  busy,
  canAct,
  compact,
  collapsed,
  onExpandedChange,
  onPurchase,
  onDraftChange,
  observerOrders = null,
  syncedDraft = null,
}: PurchaseSubviewProps) {
  const [category, setCategory] = useState<PurchaseCategory>('land')
  const [focusedId, setFocusedId] = useState<string | null>(null)
  const [unitCounts, setUnitCounts] = useState(emptyUnitCounts)
  const [structureCounts, setStructureCounts] = useState(emptyStructureCounts)
  const [repairs, setRepairs] = useState<Record<string, number>>({})

  const inPurchase = state.phase === 'Purchase'
  const currentPower = state.current_power
  const bank = state.ipc[currentPower] ?? 0
  const repairTargets = damagedOwnedStructures(state)
  const deployCaps = deployCapsFromSites(mobilizationSites(state), repairs)
  const unitsOrdered = unitCountTotal(unitCounts)
  const seaOrdered = seaUnitCount(unitCounts, (unitId) => ruleset.catalogs.units[unitId]?.domain)
  const remainingTotalSlots = deployCaps.total - unitsOrdered
  const remainingSeaSlots = deployCaps.sea - seaOrdered

  useEffect(() => {
    setUnitCounts(emptyUnitCounts())
    setStructureCounts(emptyStructureCounts())
    setRepairs({})
    setFocusedId(null)
    setCategory('land')
  }, [currentPower, inPurchase])

  const totalCost = purchaseOrdersCost(unitCounts, structureCounts, repairs)
  const remainingIpc = bank - totalCost

  const draft = useMemo(
    (): Purchases => buildPurchaseOrders(currentPower, unitCounts, structureCounts, repairs),
    [currentPower, unitCounts, structureCounts, repairs],
  )
  const draftRef = useRef(draft)
  draftRef.current = draft
  const countsRef = useRef({ unitCounts, structureCounts, repairs })
  countsRef.current = { unitCounts, structureCounts, repairs }

  // Multi-client: apply inbound Draft for our acting seat (skip no-op echoes).
  useEffect(() => {
    if (!canAct || !inPurchase || !syncedDraft) return
    if (syncedDraft.orders === null) {
      const current = countsRef.current
      if (
        unitCountTotal(current.unitCounts) === 0 &&
        unitCountTotal(current.structureCounts) === 0 &&
        Object.keys(current.repairs).length === 0
      ) {
        return
      }
      setUnitCounts(emptyUnitCounts())
      setStructureCounts(emptyStructureCounts())
      setRepairs({})
      return
    }
    if (purchaseOrdersEqual(draftRef.current, syncedDraft.orders)) return
    const next = countsFromPurchaseOrders(syncedDraft.orders, UNIT_COUNT, STRUCTURE_COUNT)
    setUnitCounts(next.unitCounts)
    setStructureCounts(next.structureCounts)
    setRepairs(next.repairs)
  }, [canAct, inPurchase, syncedDraft])

  useEffect(() => {
    if (!onDraftChange) return
    if (!canAct || !inPurchase) {
      onDraftChange(null)
      return
    }
    onDraftChange(draft)
  }, [canAct, inPurchase, draft, onDraftChange])

  function adjustUnit(unitId: number, delta: number) {
    setUnitCounts((prev) => {
      const current = prev[unitId] ?? 0
      const cost = unitCost(unitId)
      const isSea = unitPurchaseCategory(unitId) === 'sea'
      const spent = purchaseOrdersCost(prev, structureCounts, repairs)
      const remIpc = bank - spent
      const caps = deployCapsFromSites(mobilizationSites(state), repairs)
      const totalSlots = caps.total - unitCountTotal(prev)
      const seaSlots = caps.sea - seaUnitCount(prev, (id) => ruleset.catalogs.units[id]?.domain)
      const max = maxPurchasableCount(current, remIpc, cost, totalSlots, seaSlots, isSea)
      const nextCount = Math.max(0, Math.min(max, current + delta))
      if (nextCount === current) return prev
      const next = prev.slice()
      next[unitId] = nextCount
      return next
    })
  }

  function adjustStructure(structureId: number, delta: number) {
    setStructureCounts((prev) => {
      const current = prev[structureId] ?? 0
      const cost = structureCost(structureId)
      const spent = purchaseOrdersCost(unitCounts, prev, repairs)
      const remIpc = bank - spent
      const max = maxAffordableCount(current, remIpc, cost)
      const nextCount = Math.max(0, Math.min(max, current + delta))
      if (nextCount === current) return prev
      const next = prev.slice()
      next[structureId] = nextCount
      return next
    })
  }

  function adjustRepair(key: string, damage: number, delta: number) {
    setRepairs((prev) => {
      const current = prev[key] ?? 0
      const spent = purchaseOrdersCost(unitCounts, structureCounts, prev)
      const remIpc = bank - spent
      const max = maxRepairPoints(current, damage, remIpc)
      const nextCount = Math.max(0, Math.min(max, current + delta))
      if (nextCount === current) return prev
      return { ...prev, [key]: nextCount }
    })
  }

  function onAdjust(id: string, delta: number) {
    if (id.startsWith('u:')) {
      adjustUnit(Number(id.slice(2)), delta)
      return
    }
    if (id.startsWith('s:')) {
      adjustStructure(Number(id.slice(2)), delta)
      return
    }
    if (id.startsWith('r:')) {
      const key = id.slice(2)
      const target = repairTargets.find((t) => repairKey(t.territory, t.structure) === key)
      if (!target) return
      adjustRepair(key, target.damage, delta)
    }
  }

  function onConfirm() {
    if (!canAct || totalCost > bank) return
    if (unitsOrdered > deployCaps.total) return
    if (seaOrdered > deployCaps.sea) return
    onPurchase(draft)
    setUnitCounts(emptyUnitCounts())
    setStructureCounts(emptyStructureCounts())
    setRepairs({})
    setFocusedId(null)
  }

  const chips: { item: ChipItem; qty: number; canAdd: boolean }[] = []

  if (category === 'facilities') {
    for (const structureId of STRUCTURE_IDS) {
      const qty = structureCounts[structureId] ?? 0
      const cost = structureCost(structureId)
      const max = maxAffordableCount(qty, remainingIpc, cost)
      chips.push({
        item: chipFromStructure(structureId, {
          id: `s:${structureId}`,
          costLabel: `${cost} IPC`,
        }),
        qty,
        canAdd: qty < max,
      })
    }
    for (const target of repairTargets) {
      const key = repairKey(target.territory, target.structure)
      const qty = repairs[key] ?? 0
      const max = maxRepairPoints(qty, target.damage, remainingIpc)
      chips.push({
        item: chipFromStructure(target.structure, {
          id: `r:${key}`,
          name: `${structureName(target.structure)} — ${describeTerritory(target.territory).name}`,
          costLabel: `1 IPC · max ${target.damage}`,
        }),
        qty,
        canAdd: qty < max,
      })
    }
  } else {
    for (const unitId of UNIT_IDS) {
      if (unitPurchaseCategory(unitId) !== category) continue
      const qty = unitCounts[unitId] ?? 0
      const cost = unitCost(unitId)
      const isSea = category === 'sea'
      const max = maxPurchasableCount(
        qty,
        remainingIpc,
        cost,
        remainingTotalSlots,
        remainingSeaSlots,
        isSea,
      )
      chips.push({
        item: chipFromUnit(unitId, {
          id: `u:${unitId}`,
          costLabel: `${cost} IPC`,
        }),
        qty,
        canAdd: qty < max,
      })
    }
  }

  if (!inPurchase) return null

  // Observer: read-only dock fed by remote purchase draft.
  if (!canAct) {
    const orders = observerOrders ?? EMPTY_ORDERS
    const observed = countsFromPurchaseOrders(orders, UNIT_COUNT, STRUCTURE_COUNT)
    const observedCost = purchaseOrdersCost(
      observed.unitCounts,
      observed.structureCounts,
      observed.repairs,
    )
    const observedUnits = unitCountTotal(observed.unitCounts)
    const observedCaps = deployCapsFromSites(mobilizationSites(state), observed.repairs)
    const observedChips = pendingPurchaseChips(orders)
    for (const [key, points] of Object.entries(observed.repairs)) {
      if (points <= 0) continue
      const [territoryRaw, structureRaw] = key.split(':')
      const territory = Number(territoryRaw)
      const structureId = Number(structureRaw)
      if (!Number.isFinite(territory) || !Number.isFinite(structureId)) continue
      observedChips.push({
        item: chipFromStructure(structureId, {
          id: `r-${key}`,
          name: `${structureName(structureId)} — ${describeTerritory(territory).name}`,
          costLabel: `${points} IPC`,
        }),
        qty: points,
        totalIpc: points,
      })
    }

    if (collapsed) {
      return (
        <>
          <DockProgressBar
            className="purchase-dock-budget"
            leftLabel={`${observedCost} spent`}
            rightLabel={`${bank - observedCost} / ${bank} IPC left`}
            percent={bank > 0 ? Math.min(100, (100 * observedCost) / bank) : 0}
          />
          <div className="dock-toolbar">
            <span className="dock-meta grow">
              Observing · {observedUnits} / {observedCaps.total} units
            </span>
          </div>
        </>
      )
    }

    return (
      <>
        {compact ? (
          <DockHeader
            title="Production"
            meta={`${bank - observedCost} IPC left`}
            onDone={() => onExpandedChange(false)}
          />
        ) : null}
        <p className="muted purchase-dock-hint">Observing purchase draft.</p>
        <DockProgressBar
          className="purchase-dock-budget"
          leftLabel={`${observedCost} spent`}
          rightLabel={`${bank - observedCost} / ${bank} IPC left`}
          percent={bank > 0 ? Math.min(100, (100 * observedCost) / bank) : 0}
        />
        <div className="dock-toolbar">
          <span className="dock-meta grow">
            {observedUnits} / {observedCaps.total} units
          </span>
        </div>
        <div className="purchase-dock-chips">
          {observedChips.length > 0 ? (
            observedChips.map((chip) => (
              <Chip
                geometry={geometry}
                key={chip.item.id}
                item={chip.item}
                qty={chip.qty}
                canAdd={false}
                canRemove={false}
                mode="desktop"
                title={`${chip.item.name} · ${chip.totalIpc} IPC`}
              />
            ))
          ) : (
            <p className="muted purchase-dock-hint">No units on order yet.</p>
          )}
        </div>
      </>
    )
  }

  const mode = compact ? 'mobile' : 'desktop'
  const focusChip = chips.find((c) => c.item.id === focusedId) ?? null
  const confirmDisabled =
    busy || totalCost > bank || unitsOrdered > deployCaps.total || seaOrdered > deployCaps.sea

  const confirmButton = (
    <button
      type="button"
      className="purchase-dock-confirm"
      disabled={confirmDisabled}
      onClick={(e) => {
        e.stopPropagation()
        onConfirm()
      }}
    >
      Confirm purchase
    </button>
  )

  if (collapsed) {
    return (
      <>
        <DockProgressBar
          className="purchase-dock-budget"
          leftLabel={`${totalCost} spent`}
          rightLabel={`${bank - totalCost} / ${bank} IPC left`}
          percent={bank > 0 ? Math.min(100, (100 * totalCost) / bank) : 0}
        />
        <div className="dock-toolbar">
          <span className="dock-meta grow">
            {unitsOrdered} / {deployCaps.total} units
          </span>
          {confirmButton}
        </div>
      </>
    )
  }

  return (
    <>
      {compact ? (
        <DockHeader
          title="Production"
          meta={`${remainingIpc} IPC left`}
          onDone={() => onExpandedChange(false)}
        />
      ) : null}
      <DockProgressBar
        className="purchase-dock-budget"
        leftLabel={`${totalCost} spent`}
        rightLabel={`${bank - totalCost} / ${bank} IPC left`}
        percent={bank > 0 ? Math.min(100, (100 * totalCost) / bank) : 0}
      />
      <div className="dock-toolbar">
        <span className="dock-meta grow">
          {unitsOrdered} / {deployCaps.total} units
        </span>
      </div>
      <div className="purchase-dock-categories">
        {PURCHASE_CATEGORIES.map((c) => (
          <button
            key={c.id}
            type="button"
            className={category === c.id ? 'purchase-dock-pill is-active' : 'purchase-dock-pill'}
            disabled={busy}
            onClick={() => {
              setCategory(c.id)
              setFocusedId(null)
            }}
          >
            {c.label}
          </button>
        ))}
      </div>
      <div className="purchase-dock-chips">
        {chips.map(({ item, qty, canAdd }) => (
          <Chip geometry={geometry}
            key={item.id}
            item={item}
            qty={qty}
            canAdd={canAdd}
            busy={busy}
            mode={mode}
            focused={focusedId === item.id}
            onAdjust={mode === 'desktop' ? (delta) => onAdjust(item.id, delta) : undefined}
            onFocus={
              mode === 'mobile'
                ? () => setFocusedId(focusedId === item.id ? null : item.id)
                : undefined
            }
          />
        ))}
      </div>
      {compact ? (
        <DockBreakout geometry={geometry}
          item={focusChip?.item ?? null}
          qty={focusChip?.qty ?? 0}
          canAdd={focusChip?.canAdd ?? false}
          busy={busy}
          onAdjust={(delta) => {
            if (!focusChip) return
            onAdjust(focusChip.item.id, delta)
          }}
        />
      ) : null}
      {confirmButton}
    </>
  )
}
