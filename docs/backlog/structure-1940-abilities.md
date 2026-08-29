# Structure 1940 abilities

## Problem

The structures catalog currently supports only 1942 Second Edition abilities (`Mobilize`, `BombingTarget`) with `TerritoryIpc` caps. The 1940 Europe/Pacific/Global line needs additional facility types and ability variants.

## Why deferred

Initial structures work targets 1942 2e only. 1940 rules introduce major/minor industrial complexes, air bases, and naval bases with distinct numeric caps and interaction rules.

## Suggested approach

1. Extend OpenAPI under `openapi/schemas/domain/`:
   - `StructureAbilityMovementBonus.yaml`
   - `StructureAbilityScramble.yaml`
   - `StructureAbilityRepairCapitalShips.yaml`
   - `StructureAbilityUpgrade.yaml`
   - `StructureAbilityCaptureBehavior.yaml`
2. Extend `StructureCap.yaml` with numeric values (3, 6, 10, 20) alongside `TerritoryIpc`.
3. Add catalog validation for ability combinations per structure type.
4. Author 1940 structure entries in edition ruleset JSON files.

## File references

- [`openapi/schemas/domain/StructureAbility.yaml`](../../openapi/schemas/domain/StructureAbility.yaml)
- [`openapi/schemas/domain/StructureCap.yaml`](../../openapi/schemas/domain/StructureCap.yaml)
- [`server/src/domain/catalog.rs`](../../server/src/domain/catalog.rs) — `structure_ability_errors()`
- [`server/build/openapi_catalog_traits_patch.rs`](../../server/build/openapi_catalog_traits_patch.rs)
