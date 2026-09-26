import { useEffect, useMemo, useState } from 'react'
import type { GameState, PhaseAction, TerritoryId, UnitStack } from '../api/types'
import {
  describeTerritory,
  stackCount,
  unitAbbrev,
  unitIsBomberEscort,
  unitName,
} from '../board/catalog'
import { actingPower, pendingBattles } from '../engine'
import { formatTurnPhase } from '../turnPhase'
import { unitSilhouetteByName } from '../units/silhouettes'
import { DockBreakout } from '../ui/DockBreakout'
import { DockChip, type DockChipItem } from '../ui/DockChip'
import { DockHeader } from '../ui/DockHeader'
import './CommitInterceptorsSubview.css'

export type CommitInterceptorsSubviewProps = {
  state: GameState
  busy: boolean
  canAct: boolean
  compact: boolean
  collapsed: boolean
  onExpandedChange: (expanded: boolean) => void
  onAction: (action: PhaseAction) => void | Promise<void>
}

type EligibleRow = {
  key: string
  territory: TerritoryId
  stack: UnitStack
  max: number
}

function chipWide(name: string): boolean {
  return unitSilhouetteByName(name)?.aspect === 2
}

/**
 * Defender dock: commit BomberEscort fighters on pending SBR territories into airspace.
 * Empty commit (all zeros) is allowed and advances this power's turn in the phase.
 */
export function CommitInterceptorsSubview({
  state,
  busy,
  canAct,
  compact,
  collapsed,
  onExpandedChange,
  onAction,
}: CommitInterceptorsSubviewProps) {
  const actor = actingPower(state)
  const chipMode = compact ? 'mobile' : 'desktop'
  const eligible = useMemo(() => {
    const rows: EligibleRow[] = []
    const pendingSbr = new Set(
      pendingBattles(state)
        .filter((battle) => battle.kind === 'StrategicBombing')
        .map((battle) => battle.territory),
    )
    for (const territory of pendingSbr) {
      const stacks = state.board.default[String(territory)] ?? []
      for (const stack of stacks) {
        if (stack.power !== actor) continue
        if (!unitIsBomberEscort(stack.unit)) continue
        const max = stackCount(stack)
        if (max < 1) continue
        rows.push({
          key: `${territory}:${stack.unit}:${stack.moved ? 1 : 0}`,
          territory,
          stack,
          max,
        })
      }
    }
    return rows
  }, [state, actor])

  const eligibleKeys = eligible.map((row) => row.key).join('|')
  const [counts, setCounts] = useState<Record<string, number>>({})
  const [focusedId, setFocusedId] = useState<string | null>(null)

  useEffect(() => {
    setCounts({})
    setFocusedId(null)
  }, [state.phase, actor, eligibleKeys])

  const selectedTotal = Object.values(counts).reduce((sum, count) => sum + count, 0)
  const availableTotal = eligible.reduce((sum, row) => sum + row.max, 0)
  const title = 'Commit Interceptors'
  const phaseLabel = formatTurnPhase(state.phase)
  const controlsLocked = busy || !canAct

  function adjust(key: string, delta: number, max: number) {
    if (!canAct || busy) return
    setCounts((prev) => {
      const next = Math.max(0, Math.min(max, (prev[key] ?? 0) + delta))
      return { ...prev, [key]: next }
    })
  }

  async function confirm() {
    if (!canAct || busy) return
    const commit: Record<string, UnitStack[]> = {}
    for (const row of eligible) {
      const count = counts[row.key] ?? 0
      if (count < 1) continue
      const list = commit[String(row.territory)] ?? []
      list.push({ ...row.stack, count })
      commit[String(row.territory)] = list
    }
    await onAction({ kind: 'CommitInterceptors', CommitInterceptors: commit })
  }

  const chips = eligible.map((row) => {
    const name = unitName(row.stack.unit)
    const territoryName = describeTerritory(row.territory).name
    const item: DockChipItem = {
      id: row.key,
      name: `${territoryName} · ${name}`,
      costLabel: unitAbbrev(row.stack.unit),
      wide: chipWide(name),
      iconName: name,
    }
    const qty = counts[row.key] ?? 0
    return {
      row,
      item,
      qty,
      canAdd: qty < row.max,
      canRemove: qty > 0,
    }
  })

  const focusChip = chips.find(({ item }) => item.id === focusedId) ?? null
  const noneSelected = selectedTotal === 0

  const confirmButton = (
    <button
      type="button"
      className="commit-interceptors-confirm"
      disabled={busy || !canAct}
      onClick={(e) => {
        e.stopPropagation()
        void confirm()
      }}
    >
      {noneSelected ? 'Commit none' : `Commit ${selectedTotal}`}
    </button>
  )

  if (collapsed) {
    return (
      <div className="dock-toolbar">
        <span className="dock-meta grow">
          {selectedTotal} / {availableTotal} fighters
        </span>
        {confirmButton}
      </div>
    )
  }

  return (
    <>
      {compact ? (
        <DockHeader title={title} meta={phaseLabel} onDone={() => onExpandedChange(false)} />
      ) : (
        <div className="dock-toolbar">
          <strong className="dock-title">{title}</strong>
          <span className="dock-meta grow">{phaseLabel}</span>
        </div>
      )}

      {!canAct ? <p className="muted">It&apos;s not your turn — viewing only.</p> : null}

      <p className="commit-interceptors-context">
        Commit fighters to intercept strategic bombers (optional). Leave all at 0 to skip.
      </p>

      {chips.length === 0 ? (
        <p className="commit-interceptors-empty">No eligible fighters on raided territories.</p>
      ) : (
        <>
          <div className="commit-interceptors-list">
            {chips.map(({ row, item, qty, canAdd, canRemove }) => (
              <DockChip
                key={item.id}
                item={item}
                qty={qty}
                canAdd={canAdd}
                canRemove={canRemove}
                enabled={canAct}
                busy={controlsLocked}
                mode={chipMode}
                focused={focusedId === item.id}
                onAdjust={chipMode === 'desktop' ? (delta) => adjust(row.key, delta, row.max) : undefined}
                onFocus={
                  chipMode === 'mobile'
                    ? () => setFocusedId(focusedId === item.id ? null : item.id)
                    : undefined
                }
              />
            ))}
          </div>
          {compact ? (
            <DockBreakout
              item={focusChip?.item ?? null}
              title={focusChip?.item.name}
              qty={focusChip?.qty ?? 0}
              canAdd={focusChip?.canAdd ?? false}
              canRemove={focusChip?.canRemove ?? false}
              busy={controlsLocked}
              onAdjust={(delta) => {
                if (!focusChip) return
                adjust(focusChip.row.key, delta, focusChip.row.max)
              }}
            />
          ) : null}
        </>
      )}

      {confirmButton}
    </>
  )
}
