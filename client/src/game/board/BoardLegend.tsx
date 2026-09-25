import './BoardLegend.css'

/** Stack-layer legend (powers live in the board header roster). */
export function BoardLegend() {
  return (
    <section className="panel board-legend-panel">
      <div className="board-legend">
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
