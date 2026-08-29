# Cargo slot identity in runtime state

## Problem

Guadalcanal tracks which units are on which transport slot so that when a transport is hit, the defender (or attacker on roll of 1) chooses **which loaded transport** takes the casualty—and cargo on that transport is destroyed. Fighters on damaged carriers **survive** and must regroup separately.

The current model stores carrier cargo as an unordered bag:

- `server/src/domain/stack.rs` — `CarrierStack { cargo: UnitStacks }`
- `openapi/schemas/domain/CarrierStack.yaml` — `cargo: UnitStacks`

`cargo_matches()` validates that counts can be partitioned across **logical slots** defined in the Cargo profile, but game state does not record which physical slot each unit occupies.

## Why deferred

1942 Second Edition does not require per-slot identity for casualties or offload. The bag model is sufficient until implementing Guadalcanal, or until offload rules require unloading from a specific slot only.

## Suggested approach

1. Extend wire and domain carrier stacks with optional slot-ordered cargo, e.g. `slots: [{ id?, stacks }]`, aligned with `CargoLayout.slots` order from the unit ability.
2. Keep bag representation as a validation view: flatten slots → `UnitStacks` → `cargo_matches`.
3. Update merge/consolidation rules in `stack.rs` so slot identity is preserved where carriers must remain distinct.

## Code references

- `server/src/domain/stack.rs` — `CarrierStack`, `UnitStack::Carrier`
- `server/src/api_convert.rs` — `wire_stack_carrier`, `wire_stack_cargo`
- `server/src/domain/ruleset.rs` — setup validation for carrier cargo
- Research: [`../summary/transport-cargo-across-editions.md`](../summary/transport-cargo-across-editions.md) (Guadalcanal casualty assignment)
