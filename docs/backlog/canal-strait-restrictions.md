# Canal and strait movement restrictions

## Problem

`BoardTopology` stores undirected adjacency only. Real A&A maps gate movement through Suez, Panama, Gibraltar, Danish straits, etc. based on who controls adjacent territories. Movement validation today uses adjacency and passability rules in `movement.rs` but has no concept of conditional edges.

When `ConnectionKind` was removed from the early board model, a TODO was left to model canals separately rather than encoding restrictions in the adjacency graph itself.

## Why deferred

1942 Second Edition play can proceed with full adjacency (canal control is still a real rule, but early engine milestones prioritized basic path/adjacency). Encoding canals in data requires ruleset fields and validation hooks that were explicitly postponed.

## Suggested approach

1. Add a `canals` (or `straits`) field on `Ruleset` / `BoardTopology` wire shape: named passage, endpoint territories, controlling territories, optional “closed if enemy controls X” predicates.
2. Validate canal definitions at ruleset load (endpoints exist, no duplicates).
3. In `movement.rs` `check_path_adjacency` or `is_territory_passable`, consult canal rules when a hop uses a gated connection.
4. Keep adjacency as the physical graph; canals as overlays on specific edges (do not duplicate territory pairs in `edges`).

## Code references

- Board topology: `server/src/domain/board.rs` — adjacency, TODO for canal field
- Movement validation: `server/src/action/movement.rs` — `check_path_adjacency`, `is_territory_passable`
- Ruleset wire: `openapi/schemas/domain/Ruleset.yaml`, `BoardTopology.yaml`
- Early design note: removal of `ConnectionKind` in favor of separate canal field ([Axis and Allies backend](05343dcb-7f8a-48f2-aab3-6fe3683304bf))

## Edition context

1942 2e: Suez, Panama, Gibraltar, Danish straits. Global 1940 adds more (e.g. Turkish straits with neutral Turkey rules). Start with 1942 control-gated passages.
