import type {
  ActiveBattle,
  BattleKind,
  BoardLayer,
  CombatHits,
  GameState,
  PowerId,
  UnitId,
  UnitStack,
} from '../api/types'
import { describeTerritory, powerName, ruleset, unitName } from '../board/catalog'
import { combatDice } from '../engine'
import { stacksAt } from '../movement/moveQueue'
import { casualtyPhaseLabel } from './casualties'
import './BattleViewer.css'

type BattleViewerProps = {
  state: GameState
}

type RosterRow = {
  power: PowerId
  unit: UnitId
  count: number
}

type DieFace = {
  face: number
  hit: boolean | null
  side: 'attacker' | 'defender'
  unit: UnitId
}

function battleKindLabel(kind: BattleKind): string {
  switch (kind) {
    case 'StrategicBombing':
      return 'Strategic bombing'
    case 'Amphibious':
      return 'Amphibious assault'
    case 'Regular':
      return 'Land battle'
  }
}

function engagingLayers(kind: BattleKind): BoardLayer[] {
  if (kind === 'StrategicBombing') {
    return ['structure_airspace']
  }
  return ['default', 'beaches']
}

function powerAlliance(power: PowerId): number | null {
  return ruleset.catalogs.powers[power]?.alliance ?? null
}

function mergeRoster(stacks: UnitStack[]): RosterRow[] {
  const merged = new Map<string, RosterRow>()
  for (const stack of stacks) {
    const key = `${stack.power}:${stack.unit}`
    const existing = merged.get(key)
    if (existing) {
      existing.count += stack.count
    } else {
      merged.set(key, { power: stack.power, unit: stack.unit, count: stack.count })
    }
  }
  return [...merged.values()].sort((a, b) => a.power - b.power || a.unit - b.unit)
}

function splitEngagingStacks(
  state: GameState,
  battle: ActiveBattle,
): { attackers: RosterRow[]; defenders: RosterRow[] } {
  const attackerAlliance = powerAlliance(state.current_power)
  const attackers: UnitStack[] = []
  const defenders: UnitStack[] = []
  for (const layer of engagingLayers(battle.kind)) {
    for (const stack of stacksAt(state, battle.territory, layer)) {
      if (attackerAlliance !== null && powerAlliance(stack.power) === attackerAlliance) {
        attackers.push(stack)
      } else {
        defenders.push(stack)
      }
    }
  }
  return { attackers: mergeRoster(attackers), defenders: mergeRoster(defenders) }
}

function hitsTotal(hits: CombatHits): number {
  return Object.values(hits.by_unit).reduce((sum, value) => sum + Number(value ?? 0), 0)
}

function hitsByUnitEntries(hits: CombatHits): Array<{ unit: UnitId; count: number }> {
  return Object.entries(hits.by_unit)
    .map(([unit, count]) => ({ unit: Number(unit) as UnitId, count: Number(count ?? 0) }))
    .filter((entry) => entry.count > 0)
    .sort((a, b) => a.unit - b.unit)
}

function rosterDieCount(rows: RosterRow[]): number {
  return rows.reduce((sum, row) => sum + row.count, 0)
}

function unitThreshold(unit: UnitId, side: 'attacker' | 'defender'): number {
  const stats = ruleset.catalogs.units[unit]?.stats
  if (!stats) return 1
  return side === 'attacker' ? stats.attack : stats.defense
}

/** Best-effort face attribution: attackers then defenders, one die per unit at catalog A/D. */
function attributeDice(
  faces: number[],
  attackers: RosterRow[],
  defenders: RosterRow[],
): DieFace[] {
  const out: DieFace[] = []
  let index = 0
  for (const row of attackers) {
    const threshold = unitThreshold(row.unit, 'attacker')
    for (let i = 0; i < row.count && index < faces.length; i += 1) {
      const face = faces[index]!
      index += 1
      out.push({
        face,
        hit: threshold > 0 ? face <= threshold : null,
        side: 'attacker',
        unit: row.unit,
      })
    }
  }
  for (const row of defenders) {
    const threshold = unitThreshold(row.unit, 'defender')
    for (let i = 0; i < row.count && index < faces.length; i += 1) {
      const face = faces[index]!
      index += 1
      out.push({
        face,
        hit: threshold > 0 ? face <= threshold : null,
        side: 'defender',
        unit: row.unit,
      })
    }
  }
  while (index < faces.length) {
    out.push({
      face: faces[index]!,
      hit: null,
      side: 'attacker',
      unit: 0 as UnitId,
    })
    index += 1
  }
  return out
}

function RosterList({ title, rows }: { title: string; rows: RosterRow[] }) {
  return (
    <div className="battle-viewer-roster">
      <h3>{title}</h3>
      {rows.length === 0 ? (
        <p className="muted">None</p>
      ) : (
        <ul>
          {rows.map((row) => (
            <li key={`${row.power}:${row.unit}`}>
              {powerName(row.power)} {unitName(row.unit)} ×{row.count}
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}

function HitsList({ title, hits }: { title: string; hits: CombatHits }) {
  const entries = hitsByUnitEntries(hits)
  const total = hitsTotal(hits)
  return (
    <div className="battle-viewer-hits">
      <h3>
        {title} <span className="battle-viewer-hit-total">({total})</span>
      </h3>
      {entries.length === 0 ? (
        <p className="muted">No hits</p>
      ) : (
        <ul>
          {entries.map((entry) => (
            <li key={entry.unit}>
              {unitName(entry.unit)}: {entry.count}
            </li>
          ))}
        </ul>
      )}
    </div>
  )
}

export function BattleViewer({ state }: BattleViewerProps) {
  const battle = state.active_battle
  if (!battle) {
    return null
  }

  const { attackers, defenders } = splitEngagingStacks(state, battle)
  const dieCount = rosterDieCount(attackers) + rosterDieCount(defenders)
  const seed = battle.roll_seed ?? null

  let diceNote = 'No dice for the undecided round'
  let attributed: DieFace[] = []
  if (seed) {
    if (dieCount === 0) {
      diceNote = 'No engaging units to attribute dice'
    } else {
      try {
        const faces = combatDice(seed, dieCount)
        attributed = attributeDice(faces, attackers, defenders)
        diceNote = ''
      } catch {
        diceNote = 'Could not expand roll seed'
      }
    }
  }

  const territory = describeTerritory(battle.territory).name
  const amphibious =
    battle.amphibious_target != null
      ? describeTerritory(battle.amphibious_target).name
      : null

  return (
    <section className="panel battle-viewer">
      <div className="panel-header">
        <h2>Battle</h2>
        <span className="battle-viewer-phase muted">{casualtyPhaseLabel(state.phase)}</span>
      </div>

      <dl className="detail battle-viewer-meta">
        <div>
          <dt>Territory</dt>
          <dd>{territory}</dd>
        </div>
        <div>
          <dt>Kind</dt>
          <dd>{battleKindLabel(battle.kind)}</dd>
        </div>
        <div>
          <dt>Round</dt>
          <dd>{battle.round}</dd>
        </div>
        {amphibious ? (
          <div>
            <dt>Amphibious target</dt>
            <dd>{amphibious}</dd>
          </div>
        ) : null}
      </dl>

      <div className="battle-viewer-columns">
        <RosterList title="Attackers" rows={attackers} />
        <RosterList title="Defenders" rows={defenders} />
      </div>

      <div className="battle-viewer-columns">
        <HitsList title="Attacker hits" hits={battle.attacker_hits} />
        <HitsList title="Defender hits" hits={battle.defender_hits} />
      </div>
      <p className="muted battle-viewer-hits-note">
        Hit totals are authoritative for casualties; dice below are cosmetic from the public roll
        seed.
      </p>

      <div className="battle-viewer-dice">
        <h3>Dice</h3>
        {diceNote ? (
          <p className="muted">{diceNote}</p>
        ) : (
          <ul className="battle-viewer-die-strip" aria-label="Combat dice faces">
            {attributed.map((die, index) => {
              const className = [
                'battle-viewer-die',
                die.side === 'attacker' ? 'attacker' : 'defender',
                die.hit === true ? 'hit' : die.hit === false ? 'miss' : '',
              ]
                .filter(Boolean)
                .join(' ')
              return (
                <li
                  key={`${die.side}-${die.unit}-${index}`}
                  className={className}
                  title={unitName(die.unit)}
                >
                  {die.face}
                </li>
              )
            })}
          </ul>
        )}
      </div>
    </section>
  )
}
