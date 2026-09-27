import { useMemo } from 'react'
import type { GameConfig } from '../game/board/gameConfig'
import {
  sortOptionsByName,
  type TerritoryOption,
} from './territoryOptions'
import {
  BOARD_EDGE_ID,
  type BorderSection,
  type EditorTerritoryRef,
  type PathDraft,
} from './editorTypes'
import {
  arePathNeighbors,
  parseTerritorySelectValue,
} from './pathUtils'

type PathPanelProps = {
  gameConfig: GameConfig
  territoryOptions: readonly TerritoryOption[]
  draft: PathDraft
  onSetTerritory1: (id: EditorTerritoryRef) => void
  onSetTerritory2: (id: EditorTerritoryRef) => void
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

type SelectOption = {
  value: string
  label: string
}

const EDGE_OPTION: SelectOption = {
  value: BOARD_EDGE_ID,
  label: 'edge: Board edge',
}

function territoryOptionsForSide(
  gameConfig: GameConfig,
  allOptions: readonly TerritoryOption[],
  otherTerritoryId: EditorTerritoryRef | null,
): TerritoryOption[] {
  if (otherTerritoryId === null || otherTerritoryId === BOARD_EDGE_ID) {
    return [...allOptions]
  }
  return sortOptionsByName(
    allOptions.filter(
      (opt) =>
        opt.id !== otherTerritoryId &&
        arePathNeighbors(gameConfig, otherTerritoryId, opt.id),
    ),
  )
}

function optionsForSide(
  gameConfig: GameConfig,
  allOptions: readonly TerritoryOption[],
  otherTerritoryId: EditorTerritoryRef | null,
): SelectOption[] {
  const territories = territoryOptionsForSide(gameConfig, allOptions, otherTerritoryId).map((opt) => ({
    value: String(opt.id),
    label: opt.label,
  }))
  // Board edge is always available as an adjacent partner.
  return [EDGE_OPTION, ...territories]
}

function labelForRef(
  allOptions: readonly TerritoryOption[],
  ref: EditorTerritoryRef,
): string {
  if (ref === BOARD_EDGE_ID) return EDGE_OPTION.label
  return (
    allOptions.find((o) => o.id === ref)?.label ?? `Territory ${ref}`
  )
}

function nameForRef(gameConfig: GameConfig, ref: EditorTerritoryRef): string {
  if (ref === BOARD_EDGE_ID) return 'Board edge'
  return gameConfig.describeTerritory(ref).name
}

function renderOptions(
  allOptions: readonly TerritoryOption[],
  options: SelectOption[],
  selectedId: EditorTerritoryRef | null,
) {
  const selectedValue =
    selectedId === null ? '' : selectedId === BOARD_EDGE_ID ? BOARD_EDGE_ID : String(selectedId)
  const selectedMissing =
    selectedId !== null && !options.some((opt) => opt.value === selectedValue)

  return (
    <>
      <option value="" disabled>
        Select…
      </option>
      {selectedMissing && selectedId !== null ? (
        <option value={selectedValue}>
          {labelForRef(allOptions, selectedId)} (not a neighbor — pick another)
        </option>
      ) : null}
      {options.map((opt) => (
        <option key={opt.value} value={opt.value}>
          {opt.label}
        </option>
      ))}
    </>
  )
}

export function PathPanel({
  gameConfig,
  territoryOptions,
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

  const optionsForA = useMemo(
    () => optionsForSide(gameConfig, territoryOptions, draft.territory2),
    [gameConfig, territoryOptions, draft.territory2],
  )
  const optionsForB = useMemo(
    () => optionsForSide(gameConfig, territoryOptions, draft.territory1),
    [gameConfig, territoryOptions, draft.territory1],
  )

  return (
    <section className="path-panel">
      <div className="path-panel-controls">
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
        {draft.editingPathId ? (
          <div>
            Editing: <code>{draft.editingPathId}</code>
          </div>
        ) : null}
      </div>

      <div className="path-territory-row">
        <label>
          Territory A
          <select
            className="territory-select"
            value={
              draft.territory1 === null
                ? ''
                : draft.territory1 === BOARD_EDGE_ID
                  ? BOARD_EDGE_ID
                  : String(draft.territory1)
            }
            onChange={(e) => {
              const parsed = parseTerritorySelectValue(e.target.value)
              if (parsed !== null) onSetTerritory1(parsed)
            }}
          >
            {renderOptions(territoryOptions, optionsForA, draft.territory1)}
          </select>
        </label>
        <label>
          Territory B
          <select
            className="territory-select"
            value={
              draft.territory2 === null
                ? ''
                : draft.territory2 === BOARD_EDGE_ID
                  ? BOARD_EDGE_ID
                  : String(draft.territory2)
            }
            onChange={(e) => {
              const parsed = parseTerritorySelectValue(e.target.value)
              if (parsed !== null) onSetTerritory2(parsed)
            }}
          >
            {renderOptions(territoryOptions, optionsForB, draft.territory2)}
          </select>
        </label>
      </div>
      <p className="muted territory-hint">
        After one side is chosen, the other lists board-topology neighbors.
        <strong> edge</strong> (map border) is always available.
      </p>

      <div className="path-actions">
        <button
          type="button"
          className="tool-btn assign-btn"
          disabled={!canFinish}
          onClick={onFinishPath}
        >
          {draft.editingPathId ? 'Update path' : 'Finish path'}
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
      </div>

      <div className="path-list-section">
      <h4 className="path-list-heading">
        Saved paths ({borderSections.length})
      </h4>
      {borderSections.length === 0 ? (
        <p className="muted empty-logs">No border sections yet.</p>
      ) : (
        <ul className="path-list">
          {borderSections.map((section) => {
            const a = nameForRef(gameConfig, section.territory1)
            const b = nameForRef(gameConfig, section.territory2)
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
      </div>
    </section>
  )
}
