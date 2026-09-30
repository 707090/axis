/** Ascending numeric catalog ids from a map-keyed collection (`"0"`, `"1"`, …). */
export function catalogEntryIds(collection: Record<string, unknown> | readonly unknown[]): number[] {
  if (Array.isArray(collection)) {
    return collection.map((_, id) => id)
  }
  return Object.keys(collection)
    .map((key) => Number(key))
    .filter((id) => Number.isInteger(id) && id >= 0)
    .sort((a, b) => a - b)
}

export const NEUTRAL_SEA = '#66acdb'
/** Uncontrolled land (true neutrals / unowned) — light gray, not a warning red. */
export const UNOWNED_LAND = '#d4d4d4'
