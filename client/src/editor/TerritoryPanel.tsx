import type { IntersectionDot, Point2 } from './editorTypes'
import {
  partitionTerritoryOptions,
  type TerritoryOption,
} from './territoryOptions'

type TerritoryPanelProps = {
  territoryOptions: readonly TerritoryOption[]
  selectedTerritoryId: number
  onSelectTerritory: (id: number) => void
  territoryDotIds: string[]
  dotsById: Map<string, IntersectionDot>
  selectedDotId: string | null
  onSelectDot: (id: string) => void
  onAssignSelectedDot: () => void
  onRemoveDotFromTerritory: (dotId: string) => void
  onMoveDot: (dotId: string, direction: -1 | 1) => void
  canAssignSelected: boolean
  /** Territories whose dots + paths form a closed ring. */
  closedRingTerritoryIds: ReadonlySet<number>
  labelPosition: Point2 | null
  pendingLabelPlacement: boolean
  onArmLabelPlacement: () => void
}

function renderOption(opt: TerritoryOption) {
  return (
    <option key={opt.id} value={opt.id}>
      {opt.label} ({opt.kind})
    </option>
  )
}

export function TerritoryPanel({
  territoryOptions,
  selectedTerritoryId,
  onSelectTerritory,
  territoryDotIds,
  dotsById,
  selectedDotId,
  onSelectDot,
  onAssignSelectedDot,
  onRemoveDotFromTerritory,
  onMoveDot,
  canAssignSelected,
  closedRingTerritoryIds,
  labelPosition,
  pendingLabelPlacement,
  onArmLabelPlacement,
}: TerritoryPanelProps) {
  const { inProgress, completeRings } = partitionTerritoryOptions(
    territoryOptions,
    closedRingTerritoryIds,
  )

  return (
    <section className="territory-panel">
      <h3>Territory</h3>
      <label className="territory-select-label" htmlFor="territory-select">
        Active territory
      </label>
      <select
        id="territory-select"
        className="territory-select"
        value={selectedTerritoryId}
        onChange={(e) => onSelectTerritory(Number(e.target.value))}
      >
        <optgroup label={`In progress (${inProgress.length})`}>
          {inProgress.map(renderOption)}
        </optgroup>
        {completeRings.length > 0 ? (
          <optgroup label={`Complete rings (${completeRings.length})`}>
            {completeRings.map(renderOption)}
          </optgroup>
        ) : null}
      </select>

      <button
        type="button"
        className="tool-btn assign-btn"
        disabled={!canAssignSelected}
        onClick={onAssignSelectedDot}
        title={
          canAssignSelected
            ? 'Append the selected map dot to this territory'
            : 'Select a dot that is not already on this territory'
        }
      >
        Assign selected dot
      </button>

      <button
        type="button"
        className={
          pendingLabelPlacement
            ? 'tool-btn assign-btn label-place-btn label-place-btn--armed'
            : 'tool-btn assign-btn label-place-btn'
        }
        onClick={onArmLabelPlacement}
        title="Arm placement, then click the map to set this territory's label"
      >
        {pendingLabelPlacement ? 'Click map to place…' : 'Set label location'}
      </button>
      <p className="muted territory-hint">
        Label:{' '}
        {labelPosition ? (
          <code className="log-coord">
            [{labelPosition[0]}, {labelPosition[1]}]
          </code>
        ) : (
          'not set'
        )}
      </p>

      <p className="muted territory-hint">
        New dots in Create mode are appended here. Use Assign to add an
        existing selected dot. Territories with a closed path ring appear in
        Complete rings (A–Z).
      </p>

      <h4 className="territory-dots-heading">
        Ordered dots ({territoryDotIds.length})
        {closedRingTerritoryIds.has(selectedTerritoryId) ? (
          <span className="ring-complete-badge"> ring complete</span>
        ) : null}
      </h4>
      {territoryDotIds.length === 0 ? (
        <p className="muted empty-logs">No dots for this territory yet.</p>
      ) : (
        <ol className="territory-dot-list">
          {territoryDotIds.map((dotId, index) => {
            const dot = dotsById.get(dotId)
            const isSelected = dotId === selectedDotId
            return (
              <li
                key={`${dotId}-${index}`}
                className={
                  isSelected
                    ? 'territory-dot-item territory-dot-item--selected'
                    : 'territory-dot-item'
                }
              >
                <button
                  type="button"
                  className="territory-dot-main"
                  onClick={() => onSelectDot(dotId)}
                >
                  <span className="territory-dot-index">{index + 1}</span>
                  <code className="log-coord">
                    {dot
                      ? `[${dot.x}, ${dot.y}]`
                      : `(missing ${dotId.slice(0, 8)})`}
                  </code>
                </button>
                <div className="territory-dot-actions">
                  <button
                    type="button"
                    className="tool-btn tiny-btn"
                    disabled={index === 0}
                    onClick={() => onMoveDot(dotId, -1)}
                    title="Move up"
                  >
                    ↑
                  </button>
                  <button
                    type="button"
                    className="tool-btn tiny-btn"
                    disabled={index === territoryDotIds.length - 1}
                    onClick={() => onMoveDot(dotId, 1)}
                    title="Move down"
                  >
                    ↓
                  </button>
                  <button
                    type="button"
                    className="tool-btn tiny-btn danger-btn"
                    onClick={() => onRemoveDotFromTerritory(dotId)}
                    title="Remove from territory (keeps map dot)"
                  >
                    ×
                  </button>
                </div>
              </li>
            )
          })}
        </ol>
      )}
    </section>
  )
}
