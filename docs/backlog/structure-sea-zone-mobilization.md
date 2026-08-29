# Structure sea-zone mobilization

## Problem

Mobilization validation only considers unit placements on the same land territory as the industrial complex. In Axis & Allies, units purchased during the purchase phase can be mobilized into a **sea zone adjacent** to a land territory that has a friendly industrial complex (subject to edition rules). Eligible placements in that sea zone include:

- **Sea units** (ships, subs, transports, etc.)
- **Aircraft** that have eligible landing space in the sea zone (e.g. carriers with open deck slots, or fighters that can reach a friendly carrier)

Land units still mobilize only on the IC territory itself.

## Why deferred

Initial mobilization work enforced IC presence and production cap on the placement territory only. Adjacency lookup and domain rules for sea vs land placements need board topology and edition-specific policy.

## Suggested approach

1. When validating unit mobilization at a sea territory, find adjacent land territories with a `Mobilize` structure controlled by the active power.
2. Allow **sea-domain** stacks and **air-domain** stacks that satisfy cargo/landing rules (carrier deck space, etc.) in that sea zone.
3. Apply production cap from that IC's land territory (`TerritoryIpc - damage` = max **unit count**, not IPC cost).
4. Reuse [`BoardTopology`](../../server/src/domain/board.rs) adjacency; coordinate with [`game-history-for-logic.md`](game-history-for-logic.md) for turn-start IC control.
5. Keep land mobilization on the IC territory unchanged.

## File references

- [`server/src/action/mobilization.rs`](../../server/src/action/mobilization.rs) — `validate_unit_mobilization`
- [`server/src/domain/structure.rs`](../../server/src/domain/structure.rs) — `mobilize_capacity`

## Related backlog

- [`game-history-for-logic.md`](game-history-for-logic.md)
- [`multiple-structures-per-territory.md`](multiple-structures-per-territory.md)
