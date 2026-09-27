import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from 'react'
import type { GameState, TerritoryId, TerritoryTrait, UnitStack } from '../api/types'
import { readUiScale, subscribeUiScale } from '../../uiScale'
import '../ui/DockChip.css'
import {
  BOARD_LAYERS,
  stacksAt,
} from '../movement/moveQueue'
import {
  contrastInk,
  darkenHex,
  describeTerritory,
  powerName,
  stackCount,
  stackPower,
  stackUnit,
  structureAbbrev,
  structureName,
  unitAbbrev,
  unitName,
} from './catalog'
import type { Geometry } from './geometry'
import mountainSvg from './icons/mountain.svg?raw'
import wavesSvg from './icons/waves.svg?raw'
import './TerritoryInfoPopover.css'

const TRAIT_LABEL: Partial<Record<TerritoryTrait, string>> = {
  VictoryCity: 'Victory city',
  Capital: 'Capital',
}

/** Base width at UI scale 1; CSS uses rem so it tracks `--ui-scale`. */
const POPOVER_WIDTH_FALLBACK = 272

const KIND_ICONS = {
  Land: mountainSvg,
  Sea: wavesSvg,
} as const

type ViewTransform = {
  zoom: number
  pan: { x: number; y: number }
}

type TerritoryInfoPopoverProps = {
  geometry: Geometry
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
function chipStripe(geometry: Geometry, power: number): string {
  const base = geometry.powerColor(power)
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
  return (
    <span
      className="territory-popover-kind-icon"
      role="img"
      aria-label={kind === 'Land' ? 'Land' : 'Sea'}
      dangerouslySetInnerHTML={{ __html: KIND_ICONS[kind] }}
    />
  )
}

function StackChipView({ geometry, stack }: { geometry: Geometry; stack: UnitStack }) {
  const power = stackPower(stack)
  const unit = stackUnit(stack)
  const name = unitName(unit)
  const abbrev = unitAbbrev(unit)
  const qty = stackCount(stack)
  const silhouette = geometry.unitSilhouette(unit)
  const fuel = stack.abilities.fuel
  const cargo = stack.abilities.cargo
  const title = `${powerName(power)} ${name} ×${qty}${fuel !== undefined ? ` (fuel ${fuel})` : ''}`

  return (
    <div className="territory-popover-chip-wrap">
      <div
        className="dock-chip is-active territory-popover-chip"
        style={{ borderLeftColor: chipStripe(geometry, power) }}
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
            <StackChipView key={`${stackUnit(child)}:${i}`} geometry={geometry} stack={child} />
          ))}
        </div>
      ) : null}
    </div>
  )
}

function StructureChipView({
  geometry,
  structureId,
  damage,
  power,
}: {
  geometry: Geometry
  structureId: number
  damage: number
  power: number | null
}) {
  const abbrev = structureAbbrev(structureId)
  const name = structureName(structureId)
  const title = damage > 0 ? `${name} (${damage} damage)` : name
  const stripe = power === null ? '#b8c4d0' : chipStripe(geometry, power)
  const silhouette = geometry.structureSilhouette(structureId)

  return (
    <div className="territory-popover-chip-wrap territory-popover-structure-chip">
      <div
        className="dock-chip is-active territory-popover-chip"
        style={{ borderLeftColor: stripe }}
        title={title}
      >
        {silhouette ? (
          <span
            className="dock-chip-icon"
            aria-hidden="true"
            dangerouslySetInnerHTML={{ __html: silhouette.svg }}
          />
        ) : (
          <span className="dock-chip-glyph" aria-hidden="true">
            {abbrev}
          </span>
        )}
        {damage > 0 ? <span className="dock-chip-qty">{damage}</span> : null}
      </div>
      {damage > 0 ? (
        <span className="territory-popover-chip-note">{damage} dmg</span>
      ) : null}
    </div>
  )
}

export function TerritoryInfoPopover({
  geometry,
  state,
  selectedId,
  transform,
  viewportWidth,
  viewportHeight,
  onClose,
}: TerritoryInfoPopoverProps) {
  const rootRef = useRef<HTMLDivElement>(null)
  const uiScale = useSyncExternalStore(subscribeUiScale, readUiScale, () => 1)
  const [box, setBox] = useState({ width: POPOVER_WIDTH_FALLBACK, height: 0 })

  const info = describeTerritory(selectedId)
  const owner = state?.control[selectedId] ?? null
  const structure = state?.structures[String(selectedId)] ?? null
  const headerFill = geometry.controlFill(owner, info.kind)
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

  const label = geometry.labelPosition(selectedId)
  const anchorX = label ? transform.pan.x + label[0]! * transform.zoom : 16
  const anchorY = label ? transform.pan.y + label[1]! * transform.zoom : 16

  useLayoutEffect(() => {
    const el = rootRef.current
    if (!el) return
    setBox({ width: el.offsetWidth, height: el.offsetHeight })
  }, [selectedId, state, stacks.length, structure?.damage, structure?.structure, uiScale])

  const edge = 8 * uiScale
  const maxLeft = Math.max(edge, viewportWidth - box.width - edge)
  const maxTop = Math.max(edge, viewportHeight - Math.max(box.height, 120 * uiScale) - edge)
  const left = Math.min(Math.max(edge, anchorX + 14 * uiScale), maxLeft)
  const top = Math.min(Math.max(edge, anchorY - 12 * uiScale), maxTop)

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
      style={{ left, top }}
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
              geometry={geometry}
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
                        <StackChipView key={`${group.layer}:${index}`} geometry={geometry} stack={stack} />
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
