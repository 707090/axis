import { describeTerritory } from '../board/catalog'
import { TERRITORY_OPTIONS } from './TerritoryPanel'
import type { BorderSection, PathDraft } from './editorTypes'

type PathPanelProps = {
  draft: PathDraft
  onSetTerritory1: (id: number) => void
  onSetTerritory2: (id: number) => void
  onFinishPath: () => void
  onCancelDraft: () => void
  onUndoWaypoint: () => void
  canFinish: boolean
  borderSections: BorderSection[]
  selectedPathId: string | null
  onSelectPath: (id: string | null) => void
  onDeletePath: (id: string) => void
  onExport: () => void
  onImportFile: (file: File) => void
}

export function PathPanel({
  draft,
  onSetTerritory1,
  onSetTerritory2,
  onFinishPath,
  onCancelDraft,
  onUndoWaypoint,
  canFinish,
  borderSections,
  selectedPathId,
  onSelectPath,
  onDeletePath,
  onExport,
  onImportFile,
}: PathPanelProps) {
  const stepHint = !draft.startDotId
    ? '1. Click a start intersection dot'
    : !draft.endDotId
      ? '2. Click an end intersection dot'
      : '3. Click waypoints along the border, then Finish (Enter)'

  return (
    <section className="path-panel">
      <h3>Border paths ({borderSections.length})</h3>
      <p className="muted">{stepHint}</p>

      <div className="path-draft-status">
        <div>
          Start:{' '}
          <code>{draft.startDotId ? draft.startDotId.slice(0, 12) : '—'}</code>
        </div>
        <div>
          End:{' '}
          <code>{draft.endDotId ? draft.endDotId.slice(0, 12) : '—'}</code>
        </div>
        <div>
          Waypoints: <strong>{draft.waypoints.length}</strong>
        </div>
      </div>

      <div className="path-territory-row">
        <label>
          Territory A
          <select
            className="territory-select"
            value={draft.territory1 ?? ''}
            onChange={(e) => onSetTerritory1(Number(e.target.value))}
          >
            <option value="" disabled>
              Select…
            </option>
            {TERRITORY_OPTIONS.map((opt) => (
              <option key={opt.id} value={opt.id}>
                {opt.label}
              </option>
            ))}
          </select>
        </label>
        <label>
          Territory B
          <select
            className="territory-select"
            value={draft.territory2 ?? ''}
            onChange={(e) => onSetTerritory2(Number(e.target.value))}
          >
            <option value="" disabled>
              Select…
            </option>
            {TERRITORY_OPTIONS.map((opt) => (
              <option key={opt.id} value={opt.id}>
                {opt.label}
              </option>
            ))}
          </select>
        </label>
      </div>

      <div className="path-actions">
        <button
          type="button"
          className="tool-btn assign-btn"
          disabled={!canFinish}
          onClick={onFinishPath}
        >
          Finish path
        </button>
        <button
          type="button"
          className="tool-btn"
          disabled={draft.waypoints.length === 0}
          onClick={onUndoWaypoint}
        >
          Undo waypoint
        </button>
        <button type="button" className="tool-btn" onClick={onCancelDraft}>
          Cancel draft
        </button>
      </div>

      <div className="path-io">
        <button type="button" className="tool-btn reset-btn" onClick={onExport}>
          Export JSON
        </button>
        <label className="tool-btn import-label">
          Import JSON
          <input
            type="file"
            accept="application/json,.json"
            hidden
            onChange={(e) => {
              const file = e.target.files?.[0]
              if (file) onImportFile(file)
              e.target.value = ''
            }}
          />
        </label>
      </div>

      {borderSections.length === 0 ? (
        <p className="muted empty-logs">No border sections yet.</p>
      ) : (
        <ul className="path-list">
          {borderSections.map((section) => {
            const a = describeTerritory(section.territory1).name
            const b = describeTerritory(section.territory2).name
            const selected = section.id === selectedPathId
            return (
              <li
                key={section.id}
                className={
                  selected
                    ? 'path-list-item path-list-item--selected'
                    : 'path-list-item'
                }
              >
                <button
                  type="button"
                  className="path-list-main"
                  onClick={() =>
                    onSelectPath(selected ? null : section.id)
                  }
                >
                  <code className="path-key">{section.id}</code>
                  <span className="muted">
                    {a} ↔ {b} · {section.waypoints.length} wp
                  </span>
                </button>
                <button
                  type="button"
                  className="tool-btn tiny-btn danger-btn"
                  onClick={() => onDeletePath(section.id)}
                  title="Delete path"
                >
                  ×
                </button>
              </li>
            )
          })}
        </ul>
      )}
    </section>
  )
}
