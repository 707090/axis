import { describeTerritory, ruleset } from '../board/catalog'
import type { IntersectionDot } from './editorTypes'

export type TerritoryOption = {
  id: number
  label: string
  kind: 'Land' | 'Sea'
}

export const TERRITORY_OPTIONS: TerritoryOption[] =
  ruleset.catalogs.territories.map((_, id) => {
    const info = describeTerritory(id)
    return {
      id,
      label: `${id}: ${info.name}`,
      kind: info.kind,
    }
  })

type TerritoryPanelProps = {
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
}

export function TerritoryPanel({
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
}: TerritoryPanelProps) {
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
        {TERRITORY_OPTIONS.map((opt) => (
          <option key={opt.id} value={opt.id}>
            {opt.label} ({opt.kind})
          </option>
        ))}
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

      <p className="muted territory-hint">
        New dots in Create mode are appended here. Use Assign to add an
        existing selected dot.
      </p>

      <h4 className="territory-dots-heading">
        Ordered dots ({territoryDotIds.length})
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
