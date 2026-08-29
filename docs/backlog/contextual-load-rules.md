# Contextual load rules

## Problem

The unified `Cargo` ability (layouts, slots, unit-id filters) expresses **what units can fit** on a carrier. Many published A&A editions add separate rules about **when, where, or who may load**—constraints that are not compositional and do not belong in slot filters.

Examples from edition research (see [`../summary/transport-cargo-across-editions.md`](../summary/transport-cargo-across-editions.md)):

- **Pacific**: Chinese infantry cannot be loaded onto transports.
- **1914**: A transport may not enter a hostile sea zone without an escorting warship of the same power.
- **Guadalcanal**: Transports and destroyers must **load before moving**; cannot load after movement.
- **Revised (optional)**: Tokyo Express — Japanese destroyers act as mini-transports for one infantry.

## Why deferred

Load and embark/disembark actions are not implemented yet. `cargo_matches()` validates composition only; there is no runtime hook for phase, power, or territory context.

## Suggested approach

1. Implement load/offload in a dedicated action module (likely `server/src/action/load.rs` or an extension of `movement.rs`).
2. After `cargo_matches(profile, cargo)` passes, run contextual validators keyed by ruleset or edition flags.
3. Longer term, express rules in data via [`load-rules-schema.md`](load-rules-schema.md) instead of hard-coded Rust branches per edition.

## Code references

- Composition validation (planned): `server/src/domain/cargo.rs` — `cargo_matches`
- Carrier runtime state: `server/src/domain/stack.rs` — `CarrierStack`
- Movement (surface warships, hostile zones): `server/src/action/movement.rs`
- OpenAPI unit abilities: `openapi/schemas/domain/UnitAbility.yaml`

## Related backlog

- [`load-rules-schema.md`](load-rules-schema.md) — data-driven `LoadRule` type for edition-specific rules in JSON
