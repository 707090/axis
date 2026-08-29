# Structure movement bonuses

## Problem

1940 air bases and naval bases grant +1 movement to air and naval units starting from serviced territories/sea zones. No movement bonus logic exists.

## Why deferred

1940 abilities and catalogs are not yet authored; 1942 has no movement-bonus structures.

## Suggested approach

1. Implement `MovementBonus` ability resolution during combat and noncombat move validation.
2. Air base: +1 movement for air units starting in the territory.
3. Naval base: +1 movement for naval units starting in adjacent sea zone.
4. Requires [`structure-1940-abilities.md`](structure-1940-abilities.md) schema work first.

## File references

- [`server/src/action/movement.rs`](../../server/src/action/movement.rs)
- [`openapi/schemas/domain/StructureAbilityMobilize.yaml`](../../openapi/schemas/domain/StructureAbilityMobilize.yaml) — pattern for new ability schemas
