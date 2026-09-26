import { GraphicsPath, Matrix } from 'pixi.js'
import type { UnitId } from '../api/types'
import { unitName } from '../board/catalog'
import aaaSvg from './icons/antiaircraft-artillery.svg?raw'
import aircraftCarrierSvg from './icons/aircraft-carrier.svg?raw'
import artillerySvg from './icons/artillery.svg?raw'
import battleshipSvg from './icons/battleship.svg?raw'
import cruiserSvg from './icons/cruiser.svg?raw'
import destroyerSvg from './icons/destroyer.svg?raw'
import fighterSvg from './icons/fighter.svg?raw'
import heavyBomberSvg from './icons/heavy-bomber.svg?raw'
import infantrySvg from './icons/infantry.svg?raw'
import mechanizedInfantrySvg from './icons/mechanized-infantry.svg?raw'
import submarineSvg from './icons/submarine.svg?raw'
import tacticalBomberSvg from './icons/tactical-bomber.svg?raw'
import tankSvg from './icons/tank.svg?raw'
import transportSvg from './icons/transport.svg?raw'

export type UnitSilhouette = {
  path: GraphicsPath
  aspect: number
  svg: string
}

/** Parse a unit/structure icon SVG (`viewBox` + single `path d`) into a Pixi path. */
export function silhouetteFromSvg(svg: string, aspect = 1): UnitSilhouette | undefined {
  try {
    const viewBoxMatch = /viewBox="([^"]+)"/.exec(svg)
    const pathMatch = /\sd="([^"]+)"/.exec(svg)
    if (!viewBoxMatch || !pathMatch) {
      throw new Error('unit silhouette SVG is missing viewBox or path data')
    }
    const parts = viewBoxMatch[1].split(/[\s,]+/).map(Number)
    const x = parts[0]
    const y = parts[1]
    const w = parts[2]
    const h = parts[3]
    if (x === undefined || y === undefined || w === undefined || h === undefined || !(h > 0)) {
      throw new Error('unit silhouette SVG has an invalid viewBox')
    }
    const path = new GraphicsPath(pathMatch[1], true)
    // Land: unit square. Naval: 2×1. Path coords are height-1 so Pixi can scale by iconH.
    const slotW = aspect
    const s = Math.min(slotW / w, 1 / h)
    path.transform(
      new Matrix(s, 0, 0, s, -x * s + (slotW - w * s) / 2, -y * s + (1 - h * s) / 2),
    )
    return { path, aspect, svg }
  } catch (err) {
    console.error(err)
    return undefined
  }
}

/**
 * Catalog unit name → silhouette. Mechanized Infantry and Tactical Bomber are
 * not in 1942 2e yet; their art is kept so a later edition can pick them up by
 * name. 1942 2e's Bomber is the four-engine heavy.
 */
const SILHOUETTES: Record<string, UnitSilhouette | undefined> = {
  Infantry: silhouetteFromSvg(infantrySvg),
  Artillery: silhouetteFromSvg(artillerySvg),
  Tank: silhouetteFromSvg(tankSvg),
  'Antiaircraft Artillery': silhouetteFromSvg(aaaSvg),
  'Mechanized Infantry': silhouetteFromSvg(mechanizedInfantrySvg),
  Fighter: silhouetteFromSvg(fighterSvg),
  'Tactical Bomber': silhouetteFromSvg(tacticalBomberSvg),
  Bomber: silhouetteFromSvg(heavyBomberSvg),
  Transport: silhouetteFromSvg(transportSvg, 2),
  Submarine: silhouetteFromSvg(submarineSvg, 2),
  Destroyer: silhouetteFromSvg(destroyerSvg, 2),
  Cruiser: silhouetteFromSvg(cruiserSvg, 2),
  'Aircraft Carrier': silhouetteFromSvg(aircraftCarrierSvg, 2),
  Battleship: silhouetteFromSvg(battleshipSvg, 2),
}

export function unitSilhouette(id: UnitId): UnitSilhouette | undefined {
  return SILHOUETTES[unitName(id)]
}

export function unitSilhouetteByName(name: string): UnitSilhouette | undefined {
  return SILHOUETTES[name]
}
