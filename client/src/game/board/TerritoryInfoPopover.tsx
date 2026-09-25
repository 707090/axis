import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import type { GameState, TerritoryId, TerritoryTrait, UnitStack } from '../api/types'
import { unitSilhouetteByName } from '../units/silhouettes'
import '../ui/DockChip.css'
import {
  BOARD_LAYERS,
  stacksAt,
} from '../movement/moveQueue'
import {
  contrastInk,
  controlFill,
  darkenHex,
  describeTerritory,
  labelPosition,
  POWER_COLORS,
  powerName,
  stackCount,
  stackPower,
  stackUnit,
  structureAbbrev,
  structureName,
  unitAbbrev,
  unitName,
} from './catalog'
import './TerritoryInfoPopover.css'

const TRAIT_LABEL: Partial<Record<TerritoryTrait, string>> = {
  VictoryCity: 'Victory city',
  Capital: 'Capital',
}

const POPOVER_WIDTH = 272

type ViewTransform = {
  zoom: number
  pan: { x: number; y: number }
}

type TerritoryInfoPopoverProps = {
  state: GameState | null
  selectedId: TerritoryId
  transform: ViewTransform
  viewportWidth: number
  viewportHeight: number
  onClose: () => void
}

function contrastInkCss(hex: string): string {
  return `#${contrastInk(hex).toString(16).padStart(6, '0')}`
}

/** Left stripe on cream chips — darken light power fills so the bar reads. */
function chipStripe(power: number): string {
  const base = POWER_COLORS[power] ?? '#888888'
  // United Kingdom (2) is near-yellow; darken for contrast on chip fill.
  return power === 2 ? darkenHex(base, 0.72) : base
}

function layerLabel(layer: string): string {
  switch (layer) {
    case 'beaches':
      return 'beach'
    case 'structure_airspace':
      return 'airspace'
    case 'retreated':
      return 'retreated'
    default:
      return ''
  }
}

function KindIcon({ kind }: { kind: 'Land' | 'Sea' }) {
  if (kind === 'Land') {
    return (
      <svg
        className="territory-popover-kind-icon"
        width={13}
        height={13}
        viewBox="0 0 16 16"
        aria-label="Land"
        role="img"
      >
        <path
          fill="currentColor"
          d="M1.5 13.5h13L10.2 6.4 8 9.2 5.6 5.5 1.5 13.5Zm3.3-1.5h6.4L9.6 8.4 8 10.6 6.5 8.6 4.8 12Z"
        />
      </svg>
    )
  }
  return (
    <svg
      className="territory-popover-kind-icon"
      width={13}
      height={13}
      viewBox="0 0 16 16"
      aria-label="Sea"
      role="img"
    >
      <path
        fill="none"
        stroke="currentColor"
        strokeWidth={1.5}
        strokeLinecap="round"
        d="M1.5 5c1.1 1.3 2.3 1.3 3.4 0s2.3-1.3 3.4 0 2.3 1.3 3.4 0 2.3-1.3 2.8 0"
      />
      <path
        fill="none"
        stroke="currentColor"
        strokeWidth={1.5}
        strokeLinecap="round"
        d="M1.5 8.5c1.1 1.3 2.3 1.3 3.4 0s2.3-1.3 3.4 0 2.3 1.3 3.4 0 2.3-1.3 2.8 0"
      />
      <path
        fill="none"
        stroke="currentColor"
        strokeWidth={1.5}
        strokeLinecap="round"
        d="M1.5 12c1.1 1.3 2.3 1.3 3.4 0s2.3-1.3 3.4 0 2.3 1.3 3.4 0 2.3-1.3 2.8 0"
      />
    </svg>
  )
}

function StackChipView({ stack }: { stack: UnitStack }) {
  const power = stackPower(stack)
  const unit = stackUnit(stack)
  const name = unitName(unit)
  const abbrev = unitAbbrev(unit)
  const qty = stackCount(stack)
  const silhouette = unitSilhouetteByName(name)
  const fuel = stack.abilities.fuel
  const cargo = stack.abilities.cargo
  const title = `${powerName(power)} ${name} ×${qty}${fuel !== undefined ? ` (fuel ${fuel})` : ''}`

  return (
    <div className="territory-popover-chip-wrap">
      <div
        className="dock-chip is-active territory-popover-chip"
        style={{ borderLeftColor: chipStripe(power) }}
        title={title}
      >
        {silhouette ? (
          <span
            className={
              silhouette.aspect === 2 ? 'dock-chip-icon dock-chip-icon-wide' : 'dock-chip-icon'
            }
            aria-hidden="true"
            dangerouslySetInnerHTML={{ __html: silhouette.svg }}
          />
        ) : (
          <span className="dock-chip-glyph" aria-hidden="true">
            {abbrev}
          </span>
        )}
        <span className="dock-chip-qty">{qty}</span>
      </div>
      <span className="territory-popover-chip-abbrev">{abbrev}</span>
      {fuel !== undefined ? (
        <span className="territory-popover-chip-note">fuel {fuel}</span>
      ) : null}
      {cargo && cargo.length > 0 ? (
        <div className="territory-popover-cargo">
          {cargo.map((child, i) => (
            <StackChipView key={`${stackUnit(child)}:${i}`} stack={child} />
          ))}
        </div>
      ) : null}
    </div>
  )
}

function StructureChipView({
  structureId,
  damage,
  power,
}: {
  structureId: number
  damage: number
  power: number | null
}) {
  const abbrev = structureAbbrev(structureId)
  const name = structureName(structureId)
  const title = damage > 0 ? `${name} (${damage} damage)` : name
  const stripe = power === null ? '#b8c4d0' : chipStripe(power)

  return (
    <div className="territory-popover-chip-wrap territory-popover-structure-chip">
      <div
        className="dock-chip is-active territory-popover-chip"
        style={{ borderLeftColor: stripe }}
        title={title}
      >
        <span className="dock-chip-glyph" aria-hidden="true">
          {abbrev}
        </span>
      </div>
      {damage > 0 ? (
        <span className="territory-popover-chip-note">{damage} dmg</span>
      ) : null}
    </div>
  )
}

export function TerritoryInfoPopover({
  state,
  selectedId,
  transform,
  viewportWidth,
  viewportHeight,
  onClose,
}: TerritoryInfoPopoverProps) {
  const rootRef = useRef<HTMLDivElement>(null)
  const [height, setHeight] = useState(0)

  const info = describeTerritory(selectedId)
  const owner = state?.control[selectedId] ?? null
  const structure = state?.structures[String(selectedId)] ?? null
  const headerFill = controlFill(owner, info.kind)
  const headerInk = contrastInkCss(headerFill)
  const ownerLabel = powerName(owner)

  const stacks: Array<{ layer: string; stack: UnitStack; index: number }> = []
  if (state) {
    for (const layer of BOARD_LAYERS) {
      stacksAt(state, selectedId, layer).forEach((stack, index) => {
        stacks.push({ layer, stack, index })
      })
    }
  }

  const groups: Array<{ layer: string; items: typeof stacks }> = []
  for (const row of stacks) {
    const last = groups[groups.length - 1]
    if (last && last.layer === row.layer) last.items.push(row)
    else groups.push({ layer: row.layer, items: [row] })
  }

  const label = labelPosition(selectedId)
  const anchorX = label ? transform.pan.x + label[0]! * transform.zoom : 16
  const anchorY = label ? transform.pan.y + label[1]! * transform.zoom : 16

  useLayoutEffect(() => {
    const el = rootRef.current
    if (!el) return
    setHeight(el.offsetHeight)
  }, [selectedId, state, stacks.length, structure?.damage, structure?.structure])

  const maxLeft = Math.max(8, viewportWidth - POPOVER_WIDTH - 8)
  const maxTop = Math.max(8, viewportHeight - Math.max(height, 120) - 8)
  const left = Math.min(Math.max(8, anchorX + 14), maxLeft)
  const top = Math.min(Math.max(8, anchorY - 12), maxTop)

  useEffect(() => {
    function onKey(event: KeyboardEvent) {
      if (event.key === 'Escape') onClose()
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [onClose])

  return (
    <div
      ref={rootRef}
      className="territory-popover"
      role="dialog"
      aria-label={`Territory: ${info.name}`}
      style={{ left, top, width: POPOVER_WIDTH }}
      onPointerDown={(e) => e.stopPropagation()}
      onPointerMove={(e) => e.stopPropagation()}
      onPointerUp={(e) => e.stopPropagation()}
      onWheel={(e) => e.stopPropagation()}
    >
      <div
        className="territory-popover-header"
        style={{ background: headerFill, color: headerInk }}
        title={ownerLabel}
      >
        <div className="territory-popover-header-main">
          <KindIcon kind={info.kind} />
          <span className="territory-popover-name">{info.name}</span>
          {info.kind === 'Land' ? (
            <span className="territory-popover-ipc">{info.ipc} IPC</span>
          ) : null}
        </div>
        <button
          type="button"
          className="territory-popover-close"
          aria-label="Close territory info"
          onClick={onClose}
        >
          ×
        </button>
      </div>

      <div className="territory-popover-body">
        {info.traits.length > 0 ? (
          <div className="territory-trait-list">
            {info.traits.map((trait) => (
              <span key={trait} className={`territory-trait-tag territory-trait-${trait}`}>
                {TRAIT_LABEL[trait] ?? trait}
              </span>
            ))}
          </div>
        ) : null}

        <dl className="territory-popover-meta">
          <div>
            <dt>Control</dt>
            <dd>{ownerLabel}</dd>
          </div>
        </dl>

        {structure ? (
          <div className="territory-popover-section">
            <div className="territory-popover-section-label">Structure</div>
            <StructureChipView
              structureId={structure.structure}
              damage={structure.damage}
              power={owner}
            />
          </div>
        ) : null}

        <div className="territory-popover-section">
          <div className="territory-popover-section-label">Stacks</div>
          {groups.length === 0 ? (
            <p className="territory-popover-empty">No units</p>
          ) : (
            <div className="territory-popover-stack-groups">
              {groups.map((group) => {
                const tag = layerLabel(group.layer)
                return (
                  <div key={group.layer} className="territory-popover-stack-group">
                    {tag ? (
                      <span className={`stack-layer-tag stack-layer-${group.layer}`}>{tag}</span>
                    ) : null}
                    <div className="territory-popover-chips">
                      {group.items.map(({ stack, index }) => (
                        <StackChipView key={`${group.layer}:${index}`} stack={stack} />
                      ))}
                    </div>
                  </div>
                )
              })}
            </div>
          )}
        </div>
      </div>
    </div>
  )
}
