# Load rules schema (data-driven contextual rules)

## Problem

Edition-specific load constraints (see [`contextual-load-rules.md`](contextual-load-rules.md)) are awkward as Rust `match ruleset.name` branches. A data-driven schema would let each ruleset JSON declare load denials and requirements alongside units and setup.

Examples to express eventually:

- Deny load when `loader_power` is China and unit is Infantry.
- Require escort warship when transport enters hostile sea zone (1914).
- Require load-before-move for Guadalcanal transports.

## Why deferred

No load action exists yet. Defining `LoadRule` before the action shape is stable risks rework. Cargo composition (`Cargo` ability) is the prerequisite and is being implemented first.

## Suggested approach

1. Add OpenAPI types under `openapi/schemas/domain/`, e.g. `LoadRule.yaml`, `LoadRuleDeny.yaml`, referenced from `Ruleset.yaml` as optional `load_rules: []`.
2. Implement schema validation at ruleset load (shape only, no runtime).
3. When load actions land, add `validate_load_context(rules, state, action)` that interprets compiled rules.

Start with one rule kind (e.g. power + unit id deny list) and expand.

## Code references

- Ruleset wire: `openapi/schemas/domain/Ruleset.yaml`, `server/src/domain/loaded.rs`
- Validation patterns: `server/src/domain/ruleset.rs` — `ValidateError`
- Related runtime work: [`contextual-load-rules.md`](contextual-load-rules.md)
- Research: [`../summary/transport-cargo-across-editions.md`](../summary/transport-cargo-across-editions.md)

## Scope note

Initial backlog item is **schema stub + empty array in ruleset JSON**, not a full rule interpreter.
