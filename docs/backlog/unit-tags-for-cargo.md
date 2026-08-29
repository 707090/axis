# Unit tags for cargo filters

## Problem

The middle-ground cargo design uses **unit-id include/exclude lists** per slot (`CargoUnitFilter`: `Include` or `Exclude` with `UnitId[]`). This works well for a single ruleset like 1942 where land unit ids are stable and few.

If Axis supports multiple editions from one engine, slot filters may repeat the same id sets across many units (e.g. “all land except IC” spelled out as `[0,1,2,3]` in every Pacific/Global ruleset). Renumbering or adding units (mechanized infantry, tactical bomber) requires touching many filter lists.

## Why deferred

1942 ruleset has a small, fixed unit catalog. Unit-id filters are explicit and validate at catalog load. Tags add schema and migration cost without immediate benefit.

## Suggested approach

1. Add optional `tags: string[]` on `openapi/schemas/domain/Unit.yaml` (e.g. `Land`, `Infantry`, `Armor`, `Fighter`, `TacticalBomber`).
2. Extend `CargoUnitFilter` with an optional tag-based variant **or** resolve tags to id sets at ruleset load time into compiled profiles.
3. Keep unit-id filters as the low-level representation; tags as authoring convenience for multi-edition JSON.

## Code references

- Unit catalog: `openapi/schemas/domain/Unit.yaml`, `server/src/domain/catalog.rs` — `UnitDef`
- Cargo filters (current): `openapi/schemas/domain/CargoUnitFilter.yaml`, `server/src/domain/cargo.rs`
- Research: [`../summary/transport-cargo-across-editions.md`](../summary/transport-cargo-across-editions.md)

## When to revisit

Adding a second edition ruleset (1940 Global, Pacific, 1914) where duplicated id lists become painful to maintain.
