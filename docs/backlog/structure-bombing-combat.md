# Structure bombing combat

## Problem

`BombingTarget` is declared on the `Industrial Complex` catalog entry, but strategic bombing resolution does not apply damage to structures.

## Why deferred

Schema and catalog support exist; combat logic for facility bombing is not implemented.

## Suggested approach

1. Add strategic bombing battle kind targeting territories with `BombingTarget` structures.
2. Resolve facility AA fire (IC fires when bombed; AAA on territory protects units only).
3. Apply damage to `StructurePlacement.damage`; cap per `max_damage` ability (`DoubleTerritoryIpc` for 1942).
4. Purchase phase: allow IPC spend to repair damage (1 IPC per point); repairs restore mobilization capacity.

## File references

- [`server/src/action/`](../../server/src/action/) — combat and purchase modules
- [`openapi/schemas/domain/StructureAbilityBombingTarget.yaml`](../../openapi/schemas/domain/StructureAbilityBombingTarget.yaml)
- [`server/src/domain/structure.rs`](../../server/src/domain/structure.rs)
