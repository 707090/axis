import { useEffect, useMemo, useState } from 'react'
import type { BattleKind, GameState, PendingBattle, PhaseAction, PowerId, TerritoryId, TurnPhase } from '../api/types'
import { describeTerritory, POWER_COLORS, powerName } from '../board/catalog'
import { combatDice, combatRollPreview, pendingBattles, resolvableBattles } from '../engine'
import { isCombatFamilyPhase } from './combatHighlights'
import {
  buildBattleReadout,
  type BattleReadout,
  type ReadoutCell,
  type ReadoutChip,
} from './battleReadout'
import { unitSilhouetteByName } from '../units/silhouettes'
import { useCompactLayout } from '../ui/useMediaQuery'
import '../ui/DockChip.css'
import './CombatDock.css'

export type CombatDockProps = {
  state: GameState
  selectedTerritoryId: TerritoryId | null
  busy: boolean
  canAct: boolean
  onResolveCombat: (action: PhaseAction) => void | Promise<void>
  onExpandedChange?: (expanded: boolean) => void
}

function battleKindLabel(kind: BattleKind, trivial?: boolean): string {
  if (trivial) {
    switch (kind) {
      case 'Amphibious':
        return 'Amphibious takeover'
      case 'Regular':
        return 'Takeover / sink'
      case 'StrategicBombing':
        return 'Strategic bombing'
    }
  }
  switch (kind) {
    case 'StrategicBombing':
      return 'Strategic bombing'
    case 'Amphibious':
      return 'Amphibious assault'
    case 'Regular':
      return 'Land battle'
  }
}

function combatPhaseTitle(phase: TurnPhase): string {
  switch (phase) {
    case 'CombatSelectBattle':
      return 'Select battle'
    case 'CombatSelectBombardment':
      return 'Shore bombardment'
    case 'CombatBombardCasualties':
      return 'Bombard casualties'
    case 'CombatAaaCasualties':
      return 'AAA casualties'
    case 'CombatAttackerSubmerge':
      return 'Attacker submerge'
    case 'CombatDefenderSubmerge':
      return 'Defender submerge'
    case 'CombatDefenderFirstStrikeCasualties':
      return 'Defender first strike'
    case 'CombatAttackerFirstStrikeCasualties':
      return 'Attacker first strike'
    case 'CombatDefenderCasualties':
      return 'Defender casualties'
    case 'CombatAttackerCasualties':
      return 'Attacker casualties'
    case 'CombatAttackerDecision':
      return 'Press or retreat'
    default:
      return 'Combat'
  }
}

function battleKey(battle: PendingBattle): string {
  return `${battle.territory}:${battle.kind}`
}

function PowerHeader({ powers }: { powers: readonly PowerId[] }) {
  return (
    <div className="combat-dock-readout-powers">
      {powers.map((power) => (
        <span key={power} className="combat-dock-readout-power">
          <span className="combat-dock-readout-swatch" style={{ background: POWER_COLORS[power] ?? '#888888' }} />
          {powerName(power)}
        </span>
      ))}
    </div>
  )
}

function ReadoutChipView({ chip }: { chip: ReadoutChip }) {
  const silhouette = chip.glyph || chip.unit === null ? null : unitSilhouetteByName(chip.name)
  return (
    <div className="dock-chip is-active combat-dock-readout-chip" title={`${chip.name} ×${chip.count}`}>
      {chip.glyph ? (
        <span className="dock-chip-glyph" aria-hidden="true">
          {chip.glyph}
        </span>
      ) : silhouette ? (
        <span
          className={silhouette.aspect === 2 ? 'dock-chip-icon dock-chip-icon-wide' : 'dock-chip-icon'}
          aria-hidden="true"
          dangerouslySetInnerHTML={{ __html: silhouette.svg }}
        />
      ) : (
        <span className="dock-chip-glyph" aria-hidden="true">
          {chip.name.slice(0, 3)}
        </span>
      )}
      <span className="dock-chip-qty">{chip.count}</span>
    </div>
  )
}

function ReadoutCellView({ keyLabel, cell }: { keyLabel: string; cell: ReadoutCell }) {
  return (
    <div className="combat-dock-readout-cell">
      <span className="combat-dock-readout-key">{keyLabel}</span>
      <div className="combat-dock-readout-units">
        {cell.chips.map((chip) => (
          <ReadoutChipView key={chip.key} chip={chip} />
        ))}
        {cell.dice.map((die, index) => (
          <span
            key={`die-${index}`}
            className={['combat-dock-die', die.hit === true ? 'is-hit' : die.hit === false ? 'is-miss' : '']
              .filter(Boolean)
              .join(' ')}
          >
            {die.face}
          </span>
        ))}
      </div>
    </div>
  )
}

function BattleReadoutView({ readout }: { readout: BattleReadout }) {
  return (
    <div className="combat-dock-readout" aria-label="Battle readout">
      <div className="combat-dock-readout-row combat-dock-readout-heads">
        <PowerHeader powers={readout.attackerPowers} />
        <PowerHeader powers={readout.defenderPowers} />
      </div>
      {readout.combatRows.map((row) => (
        <div key={`combat-${row.value}`} className="combat-dock-readout-row">
          <ReadoutCellView keyLabel={`A${row.value}`} cell={row.attacker} />
          <ReadoutCellView keyLabel={`D${row.value}`} cell={row.defender} />
        </div>
      ))}
      {readout.abilityRows.map((row) => (
        <div key={`ability-${row.key}`} className="combat-dock-readout-row">
          <ReadoutCellView keyLabel={row.label} cell={row.attacker} />
          <ReadoutCellView keyLabel={row.label} cell={row.defender} />
        </div>
      ))}
    </div>
  )
}

/**
 * Bottom combat dock. CombatSelectBattle uses map selection, informational
 * pending chips, and Begin. Active battles render the canvas-style readout.
 */
export function CombatDock({
  state,
  selectedTerritoryId,
  busy,
  canAct,
  onResolveCombat,
  onExpandedChange,
}: CombatDockProps) {
  const compact = useCompactLayout()
  const [expanded, setExpanded] = useState(!compact)
  const inCombat = isCombatFamilyPhase(state.phase)
  const inSelect = state.phase === 'CombatSelectBattle'
  const pending = useMemo(() => (inSelect ? pendingBattles(state) : []), [inSelect, state])
  const resolvable = useMemo(() => (inSelect ? resolvableBattles(state) : []), [inSelect, state])
  const preview = useMemo(
    () => (state.active_battle ? combatRollPreview(state) : null),
    [state],
  )
  const readout = useMemo(() => {
    const battle = state.active_battle
    if (!preview || !battle) return null
    const input = {
      kind: battle.kind,
      currentPower: state.current_power,
      defenderActor: battle.defender_actor,
      preview,
    }
    const built = buildBattleReadout(input)
    const seed = battle.roll_seed
    if (!seed || built.dieSlotCount === 0) return built
    try {
      return buildBattleReadout({ ...input, faces: combatDice(seed, built.dieSlotCount) })
    } catch {
      return built
    }
  }, [preview, state.active_battle, state.current_power])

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

  if (!inCombat) return null

  const title = combatPhaseTitle(state.phase)
  const selectedResolvable =
    selectedTerritoryId === null
      ? []
      : resolvable.filter((battle) => battle.territory === selectedTerritoryId && !battle.trivial)
  const beginBattle = selectedResolvable[0]
  const selectedPending =
    selectedTerritoryId === null
      ? []
      : pending.filter((battle) => battle.territory === selectedTerritoryId)

  function onBegin(battle: PendingBattle) {
    if (!canAct || busy || battle.trivial) return
    const ok = resolvable.some(
      (entry) => entry.territory === battle.territory && entry.kind === battle.kind,
    )
    if (!ok) return
    void onResolveCombat({
      kind: 'ResolveCombat',
      ResolveCombat: { territory: battle.territory, kind: battle.kind },
    })
  }

  const beginDisabled = !canAct || busy || beginBattle === undefined
  const beginButton = inSelect ? (
    <button
      type="button"
      className="combat-dock-confirm"
      disabled={beginDisabled}
      onClick={(e) => {
        e.stopPropagation()
        if (beginBattle) onBegin(beginBattle)
      }}
    >
      {beginBattle
        ? `Begin ${battleKindLabel(beginBattle.kind).toLowerCase()} in ${describeTerritory(beginBattle.territory).name}`
        : 'Begin battle'}
    </button>
  ) : null

  let selectHint: string | null = null
  if (inSelect && canAct) {
    if (pending.length === 0) {
      selectHint = 'No pending battles.'
    } else if (selectedTerritoryId === null) {
      selectHint = 'Click a territory on the board to select a battle.'
    } else if (selectedResolvable.length === 0 && selectedPending.length > 0) {
      selectHint = `${describeTerritory(selectedTerritoryId).name} has a pending battle, but another battle type must be resolved first.`
    } else if (selectedResolvable.length === 0) {
      selectHint = `${describeTerritory(selectedTerritoryId).name} has no pending battle.`
    }
  } else if (inSelect && !canAct) {
    selectHint = "It's not your turn."
  }

  const pendingChips = inSelect ? (
    <div className="combat-dock-chips" aria-label="Pending battles">
      {pending.map((battle) => {
        const choosable = !battle.trivial && resolvable.some(
          (entry) => entry.territory === battle.territory && entry.kind === battle.kind,
        )
        const selected = battle.territory === selectedTerritoryId
        return (
          <span
            key={battleKey(battle)}
            className={[
              'combat-dock-chip',
              choosable ? 'is-choosable' : 'is-queued',
              selected ? 'is-selected' : '',
            ]
              .filter(Boolean)
              .join(' ')}
          >
            <span className="combat-dock-chip-name">{describeTerritory(battle.territory).name}</span>
            <span className="combat-dock-chip-kind">{battleKindLabel(battle.kind, battle.trivial)}</span>
          </span>
        )
      })}
    </div>
  ) : null

  const battleTerritory = state.active_battle ? describeTerritory(state.active_battle.territory).name : null
  const collapsedMeta = battleTerritory
    ? battleTerritory
    : inSelect
      ? beginBattle
        ? describeTerritory(beginBattle.territory).name
        : `${pending.length} pending`
      : title

  if (compact && !expanded) {
    return (
      <div
        className="combat-dock combat-dock-collapsed"
        data-combat-dock=""
        role="button"
        tabIndex={0}
        title="Tap to open combat panel"
        onClick={() => setExpandedNotify(true)}
        onKeyDown={(e) => {
          if (e.key === 'Enter' || e.key === ' ') {
            e.preventDefault()
            setExpandedNotify(true)
          }
        }}
      >
        <div className="combat-dock-toolbar">
          <span className="combat-dock-meta grow">{collapsedMeta}</span>
          {beginButton}
        </div>
      </div>
    )
  }

  return (
    <div className="combat-dock" data-combat-dock="">
      {compact ? (
        <div className="combat-dock-header">
          <strong>{title}</strong>
          <span className="combat-dock-meta">{inSelect ? `${pending.length} pending` : battleTerritory}</span>
          <button type="button" className="combat-dock-done" onClick={() => setExpandedNotify(false)}>
            Done
          </button>
        </div>
      ) : (
        <div className="combat-dock-toolbar">
          <strong className="combat-dock-title">{title}</strong>
          {inSelect ? (
            <span className="combat-dock-meta grow">{pending.length} pending</span>
          ) : (
            <span className="combat-dock-meta grow">{battleTerritory}</span>
          )}
        </div>
      )}
      {pendingChips}
      {selectHint ? <p className="combat-dock-hint">{selectHint}</p> : null}
      {readout ? <BattleReadoutView readout={readout} /> : null}
      {beginButton}
    </div>
  )
}
