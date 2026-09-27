import type { PowerId } from '../api/types'
import { catalogEntryIds, type GameConfig } from '../board/gameConfig'
import type { Geometry } from '../board/geometry'
import { HEADER_INK, OnlineDot, YouBadge, powerInk } from './headerChrome'
import './PowerRoster.css'

export type PowerRosterProps = {
  gameConfig: GameConfig
  geometry: Geometry
  open: boolean
  onToggle: () => void
  onClose: () => void
  acting: PowerId
  ownedPowers: readonly PowerId[]
  online: ReadonlySet<PowerId>
}

/** Acting power color block + read-only catalog roster popover. */
export function PowerRoster({
  gameConfig,
  geometry,
  open,
  onToggle,
  onClose,
  acting,
  ownedPowers,
  online,
}: PowerRosterProps) {
  const accent = geometry.powerColor(acting)
  const ink = powerInk(acting)
  const actingOnline = online.has(acting)
  const powerIds = catalogEntryIds(gameConfig.catalogs.powers) as PowerId[]

  return (
    <div className="board-game-header-acting-wrap">
      <button
        type="button"
        className="board-game-header-acting"
        style={{ background: accent, color: ink }}
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-label={`Acting: ${gameConfig.powerName(acting)}. Show all powers.`}
        onClick={onToggle}
      >
        <span className="board-game-header-acting-label">ACTING</span>
        <span className="board-game-header-acting-row">
          <span className="board-game-header-acting-name">{gameConfig.powerName(acting)}</span>
          <OnlineDot online={actingOnline} onAccent lightAccent={ink === HEADER_INK} />
          <span className="board-game-header-caret" aria-hidden="true">
            {open ? '▴' : '▾'}
          </span>
        </span>
      </button>

      {open ? (
        <>
          <button
            type="button"
            className="board-game-header-dismiss"
            aria-label="Close power roster"
            onClick={onClose}
          />
          <div className="board-game-header-roster" role="dialog" aria-label="Powers">
            {powerIds.map((id) => {
              const rowInk = powerInk(id)
              const light = rowInk === HEADER_INK
              const mine = ownedPowers.includes(id)
              const isActing = id === acting
              return (
                <div
                  key={id}
                  className={[
                    'board-game-header-roster-row',
                    isActing ? 'is-acting' : '',
                    mine ? 'is-mine' : '',
                  ]
                    .filter(Boolean)
                    .join(' ')}
                  style={{
                    background: geometry.powerColor(id),
                    color: rowInk,
                  }}
                >
                  <span className="board-game-header-roster-name">{gameConfig.powerName(id)}</span>
                  {mine ? <YouBadge lightAccent={light} /> : null}
                  <OnlineDot online={online.has(id)} onAccent lightAccent={light} />
                </div>
              )
            })}
          </div>
        </>
      ) : null}
    </div>
  )
}
