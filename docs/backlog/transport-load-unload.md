# Transport load and unload actions

## Problem

The engine validates cargo **composition** at ruleset load and on carrier setup (`cargo_matches` in `domain/cargo.rs`), but there is no player action to load units onto transports/carriers or offload them during play. Movement currently relocates stacks without embark/disembark semantics.

Without load/unload, amphibious assault detection, transport casualty rules, and contextual edition constraints (Pacific Chinese infantry, Guadalcanal load-before-move) cannot be enforced at runtime.

## Why deferred

Cargo schema and validation were the prerequisite ([transport research](../summary/transport-cargo-across-editions.md), unit-id layout plan). Load/offload was intentionally out of scope for the cargo layout pass. [`contextual-load-rules.md`](contextual-load-rules.md) depends on this action existing first.

## Suggested approach

1. Add load/offload phase actions (or sub-steps within combat/noncombat move) with OpenAPI schemas for wire payloads.
2. Implement `server/src/action/load.rs` (or extend `movement.rs`): validate `cargo_matches` on the carrier profile, mutate `CarrierStack.cargo` / transport stacks.
3. Hook contextual validators after composition passes — see [`contextual-load-rules.md`](contextual-load-rules.md).
4. Track whether a transport moved before loading where editions require load-before-move.
5. Ensure cargo inherits appropriate `moved` state when parent transport relocates.

## Code references

- Composition: `server/src/domain/cargo.rs` — `cargo_matches`, slot assignment tests
- Carrier state: `server/src/domain/stack.rs` — `CarrierStack`, `UnitStack::Carrier`
- Setup validation: `server/src/domain/ruleset.rs` — carrier cargo at load
- OpenAPI cargo ability: `openapi/schemas/domain/UnitAbilityCargo.yaml`, `CargoLayout.yaml`
- Research: [`../summary/transport-cargo-across-editions.md`](../summary/transport-cargo-across-editions.md)

## Related backlog

- [`contextual-load-rules.md`](contextual-load-rules.md)
- [`load-rules-schema.md`](load-rules-schema.md)
- [`carrier-aircraft-movement.md`](carrier-aircraft-movement.md)
