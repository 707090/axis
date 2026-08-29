# Multiple structures per territory

## Problem

`PlacedStructures` and mobilization wire types map each territory to a single `StructurePlacement`. This matches 1942 Second Edition (one industrial complex per territory) but not 1940, where a territory can host both an industrial complex and an air base, or a naval base, etc.

## Why deferred

Structure purchase/mobilize shipped against the 1942 model first. Changing the runtime map shape touches setup, game state wire encoding, validation, and client rendering.

## Suggested approach

1. Replace `GameState.structures: territory → StructurePlacement` with `territory → StructurePlacement[]` (or a dedicated map keyed by `(TerritoryId, StructureId)`).
2. Update `MobilizationAction.structure_placements` to allow multiple structures per territory (array or composite keys).
3. Update `Purchases.repairs` keying if needed (already `(TerritoryDef, StructureDef)` in domain).
4. Adjust 1940 catalog entries in [`structure-1940-abilities.md`](structure-1940-abilities.md).

## File references

- [`server/src/domain/structure.rs`](../../server/src/domain/structure.rs) — `PlacedStructures`
- [`openapi/schemas/domain/GameState.yaml`](../../openapi/schemas/domain/GameState.yaml) — `structures` map
- [`openapi/schemas/domain/MobilizationAction.yaml`](../../openapi/schemas/domain/MobilizationAction.yaml)

## Related backlog

- [`structure-1940-abilities.md`](structure-1940-abilities.md)
