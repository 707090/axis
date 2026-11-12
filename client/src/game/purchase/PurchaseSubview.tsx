import { useEffect, useMemo, useState } from 'react'
import clsx from 'clsx'
import type { GameState, Purchases } from '../api/types'
import { catalogEntryIds } from '../board/gameConfig'
import { mobilizationSites } from '../engine'
import { useGame } from '../GameContext'
import { ChipStepper } from '../ui/ChipStepper'
import {
  Chip,
  chipFromStructure,
  chipFromUnit,
  type ChipItem,
} from '../ui/Chip'
import { DockHeader } from '../ui/DockHeader'
import { DockProgressBar } from '../ui/DockProgressBar'
import {
  INCREASED_FACTORY_PRODUCTION_TECH_ID,
  PURCHASE_CATEGORIES,
  buildPurchaseOrders,
  countsFromPurchaseOrders,
  damagedOwnedStructures,
  deployCapsFromSites,
  maxAffordableCount,
  maxPurchasableCount,
  maxRepairPoints,
  powerOwnsTech,
  purchaseOrdersCost,
  repairKey,
  seaUnitCount,
  unitCountTotal,
  unitPurchaseCategory,
  type PurchaseCategory,
} from './purchase'
import './PurchaseSubview.css'

export type PurchaseSubviewProps = {
  state: GameState
  busy: boolean
  canAct: boolean
  compact: boolean
  collapsed: boolean
  onExpandedChange: (expanded: boolean) => void
  onPurchase: (orders: Purchases) => Promise<boolean>
  /** Local editor emit only (does not run on inbound setDraft). */
  updateDraft?: (orders: Purchases | null) => void
  /** Opponent purchase draft while observing (read-only). */
  observerOrders?: Purchases | null
  /** Inbound hydrate when this seat can act (no emit). */
  setDraft?: { orders: Purchases | null } | null
}

const EMPTY_ORDERS: Purchases = { units: [], structures: [], repairs: {} }

function slotCount(ids: readonly number[]): number {
  return ids.length === 0 ? 0 : Math.max(...ids) + 1
}

/**
 * Dock subview for the Purchase phase: category chips, budget bar, desktop type-5 /
 * mobile type-4 interactions, IPC + deploy (+ sea) hard limits.
 */
export function PurchaseSubview({
  state,
  busy,
  canAct,
  compact,
  collapsed,
  onExpandedChange,
  onPurchase,
  updateDraft,
  observerOrders = null,
  setDraft = null,
}: PurchaseSubviewProps) {
  const { config: gameConfig, queries } = useGame()
  const unitIds = useMemo(() => catalogEntryIds(gameConfig.rules.units ?? {}), [gameConfig])
  const structureIds = useMemo(() => catalogEntryIds(gameConfig.rules.structures ?? {}), [gameConfig])
  const unitSlotCount = slotCount(unitIds)
  const structureSlotCount = slotCount(structureIds)

  const [category, setCategory] = useState<PurchaseCategory>('land')
  const [focusedId, setFocusedId] = useState<string | null>(null)
  const [unitCounts, setUnitCounts] = useState(() => Array(unitSlotCount).fill(0) as number[])
  const [structureCounts, setStructureCounts] = useState(
    () => Array(structureSlotCount).fill(0) as number[],
  )
  const [repairs, setRepairs] = useState<Record<string, number>>({})

  const inPurchase = state.phase.kind === 'Purchase'
  const currentPower = state.current_power
  const bank = state.ipc[String(currentPower)] ?? 0
  const halfPriceRepairs = powerOwnsTech(state, currentPower, INCREASED_FACTORY_PRODUCTION_TECH_ID)
  const repairTargets = damagedOwnedStructures(gameConfig, state)
  const deployCaps = deployCapsFromSites(mobilizationSites(queries, state), repairs)
  const unitsOrdered = unitCountTotal(unitCounts)
  const seaOrdered = seaUnitCount(unitCounts, (unitId) => gameConfig.unitDomain(unitId))
  const remainingTotalSlots = deployCaps.total - unitsOrdered
  const remainingSeaSlots = deployCaps.sea - seaOrdered

  useEffect(() => {
    setUnitCounts(Array(unitSlotCount).fill(0))
    setStructureCounts(Array(structureSlotCount).fill(0))
    setRepairs({})
    setFocusedId(null)
    setCategory('land')
  }, [currentPower, inPurchase, unitSlotCount, structureSlotCount])

  const totalCost = purchaseOrdersCost(gameConfig, unitCounts, structureCounts, repairs, halfPriceRepairs)
  const remainingIpc = bank - totalCost

  const draft = useMemo(
    (): Purchases => buildPurchaseOrders(currentPower, unitCounts, structureCounts, repairs),
    [currentPower, unitCounts, structureCounts, repairs],
  )

  // Multi-client setDraft: apply inbound payload only (no updateDraft / WS emit).
  useEffect(() => {
    if (!canAct || !inPurchase || !setDraft) return
    if (setDraft.orders === null) {
      setUnitCounts(Array(unitSlotCount).fill(0))
      setStructureCounts(Array(structureSlotCount).fill(0))
      setRepairs({})
      return
    }
    const next = countsFromPurchaseOrders(setDraft.orders, unitSlotCount, structureSlotCount)
    setUnitCounts(next.unitCounts)
    setStructureCounts(next.structureCounts)
    setRepairs(next.repairs)
  }, [canAct, inPurchase, setDraft, unitSlotCount, structureSlotCount])

  function emitDraft(
    nextUnits: number[],
    nextStructures: number[],
    nextRepairs: Record<string, number>,
  ) {
    if (!canAct || !inPurchase || !updateDraft) return
    updateDraft(buildPurchaseOrders(currentPower, nextUnits, nextStructures, nextRepairs))
  }

  function adjustUnit(unitId: number, delta: number) {
    const current = unitCounts[unitId] ?? 0
    const cost = gameConfig.unitCost(unitId)
    const isSea = unitPurchaseCategory(gameConfig, unitId) === 'sea'
    const spent = purchaseOrdersCost(gameConfig, unitCounts, structureCounts, repairs, halfPriceRepairs)
    const remIpc = bank - spent
    const caps = deployCapsFromSites(mobilizationSites(queries, state), repairs)
    const totalSlots = caps.total - unitCountTotal(unitCounts)
    const seaSlots = caps.sea - seaUnitCount(unitCounts, (id) => gameConfig.unitDomain(id))
    const max = maxPurchasableCount(current, remIpc, cost, totalSlots, seaSlots, isSea)
    const nextCount = Math.max(0, Math.min(max, current + delta))
    if (nextCount === current) return
    const next = unitCounts.slice()
    next[unitId] = nextCount
    setUnitCounts(next)
    emitDraft(next, structureCounts, repairs)
  }

  function adjustStructure(structureId: number, delta: number) {
    const current = structureCounts[structureId] ?? 0
    const cost = gameConfig.structureCost(structureId)
    const spent = purchaseOrdersCost(gameConfig, unitCounts, structureCounts, repairs, halfPriceRepairs)
    const remIpc = bank - spent
    const max = maxAffordableCount(current, remIpc, cost)
    const nextCount = Math.max(0, Math.min(max, current + delta))
    if (nextCount === current) return
    const next = structureCounts.slice()
    next[structureId] = nextCount
    setStructureCounts(next)
    emitDraft(unitCounts, next, repairs)
  }

  function adjustRepair(key: string, damage: number, delta: number) {
    const current = repairs[key] ?? 0
    const spent = purchaseOrdersCost(gameConfig, unitCounts, structureCounts, repairs, halfPriceRepairs)
    const remIpc = bank - spent
    const max = maxRepairPoints(current, damage, remIpc, halfPriceRepairs)
    const nextCount = Math.max(0, Math.min(max, current + delta))
    if (nextCount === current) return
    const next = { ...repairs, [key]: nextCount }
    setRepairs(next)
    emitDraft(unitCounts, structureCounts, next)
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

  async function onConfirm() {
    if (!canAct || totalCost > bank) return
    if (unitsOrdered > deployCaps.total) return
    if (seaOrdered > deployCaps.sea) return
    if (!(await onPurchase(draft))) return
    setUnitCounts(Array(unitSlotCount).fill(0))
    setStructureCounts(Array(structureSlotCount).fill(0))
    setRepairs({})
    setFocusedId(null)
  }

  const chips: { item: ChipItem; qty: number; canAdd: boolean }[] = []

  if (category === 'facilities') {
    for (const structureId of structureIds) {
      const qty = structureCounts[structureId] ?? 0
      const cost = gameConfig.structureCost(structureId)
      const max = maxAffordableCount(qty, remainingIpc, cost)
      chips.push({
        item: chipFromStructure(gameConfig, structureId, {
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
      const max = maxRepairPoints(qty, target.damage, remainingIpc, halfPriceRepairs)
      chips.push({
        item: chipFromStructure(gameConfig, target.structure, {
          id: `r:${key}`,
          name: `${gameConfig.structureName(target.structure)} — ${gameConfig.describeTerritory(target.territory).name}`,
          costLabel: halfPriceRepairs
            ? `2 dmg / 1 IPC · max ${target.damage}`
            : `1 IPC · max ${target.damage}`,
        }),
        qty,
        canAdd: qty < max,
      })
    }
  } else {
    for (const unitId of unitIds) {
      if (unitPurchaseCategory(gameConfig, unitId) !== category) continue
      const qty = unitCounts[unitId] ?? 0
      const cost = gameConfig.unitCost(unitId)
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
        item: chipFromUnit(gameConfig, unitId, {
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
    const observed = countsFromPurchaseOrders(orders, unitSlotCount, structureSlotCount)
    const observedCost = purchaseOrdersCost(
      gameConfig,
      observed.unitCounts,
      observed.structureCounts,
      observed.repairs,
      halfPriceRepairs,
    )
    const observedUnits = unitCountTotal(observed.unitCounts)
    const observedCaps = deployCapsFromSites(mobilizationSites(queries, state), observed.repairs)
    const observedChips: { item: ChipItem; qty: number; totalIpc: number }[] = []
    for (const stack of orders.units) {
      if (stack.count <= 0) continue
      const totalIpc = stack.count * gameConfig.unitCost(stack.unit)
      observedChips.push({
        item: chipFromUnit(gameConfig, stack.unit, {
          id: `u-${stack.unit}`,
          costLabel: `${totalIpc} IPC`,
        }),
        qty: stack.count,
        totalIpc,
      })
    }
    for (const order of orders.structures) {
      if (order.count <= 0) continue
      const totalIpc = order.count * gameConfig.structureCost(order.structure)
      observedChips.push({
        item: chipFromStructure(gameConfig, order.structure, {
          id: `s-${order.structure}`,
          costLabel: `${totalIpc} IPC`,
        }),
        qty: order.count,
        totalIpc,
      })
    }
    for (const [key, points] of Object.entries(observed.repairs)) {
      if (points <= 0) continue
      const [territoryRaw, structureRaw] = key.split(':')
      const territory = Number(territoryRaw)
      const structureId = Number(structureRaw)
      if (!Number.isFinite(territory) || !Number.isFinite(structureId)) continue
      observedChips.push({
        item: chipFromStructure(gameConfig, structureId, {
          id: `r-${key}`,
          name: `${gameConfig.structureName(structureId)} — ${gameConfig.describeTerritory(territory).name}`,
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
            onCollapse={() => onExpandedChange(false)}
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
        void onConfirm()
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
          onCollapse={() => onExpandedChange(false)}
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
            className={clsx('purchase-dock-pill', { 'is-active': category === c.id })}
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
          <Chip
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
        <ChipStepper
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
