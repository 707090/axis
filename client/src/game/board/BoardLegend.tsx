import { catalogEntryIds, controlFill, ruleset } from './catalog'
import './BoardLegend.css'

/** Power + stack-layer legend (formerly under the territory detail card). */
export function BoardLegend() {
  return (
    <section className="panel board-legend-panel">
      <div className="board-legend">
        <h3>Powers</h3>
        <ul>
          {catalogEntryIds(ruleset.catalogs.powers).map((id) => {
            const power = ruleset.catalogs.powers[id]
            if (!power) return null
            return (
              <li key={power.name}>
                <span className="swatch" style={{ background: controlFill(id, 'Land') }} />
                {power.name}
              </li>
            )
          })}
        </ul>
        <h3>Stack layers</h3>
        <ul>
          <li>
            <span className="swatch" style={{ background: '#d2b48c' }} />
            Beaches
          </li>
          <li>
            <span
              className="swatch"
              style={{ background: '#ffffff', border: '1px solid #999' }}
            />
            Airspace
          </li>
          <li>
            <span className="swatch" style={{ background: '#3b82f6' }} />
            Retreated
          </li>
        </ul>
      </div>
    </section>
  )
}
