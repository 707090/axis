# Carrier and aircraft movement

## Problem

`UnitMove` now carries a full `UnitStack` (including carrier cargo and aircraft fuel), but movement application still treats every move as a generic stack relocation. `apply_relocation` calls `take_generic_stack` and `with_moved(true)` for all stack kinds, so carriers and aircraft cannot move correctly today.

Aircraft use remaining `fuel` as their cross-phase movement budget (not the `moved` flag). Carriers must move as unique stacks with cargo intact. Landing, takeoff, and fuel decrement per hop are not implemented.

## Why deferred

The [UnitMove refactor](bff8d8a8-fd84-4081-8e85-c9c82e7b5171) prioritized wire shape and generic infantry/tank paths first. [Moved stack identity](moved_stack_identity_6b879654.plan.md) scoped land/sea `moved` tracking; carrier/aircraft were explicitly left for a later slice.

## Suggested approach

1. Split `apply_relocation` (or add per-kind helpers) for `Generic`, `Carrier`, and `Aircraft` stacks — `take` by `same_identity`, not `take_generic_stack` only.
2. Aircraft: decrement `fuel` by path length (or edition-specific hop rules) on apply; reject moves when fuel insufficient.
3. Carriers: relocate with `cargo` preserved; mark carrier `moved` (and consider whether loaded units inherit movement spent — see transport load backlog).
4. Extend `validate` / combat vs noncombat paths for air domain rules (range, landing territory must be valid for aircraft).
5. OpenAPI `UnitMove` already carries full stacks; no wire change expected.

## Code references

- Relocation (generic-only today): `server/src/action/movement.rs` — `apply_relocation`, `validate_combat_move`, `validate_noncombat_move`
- Stack kinds: `server/src/domain/stack.rs` — `UnitStack`, `CarrierStack`, `AircraftStack`, `fuel`, `with_moved`
- State take/place: `server/src/domain/state.rs` — `take_generic_stack`, `add_stack`
- Wire resolution: `server/src/api_convert.rs` — `unit_move_from_openapi`

## Related backlog

- [`transport-load-unload.md`](transport-load-unload.md) — loading affects carrier/transport movement state
- [`movement-rules-gaps.md`](movement-rules-gaps.md) — blitz, AAA combat-move ban, neutral air
