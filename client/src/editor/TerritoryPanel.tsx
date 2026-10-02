import type { IntersectionDot, Point2 } from './editorTypes'
import {
  partitionTerritoryOptions,
  type TerritoryOption,
} from './territoryOptions'

type TerritoryPanelProps = {
  territoryOptions: readonly TerritoryOption[]
  selectedTerritoryId: number
  onSelectTerritory: (id: number) => void
  /** Rings for the selected territory. */
  territoryRings: readonly string[][]
  activeRingIndex: number
  onSelectRing: (index: number) => void
  onAddRing: () => void
  onRemoveActiveRing: () => void
  /** Whether the active ring's dots+borders form a closed loop. */
  activeRingClosed: boolean
  dotsById: Map<string, IntersectionDot>
  selectedDotId: string | null
  onSelectDot: (id: string) => void
  onAssignSelectedDot: () => void
  onRemoveDotFromTerritory: (dotId: string) => void
  onMoveDot: (dotId: string, direction: -1 | 1) => void
  canAssignSelected: boolean
  /** Territories whose every ring is closed. */
  closedRingTerritoryIds: ReadonlySet<number>
  labelPosition: Point2 | null
  pendingLabelPlacement: boolean
  onArmLabelPlacement: () => void
  /** Committed hitzone path for the selected territory, if any. */
  hitzonePath: string | null
  hitzoneDrafting: boolean
  hitzoneDraftPointCount: number
  onStartHitzoneDraft: () => void
  onFinishHitzoneDraft: () => void
  onCancelHitzoneDraft: () => void
  onClearHitzone: () => void
}

function renderOption(opt: TerritoryOption) {
  return (
    <option key={opt.id} value={opt.id}>
      {opt.label} ({opt.kind})
    </option>
  )
}

function ringLabel(index: number): string {
  return index === 0 ? 'Outer (0)' : `Ring ${index} (island/hole)`
}

export function TerritoryPanel({
  territoryOptions,
  selectedTerritoryId,
  onSelectTerritory,
  territoryRings,
  activeRingIndex,
  onSelectRing,
  onAddRing,
  onRemoveActiveRing,
  activeRingClosed,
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
  hitzonePath,
  hitzoneDrafting,
  hitzoneDraftPointCount,
  onStartHitzoneDraft,
  onFinishHitzoneDraft,
  onCancelHitzoneDraft,
  onClearHitzone,
}: TerritoryPanelProps) {
  const { inProgress, completeRings } = partitionTerritoryOptions(
    territoryOptions,
    closedRingTerritoryIds,
  )
  const territoryDotIds = territoryRings[activeRingIndex] ?? []
  const canRemoveRing =
    territoryRings.length > 1 || (territoryRings.length === 1 && territoryDotIds.length === 0)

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

      <label className="territory-select-label" htmlFor="ring-select">
        Active ring
      </label>
      <select
        id="ring-select"
        className="territory-select"
        value={activeRingIndex}
        onChange={(e) => onSelectRing(Number(e.target.value))}
      >
        {(territoryRings.length === 0 ? [0] : territoryRings.map((_, i) => i)).map((i) => (
          <option key={i} value={i}>
            {ringLabel(i)}
          </option>
        ))}
      </select>
      <div className="ring-actions">
        <button
          type="button"
          className="tool-btn assign-btn"
          onClick={onAddRing}
          title="Add another ring (island outline or sea-zone hole)"
        >
          Add ring
        </button>
        <button
          type="button"
          className="tool-btn assign-btn danger-btn"
          disabled={!canRemoveRing}
          onClick={onRemoveActiveRing}
          title="Remove the active ring"
        >
          Remove ring
        </button>
      </div>

      <button
        type="button"
        className="tool-btn assign-btn"
        disabled={!canAssignSelected}
        onClick={onAssignSelectedDot}
        title={
          canAssignSelected
            ? 'Append the selected map dot to this ring'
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
        Ring 0 is the outer boundary. Extra rings are islands (land) or holes
        cut out of a sea zone. New Create-mode dots append to the active ring.
        A territory is complete when every ring is closed.
      </p>

      <h4 className="territory-dots-heading">Hitzone</h4>
      <p className="muted territory-hint">
        Optional pick outline (not drawn as fill). Click the map to place
        waypoints, then Finish. Enter finishes, Esc cancels.
      </p>
      <p className="muted territory-hint">
        Status:{' '}
        {hitzoneDrafting
          ? `drafting (${hitzoneDraftPointCount} points)`
          : hitzonePath
            ? 'authored'
            : 'none (falls back to path)'}
      </p>
      <div className="ring-actions">
        {hitzoneDrafting ? (
          <>
            <button
              type="button"
              className="tool-btn assign-btn"
              disabled={hitzoneDraftPointCount < 3}
              onClick={onFinishHitzoneDraft}
              title="Close the hitzone path"
            >
              Finish hitzone
            </button>
            <button
              type="button"
              className="tool-btn assign-btn danger-btn"
              onClick={onCancelHitzoneDraft}
            >
              Cancel
            </button>
          </>
        ) : (
          <>
            <button
              type="button"
              className="tool-btn assign-btn"
              onClick={onStartHitzoneDraft}
              title="Start placing hitzone waypoints on the map"
            >
              {hitzonePath ? 'Redraw hitzone' : 'Draw hitzone'}
            </button>
            <button
              type="button"
              className="tool-btn assign-btn danger-btn"
              disabled={!hitzonePath}
              onClick={onClearHitzone}
            >
              Clear
            </button>
          </>
        )}
      </div>

      <h4 className="territory-dots-heading">
        Ordered dots ({territoryDotIds.length})
        {activeRingClosed ? (
          <span className="ring-complete-badge"> ring complete</span>
        ) : null}
        {closedRingTerritoryIds.has(selectedTerritoryId) ? (
          <span className="ring-complete-badge"> territory complete</span>
        ) : null}
      </h4>
      {territoryDotIds.length === 0 ? (
        <p className="muted empty-logs">No dots for this ring yet.</p>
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
