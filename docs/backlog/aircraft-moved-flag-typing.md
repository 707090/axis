# Aircraft moved-flag API typing

## Problem

Land and sea stacks track once-per-round movement via `moved: bool` on `GenericStack` and `CarrierStack`. Aircraft use remaining **`fuel`** as their movement budget instead — `UnitStack::moved()` returns `false` for aircraft, and `with_moved` is a no-op on `Aircraft` variants.

Callers using `moved()` / `with_moved()` on arbitrary `UnitStack` values get silently wrong behavior for aircraft. TODOs in `stack.rs` ask for type-level guarantees so aircraft-specific APIs are not misused.

## Why deferred

[Moved stack identity](moved_stack_identity_6b879654.plan.md) shipped the `moved` flag for land/sea/carrier first; aircraft fuel was already modeled separately. A full split (e.g. `LandSeaStack` vs `AircraftStack` in movement APIs) was larger than the initial movement-tracking slice.

## Suggested approach

1. **Option A — narrow APIs:** movement functions take `GenericStack` / `CarrierStack` or a `MovableStack` enum excluding aircraft; aircraft moves use `AircraftStack` + fuel APIs only.
2. **Option B — split traits:** `StackMovementState` trait with `fn movement_spent(&self)` returning `MovementSpent::Moved(bool)` vs `Fuel(u16)`.
3. **Option C — deprecate generic `moved()`:** document and lint; make `moved()` `pub(crate)` and expose `generic_moved()` / `aircraft_fuel()` explicitly.
4. Coordinate with [`carrier-aircraft-movement.md`](carrier-aircraft-movement.md) when implementing aircraft path apply and fuel decrement.

## Code references

- TODOs: `server/src/domain/stack.rs` — `moved()`, `with_moved()` on `UnitStack::Aircraft`
- Movement apply: `server/src/action/movement.rs` — `with_moved(true)` on all stacks in `apply_relocation`
- Identity: `same_identity` vs `same_unit_identity` — fuel vs moved split already exists for combat

## Related backlog

- [`carrier-aircraft-movement.md`](carrier-aircraft-movement.md)
