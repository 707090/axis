import { useMemo } from 'react'
import type { GameState } from '../api/types'
import { powerName } from '../board/catalog'
import type { Geometry } from '../board/geometry'
import { combatDice, combatRollPreview } from '../engine'
import '../ui/DockChip.css'
import {
  buildBattleReadout,
  type BattleReadout,
  type ReadoutCell,
  type ReadoutChip,
  type ReadoutDie,
} from './battleReadout'
import './BattleReadoutView.css'

function useBattleReadout(state: GameState): BattleReadout | null {
  const preview = useMemo(
    () => (state.active_battle ? combatRollPreview(state) : null),
    [state],
  )
  return useMemo(() => {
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
}

function PowerHeader({
  geometry,
  powers,
}: {
  geometry: Geometry
  powers: BattleReadout['attackerPowers']
}) {
  return (
    <div className="combat-dock-readout-powers">
      {powers.map((power) => (
        <span key={power} className="combat-dock-readout-power">
          <span className="combat-dock-readout-swatch" style={{ background: geometry.powerColor(power) }} />
          {powerName(power)}
        </span>
      ))}
    </div>
  )
}

function ReadoutChipView({ geometry, chip }: { geometry: Geometry; chip: ReadoutChip }) {
  const silhouette = chip.glyph || chip.unit === null ? null : geometry.unitSilhouette(chip.unit)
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

/** Pip indexes on a 3×3 grid, row-major. Index 0 is unused. */
const DIE_PIPS: readonly (readonly number[])[] = [
  [],
  [4],
  [0, 8],
  [0, 4, 8],
  [0, 2, 6, 8],
  [0, 2, 4, 6, 8],
  [0, 2, 3, 5, 6, 8],
]

type DieStack = {
  face: number
  count: number
  hit: boolean | null
}

function diceStacks(dice: readonly ReadoutDie[]): DieStack[] {
  const byFace = new Map<number, DieStack>()
  for (const die of dice) {
    const existing = byFace.get(die.face)
    if (existing) {
      existing.count += 1
    } else {
      byFace.set(die.face, { face: die.face, count: 1, hit: die.hit })
    }
  }
  return [...byFace.values()].sort((a, b) => a.face - b.face)
}

function DiePips({ face }: { face: number }) {
  const on = DIE_PIPS[face]
  if (!on || on.length === 0) return <>{face}</>
  return (
    <span className="combat-dock-die-pips" aria-hidden="true">
      {Array.from({ length: 9 }, (_, cell) => (
        <span key={cell} className={on.includes(cell) ? 'combat-dock-pip is-on' : 'combat-dock-pip'} />
      ))}
    </span>
  )
}

function ReadoutCellView({
  geometry,
  keyLabel,
  cell,
}: {
  geometry: Geometry
  keyLabel: string
  cell: ReadoutCell
}) {
  return (
    <div className="combat-dock-readout-cell">
      <span className="combat-dock-readout-key">{keyLabel}</span>
      <div className="combat-dock-readout-units">
        {cell.chips.map((chip) => (
          <ReadoutChipView key={chip.key} geometry={geometry} chip={chip} />
        ))}
      </div>
      {cell.dice.length > 0 ? (
        <div className="combat-dock-readout-dice">
          {diceStacks(cell.dice).map((stack) => (
            <span key={`die-${stack.face}`} className="combat-dock-die-stack" aria-label={`${stack.count} showing ${stack.face}`}>
              <span
                className={['combat-dock-die', stack.hit === true ? 'is-hit' : stack.hit === false ? 'is-miss' : '']
                  .filter(Boolean)
                  .join(' ')}
                aria-hidden="true"
              >
                <DiePips face={stack.face} />
              </span>
              <span className="combat-dock-die-qty">{stack.count}</span>
            </span>
          ))}
        </div>
      ) : null}
    </div>
  )
}

/** Canvas-style attacker|defender strips for the active battle. Renders nothing when there is none. */
export function BattleReadoutView({ geometry, state }: { geometry: Geometry; state: GameState }) {
  const readout = useBattleReadout(state)
  if (!readout) return null
  return (
    <div className="combat-dock-readout" aria-label="Battle readout">
      <div className="combat-dock-readout-row combat-dock-readout-heads">
        <PowerHeader geometry={geometry} powers={readout.attackerPowers} />
        <PowerHeader geometry={geometry} powers={readout.defenderPowers} />
      </div>
      {readout.combatRows.map((row) => (
        <div key={`combat-${row.value}`} className="combat-dock-readout-row">
          <ReadoutCellView geometry={geometry} keyLabel={`A${row.value}`} cell={row.attacker} />
          <ReadoutCellView geometry={geometry} keyLabel={`D${row.value}`} cell={row.defender} />
        </div>
      ))}
      {readout.abilityRows.map((row) => (
        <div key={`ability-${row.key}`} className="combat-dock-readout-row">
          <ReadoutCellView geometry={geometry} keyLabel={row.label} cell={row.attacker} />
          <ReadoutCellView geometry={geometry} keyLabel={row.label} cell={row.defender} />
        </div>
      ))}
    </div>
  )
}
