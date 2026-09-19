import { useEffect, useMemo, useState } from 'react'
import type { GameState, PhaseAction } from '../api/types'
import {
  describeTerritory,
  ruleset,
  structureAbbrev,
  structureCost,
  structureName,
  unitCost,
  unitName,
} from '../board/catalog'
import { mobilizationSites } from '../engine'
import { unitSilhouetteByName } from '../units/silhouettes'
import { PurchaseBreakout } from './PurchaseBreakout'
import { PurchaseChip, type PurchaseChipItem } from './PurchaseChip'
import {
  PURCHASE_CATEGORIES,
  buildPurchaseOrders,
  damagedOwnedStructures,
  deployCapsFromSites,
  maxAffordableCount,
  maxPurchasableCount,
  maxRepairPoints,
  purchaseOrdersCost,
  repairKey,
  seaUnitCount,
  unitCountTotal,
  unitPurchaseCategory,
  type PurchaseCategory,
} from './purchase'
import './PurchaseDock.css'

export type PurchaseDockProps = {
  state: GameState
  busy: boolean
  canAct: boolean
  onPurchase: (action: PhaseAction) => void
  /** Live purchase draft for WebSocket publish (same channel as move drafts). */
  onDraftChange?: (action: PhaseAction | null) => void
  /** Mobile expanded — board taps should collapse the dock. */
  onExpandedChange?: (expanded: boolean) => void
}

const UNIT_COUNT = ruleset.catalogs.units.length
const STRUCTURE_COUNT = ruleset.catalogs.structures.length
const COMPACT_MQ = '(max-width: 900px), (max-height: 560px)'

function emptyUnitCounts(): number[] {
  return Array(UNIT_COUNT).fill(0)
}

function emptyStructureCounts(): number[] {
  return Array(STRUCTURE_COUNT).fill(0)
}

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

function BudgetBar({ spent, bank }: { spent: number; bank: number }) {
  const remaining = bank - spent
  const pct = bank > 0 ? Math.min(100, (100 * spent) / bank) : 0
  return (
    <div className="purchase-dock-budget">
      <div className="purchase-dock-budget-labels">
        <span>{spent} spent</span>
        <span>
          {remaining} / {bank} IPC left
        </span>
      </div>
      <div className="purchase-dock-bar" aria-hidden="true">
        <i style={{ width: `${pct}%` }} />
      </div>
    </div>
  )
}

function chipWide(name: string): boolean {
  return unitSilhouetteByName(name)?.aspect === 2
}

/**
 * Bottom production dock for the Purchase phase: category chips, budget bar,
 * desktop type-5 / mobile type-4 interactions, IPC + deploy (+ sea) hard limits.
 */
export function PurchaseDock({
  state,
  busy,
  canAct,
  onPurchase,
  onDraftChange,
  onExpandedChange,
}: PurchaseDockProps) {
  const compact = useCompactLayout()
  const [expanded, setExpanded] = useState(!compact)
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

  const totalCost = purchaseOrdersCost(unitCounts, structureCounts, repairs)
  const remainingIpc = bank - totalCost

  const draft = useMemo(
    (): PhaseAction => ({
      kind: 'Purchase',
      orders: buildPurchaseOrders(currentPower, unitCounts, structureCounts, repairs),
    }),
    [currentPower, unitCounts, structureCounts, repairs],
  )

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

  const chips: { item: PurchaseChipItem; qty: number; canAdd: boolean }[] = []

  if (category === 'facilities') {
    for (let structureId = 0; structureId < STRUCTURE_COUNT; structureId++) {
      const qty = structureCounts[structureId] ?? 0
      const cost = structureCost(structureId)
      const max = maxAffordableCount(qty, remainingIpc, cost)
      chips.push({
        item: {
          id: `s:${structureId}`,
          name: structureName(structureId),
          costLabel: `${cost} IPC`,
          glyph: structureAbbrev(structureId),
        },
        qty,
        canAdd: qty < max,
      })
    }
    for (const target of repairTargets) {
      const key = repairKey(target.territory, target.structure)
      const qty = repairs[key] ?? 0
      const max = maxRepairPoints(qty, target.damage, remainingIpc)
      const name = `${structureName(target.structure)} — ${describeTerritory(target.territory).name}`
      chips.push({
        item: {
          id: `r:${key}`,
          name,
          costLabel: `1 IPC · max ${target.damage}`,
          glyph: structureAbbrev(target.structure),
        },
        qty,
        canAdd: qty < max,
      })
    }
  } else {
    for (let unitId = 0; unitId < UNIT_COUNT; unitId++) {
      if (unitPurchaseCategory(unitId) !== category) continue
      const qty = unitCounts[unitId] ?? 0
      const cost = unitCost(unitId)
      const name = unitName(unitId)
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
        item: {
          id: `u:${unitId}`,
          name,
          costLabel: `${cost} IPC`,
          wide: chipWide(name),
        },
        qty,
        canAdd: qty < max,
      })
    }
  }

  if (!canAct || !inPurchase) return null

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

  if (compact && !expanded) {
    return (
      <div
        className="purchase-dock purchase-dock-collapsed"
        data-purchase-dock=""
        role="button"
        tabIndex={0}
        title="Tap to open build panel"
        onClick={() => setExpandedNotify(true)}
        onKeyDown={(e) => {
          if (e.key === 'Enter' || e.key === ' ') {
            e.preventDefault()
            setExpandedNotify(true)
          }
        }}
      >
        <BudgetBar spent={totalCost} bank={bank} />
        <div className="purchase-dock-toolbar">
          <span className="purchase-dock-meta grow">
            {unitsOrdered} / {deployCaps.total} units
          </span>
          {confirmButton}
        </div>
      </div>
    )
  }

  return (
    <div className="purchase-dock" data-purchase-dock="">
      {compact ? (
        <div className="purchase-dock-header">
          <strong>Production</strong>
          <span className="purchase-dock-meta">{remainingIpc} IPC left</span>
          <button type="button" className="purchase-dock-done" onClick={() => setExpandedNotify(false)}>
            Done
          </button>
        </div>
      ) : null}
      <BudgetBar spent={totalCost} bank={bank} />
      <div className="purchase-dock-toolbar">
        <span className="purchase-dock-meta grow">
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
          <PurchaseChip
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
        <PurchaseBreakout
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
    </div>
  )
}
