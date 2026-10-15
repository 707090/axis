import { useEffect, useMemo, useState } from 'react'
import clsx from 'clsx'
import type { AttackOrder, GameState, PhaseAction, TerritoryId } from '../api/types'
import type { GameConfig } from '../board/gameConfig'
import { casualtySelection, legalRetreatDestinations } from '../engine'
import { useGame } from '../GameContext'
import { isCombatAttackerDecisionPhase } from '../turnPhase'
import { ChipStepper } from '../ui/ChipStepper'
import { Chip, chipFromUnit } from '../ui/Chip'
import { DockHeader } from '../ui/DockHeader'
import { DockProgressBar } from '../ui/DockProgressBar'
import { BattleReadoutView } from './BattleReadoutView'
import {
  applyDecisionOrderKind,
  applyDecisionRetreatDest,
  applyDecisionTerritoryClick,
  buildCasualtyAction,
  buildCasualtyStacks,
  casualtyPhaseLabel,
  casualtyStacksFromAction,
  chosenDecisionOrder,
  countsFromCasualtyStacks,
  decisionFromAction,
  decisionOrderReady,
  eligibleCasualtyStacks,
  lastCasualtyBlockedTooltip,
  maxCountsForEligible,
  nonLastCasualtyFullyAssigned,
  pressOrder,
  requiredAssignableCasualties,
  RETREAT_IN_PLACE,
  sanitizeLastCasualtyCounts,
  type DecisionOrderKind,
  type EligibleCasualtyStack,
  type RetreatDestination,
} from './casualties'
import './CombatCasualtiesSubview.css'

export type CombatCasualtiesSubviewProps = {
  state: GameState
  busy: boolean
  /** False when the UI perspective is not the seat entitled to act. */
  canAct: boolean
  compact: boolean
  collapsed: boolean
  onExpandedChange: (expanded: boolean) => void
  onAction: (action: PhaseAction) => Promise<boolean>
  /** Local editor emit only (does not run on inbound setDraft). */
  updateDraft?: (action: PhaseAction | null) => void
  /** Inbound hydrate when this seat can act (no emit). */
  setDraft?: { action: PhaseAction | null } | null
  /** Parent-driven territory click during the press/retreat decision. */
  boardClickTerritoryId?: TerritoryId | null
  onBoardClickHandled?: () => void
}

function emptyCounts(keys: string[]): Record<string, number> {
  return Object.fromEntries(keys.map((key) => [key, 0]))
}

function chipCostLabel(gameConfig: GameConfig, stack: EligibleCasualtyStack): string {
  const abbr = gameConfig.unitAbbrev(stack.unit)
  const parts = [abbr]
  if (stack.abilities.sustain_damage === true) parts.push('dmg')
  else if (stack.abilities.sustain_damage === false) parts.push('2hit')
  if (stack.abilities.fuel !== undefined && stack.abilities.fuel !== null) {
    parts.push(`f${stack.abilities.fuel}`)
  }
  return parts.length === 1 ? abbr : parts.join(' · ')
}

function maxForStack(
  stack: EligibleCasualtyStack,
  currentCount: number,
  remaining: number,
  mustTakeAll: boolean,
): number {
  if (mustTakeAll) return stack.max
  return Math.min(stack.max, currentCount + Math.max(0, remaining))
}

/** Combat-family dock subview for casualty assignment (AAA/bombard/first-strike/regular) and the press/retreat decision. */
export function CombatCasualtiesSubview({
  state,
  busy,
  canAct,
  compact,
  collapsed,
  onExpandedChange,
  onAction,
  updateDraft,
  setDraft = null,
  boardClickTerritoryId,
  onBoardClickHandled,
}: CombatCasualtiesSubviewProps) {
  const { config: gameConfig, queries } = useGame()
  const isDecision = isCombatAttackerDecisionPhase(state.phase)
  const selection = useMemo(() => casualtySelection(queries, state), [queries, state])
  const required = selection.required ?? null
  const battleTerritoryId = state.active_battle?.territory

  // Stable across setCombatDraft re-renders; a fresh array each render looped the draft effect.
  const eligible = useMemo(
    () => (required ? eligibleCasualtyStacks(selection.eligible) : []),
    [required, selection.eligible],
  )
  const isLastCasualty = (unit: EligibleCasualtyStack['unit']) =>
    gameConfig.unitHasAbility(unit, 'LastCasualty')
  const eligibleKeys = eligible.map((stack) => stack.key).join('|')
  const hitTotal = required?.total ?? 0
  const assignTotal = requiredAssignableCasualties(hitTotal, eligible)
  const overkill = hitTotal > assignTotal
  const mustTakeAll = overkill && assignTotal > 0

  const retreatDestinations = useMemo(
    () => (isDecision ? legalRetreatDestinations(queries, state) : []),
    [isDecision, queries, state],
  )
  const retreatDestKey = retreatDestinations.map(String).join('|')

  const [counts, setCounts] = useState<Record<string, number>>(() => {
    if (mustTakeAll) return maxCountsForEligible(eligible)
    if (assignTotal === 0) return {}
    return emptyCounts(eligible.map((stack) => stack.key))
  })
  const [focusedId, setFocusedId] = useState<string | null>(null)
  const [orderKind, setOrderKind] = useState<DecisionOrderKind>('Press')
  const [retreatTerritory, setRetreatTerritory] = useState<RetreatDestination | null>(null)
  const lastCasualtyUnlocked = nonLastCasualtyFullyAssigned(eligible, counts, isLastCasualty)

  useEffect(() => {
    if (mustTakeAll) {
      setCounts(maxCountsForEligible(eligible))
      return
    }
    if (assignTotal === 0) {
      setCounts({})
      return
    }
    setCounts(emptyCounts(eligibleKeys.split('|').filter(Boolean)))
    setFocusedId(null)
  }, [state.phase, battleTerritoryId, eligibleKeys, mustTakeAll, assignTotal, eligible])

  useEffect(() => {
    setOrderKind('Press')
    setRetreatTerritory(null)
  }, [state.phase, battleTerritoryId, retreatDestKey])

  // Multi-client setDraft: apply inbound payload only (no updateDraft / WS emit).
  useEffect(() => {
    if (!canAct || !setDraft) return
    if (setDraft.action === null) {
      if (isDecision) {
        setOrderKind('Press')
        setRetreatTerritory(null)
      } else if (mustTakeAll) {
        setCounts(maxCountsForEligible(eligible))
      } else if (assignTotal === 0) {
        setCounts({})
      } else {
        setCounts(emptyCounts(eligible.map((stack) => stack.key)))
      }
      return
    }
    if (isDecision) {
      const decision = decisionFromAction(setDraft.action)
      if (!decision) return
      setOrderKind(decision.orderKind)
      setRetreatTerritory(decision.retreatTerritory)
      return
    }
    const stacks = casualtyStacksFromAction(setDraft.action)
    if (!stacks) return
    setCounts(
      sanitizeLastCasualtyCounts(
        eligible,
        countsFromCasualtyStacks(eligible, stacks),
        (unit) => gameConfig.unitHasAbility(unit, 'LastCasualty'),
      ),
    )
  }, [
    canAct,
    setDraft,
    isDecision,
    mustTakeAll,
    assignTotal,
    eligible,
    gameConfig,
  ])

  useEffect(() => {
    if (boardClickTerritoryId === null || boardClickTerritoryId === undefined) return
    if (!isDecision || !canAct || battleTerritoryId === undefined) {
      onBoardClickHandled?.()
      return
    }
    const next = applyDecisionTerritoryClick(
      boardClickTerritoryId,
      battleTerritoryId,
      retreatDestinations,
    )
    if (next) {
      setOrderKind(next.orderKind)
      setRetreatTerritory(next.retreatTerritory)
      if (updateDraft) {
        updateDraft(
          buildCasualtyAction(
            state.phase,
            {},
            chosenDecisionOrder(next.orderKind, next.retreatTerritory),
          ),
        )
      }
    }
    onBoardClickHandled?.()
  }, [
    boardClickTerritoryId,
    isDecision,
    canAct,
    battleTerritoryId,
    retreatDestinations,
    onBoardClickHandled,
    updateDraft,
    state.phase,
  ])

  const selectedTotal = Object.values(counts).reduce((sum, count) => sum + count, 0)
  const remaining = assignTotal - selectedTotal
  const wastedHits = hitTotal - assignTotal

  const chosenOrder = useMemo((): AttackOrder => {
    return chosenDecisionOrder(orderKind, retreatTerritory)
  }, [orderKind, retreatTerritory])

  const draftAction = useMemo((): PhaseAction | null => {
    if (isDecision) {
      return buildCasualtyAction(state.phase, {}, chosenOrder)
    }
    if (!required) return null
    return buildCasualtyAction(state.phase, buildCasualtyStacks(eligible, counts), pressOrder())
  }, [isDecision, state.phase, required, eligible, counts, chosenOrder])

  function emitCasualtyDraft(
    nextCounts: Record<string, number>,
    nextOrderKind: DecisionOrderKind,
    nextRetreat: RetreatDestination | null,
  ) {
    if (!canAct || !updateDraft || !state.active_battle) return
    if (isDecision) {
      updateDraft(
        buildCasualtyAction(
          state.phase,
          {},
          chosenDecisionOrder(nextOrderKind, nextRetreat),
        ),
      )
      return
    }
    if (!required) {
      updateDraft(null)
      return
    }
    updateDraft(
      buildCasualtyAction(
        state.phase,
        buildCasualtyStacks(eligible, nextCounts),
        pressOrder(),
      ),
    )
  }

  if (!state.active_battle) {
    return null
  }
  if (!isDecision && !required) {
    return null
  }

  const casualtiesReady = isDecision || selectedTotal === assignTotal
  const orderReady =
    !isDecision || decisionOrderReady(orderKind, retreatTerritory, retreatDestinations)
  const canSubmit = canAct && casualtiesReady && orderReady
  const battleTerritory = gameConfig.describeTerritory(state.active_battle.territory).name
  const sideLabel = required?.side === 'Attacker' || isDecision ? 'attacker' : 'defender'
  const title = isDecision ? 'Combat decision' : 'Casualties'
  const phaseLabel = casualtyPhaseLabel(state.phase)
  const chipMode = compact ? 'mobile' : 'desktop'
  const controlsLocked = busy || !canAct || mustTakeAll
  const decisionLocked = busy || !canAct

  const chips = eligible.map((stack) => {
    const qty = counts[stack.key] ?? 0
    const lastCasualty = isLastCasualty(stack.unit)
    const lastCasualtyBlocked = lastCasualty && !lastCasualtyUnlocked && !mustTakeAll
    const maxAllowed = maxForStack(stack, qty, remaining, mustTakeAll)
    const item = chipFromUnit(gameConfig, stack.unit, {
      id: stack.key,
      costLabel: chipCostLabel(gameConfig, stack),
    })
    const availableTitle = `${gameConfig.powerName(stack.power)} · ${stack.shipCount} available`
    return {
      item,
      qty,
      canAdd: !lastCasualtyBlocked && qty < maxAllowed,
      canRemove: qty > 0 && !mustTakeAll,
      enabled: canAct && !mustTakeAll && !lastCasualtyBlocked,
      title: lastCasualtyBlocked
        ? lastCasualtyBlockedTooltip(gameConfig.unitName(stack.unit))
        : availableTitle,
    }
  })

  const focusChip = chips.find((c) => c.item.id === focusedId) ?? null

  function adjust(key: string, delta: number) {
    if (!canAct || busy || mustTakeAll) return
    const stack = eligible.find((row) => row.key === key)
    if (!stack) return
    if (
      delta > 0 &&
      isLastCasualty(stack.unit) &&
      !nonLastCasualtyFullyAssigned(eligible, counts, isLastCasualty)
    ) {
      return
    }
    const current = counts[key] ?? 0
    const assigned = Object.values(counts).reduce((sum, count) => sum + count, 0)
    const rem = assignTotal - assigned
    const maxAllowed = maxForStack(stack, current, rem, mustTakeAll)
    const nextCount = Math.max(0, Math.min(maxAllowed, current + delta))
    if (nextCount === current) return
    const next = sanitizeLastCasualtyCounts(
      eligible,
      { ...counts, [key]: nextCount },
      isLastCasualty,
    )
    setCounts(next)
    emitCasualtyDraft(next, orderKind, retreatTerritory)
  }

  async function onConfirm() {
    if (!canSubmit || !draftAction) return
    await onAction(draftAction)
  }

  function onSelectOrder(kind: DecisionOrderKind) {
    if (decisionLocked) return
    const next = applyDecisionOrderKind(kind, retreatTerritory, retreatDestinations)
    setOrderKind(next.orderKind)
    setRetreatTerritory(next.retreatTerritory)
    emitCasualtyDraft(counts, next.orderKind, next.retreatTerritory)
  }

  function onSelectRetreatDest(territory: RetreatDestination) {
    if (decisionLocked) return
    const next = applyDecisionRetreatDest(territory, retreatDestinations)
    if (!next) return
    setOrderKind(next.orderKind)
    setRetreatTerritory(next.retreatTerritory)
    emitCasualtyDraft(counts, next.orderKind, next.retreatTerritory)
  }

  const progressLeft = `${selectedTotal} / ${assignTotal} hits`
  const progressRight =
    wastedHits > 0
      ? `${wastedHits} wasted`
      : remaining > 0
        ? `${remaining} left`
        : assignTotal > 0
          ? 'Ready'
          : ''
  const progressPercent =
    assignTotal > 0 ? Math.min(100, (100 * selectedTotal) / assignTotal) : hitTotal > 0 ? 100 : 0

  const confirmLabel = isDecision
    ? orderKind === 'Retreat'
      ? 'Confirm retreat'
      : 'Confirm and press'
    : assignTotal === 0
      ? 'Continue'
      : remaining > 0
        ? `Assign ${remaining} more`
        : 'Confirm casualties'

  const confirmButton = (
    <button
      type="button"
      className="casualty-confirm"
      disabled={busy || !canSubmit}
      onClick={(e) => {
        e.stopPropagation()
        void onConfirm()
      }}
    >
      {confirmLabel}
    </button>
  )

  const progressBar =
    !isDecision && (assignTotal > 0 || hitTotal > 0) ? (
      <DockProgressBar
        className="casualty-dock-progress"
        leftLabel={progressLeft}
        rightLabel={progressRight}
        percent={progressPercent}
      />
    ) : null

  const decisionControls = isDecision ? (
    <div className="casualty-decision">
      <p className="casualty-context muted">
        Press the attack in <strong>{battleTerritory}</strong>, or retreat (board or chips below).
      </p>
      <div className="casualty-decision-pills" role="group" aria-label="Attack order">
        <button
          type="button"
          className={clsx('casualty-decision-pill', { 'is-active': orderKind === 'Press' })}
          disabled={decisionLocked}
          onClick={() => onSelectOrder('Press')}
        >
          Press the attack
        </button>
        <button
          type="button"
          className={clsx('casualty-decision-pill', { 'is-active': orderKind === 'Retreat' })}
          disabled={decisionLocked || retreatDestinations.length === 0}
          onClick={() => onSelectOrder('Retreat')}
        >
          Retreat
        </button>
      </div>
      {retreatDestinations.length === 0 ? (
        <p className="muted casualty-retreat-hint">
          No valid retreat destinations (beach-only attackers stay in place).
        </p>
      ) : (
        <div className="casualty-decision-dests" role="group" aria-label="Retreat destinations">
          {retreatDestinations.map((territory) => {
            const selected = orderKind === 'Retreat' && territory === retreatTerritory
            return (
              <button
                key={territory === RETREAT_IN_PLACE ? RETREAT_IN_PLACE : territory}
                type="button"
                className={clsx('casualty-decision-pill', { 'is-active': selected })}
                disabled={decisionLocked}
                onClick={() => onSelectRetreatDest(territory)}
              >
                {territory === RETREAT_IN_PLACE
                  ? 'In place (air)'
                  : gameConfig.describeTerritory(territory).name}
              </button>
            )
          })}
        </div>
      )}
    </div>
  ) : null

  if (collapsed) {
    const collapsedSummary = isDecision
      ? orderKind === 'Retreat' && typeof retreatTerritory === 'number'
        ? `Retreat → ${gameConfig.describeTerritory(retreatTerritory).name}`
        : orderKind === 'Retreat' && retreatTerritory === RETREAT_IN_PLACE
          ? 'Retreat in place (air)'
          : orderKind === 'Retreat'
            ? 'Retreat (pick dest)'
            : 'Press or retreat'
      : assignTotal > 0
        ? `${selectedTotal} / ${assignTotal} hits`
        : hitTotal > 0
          ? 'No eligible units'
          : 'No casualties'

    return (
      <>
        {progressBar}
        <div className="dock-toolbar">
          <span className="dock-meta grow">{collapsedSummary}</span>
          {confirmButton}
        </div>
      </>
    )
  }

  return (
    <>
      {compact ? (
        <DockHeader title={title} meta={phaseLabel} onCollapse={() => onExpandedChange(false)} />
      ) : (
        <div className="dock-toolbar">
          <strong className="dock-title">{title}</strong>
          <span className="dock-meta grow">{phaseLabel}</span>
        </div>
      )}

      {decisionControls}

      <BattleReadoutView state={state} />

      {!canAct ? <p className="muted">It&apos;s not your turn — viewing only.</p> : null}

      {!isDecision && assignTotal === 0 && hitTotal === 0 ? (
        <p className="muted">No casualties to assign.</p>
      ) : !isDecision ? (
        <p className="casualty-context">
          {assignTotal === 0 && hitTotal > 0 ? (
            <>
              No eligible {sideLabel} units remain in <strong>{battleTerritory}</strong> to take{' '}
              {hitTotal === 1 ? 'the hit' : `${hitTotal} hits`}; excess hits are wasted.
            </>
          ) : overkill ? (
            <>
              Assign all <strong>{assignTotal}</strong> remaining {sideLabel}{' '}
              {assignTotal === 1 ? 'unit' : 'units'} in <strong>{battleTerritory}</strong> (
              {wastedHits} excess {wastedHits === 1 ? 'hit' : 'hits'} wasted).
            </>
          ) : assignTotal > 0 ? (
            <>
              Assign <strong>{assignTotal}</strong> {assignTotal === 1 ? 'hit' : 'hits'} to{' '}
              {sideLabel} units in <strong>{battleTerritory}</strong>.
            </>
          ) : null}
        </p>
      ) : null}

      {progressBar}

      {!isDecision && assignTotal === 0 ? (
        hitTotal > 0 ? <p className="muted">Nothing left to remove.</p> : null
      ) : !isDecision && chips.length > 0 ? (
        <>
          <div className="casualty-dock-chips">
            {chips.map(({ item, qty, canAdd, canRemove, enabled, title }) => (
              <Chip
                key={item.id}
                item={item}
                qty={qty}
                canAdd={canAdd}
                canRemove={canRemove}
                enabled={enabled}
                busy={controlsLocked}
                mode={chipMode}
                focused={focusedId === item.id}
                title={title}
                onAdjust={chipMode === 'desktop' ? (delta) => adjust(item.id, delta) : undefined}
                onFocus={
                  chipMode === 'mobile'
                    ? () => setFocusedId(focusedId === item.id ? null : item.id)
                    : undefined
                }
              />
            ))}
          </div>
          {compact ? (
            <ChipStepper
              item={focusChip?.item ?? null}
              title={
                focusChip
                  ? focusChip.enabled
                    ? `${focusChip.item.name} · ${focusChip.title}`
                    : focusChip.title
                  : undefined
              }
              qty={focusChip?.qty ?? 0}
              canAdd={focusChip?.canAdd ?? false}
              canRemove={focusChip?.canRemove ?? false}
              busy={controlsLocked}
              onAdjust={(delta) => {
                if (!focusChip) return
                adjust(focusChip.item.id, delta)
              }}
            />
          ) : null}
        </>
      ) : null}

      {confirmButton}
    </>
  )
}
