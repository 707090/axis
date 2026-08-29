# Transport last casualty selection

## Problem

In Axis & Allies, when a player must choose sea casualties, **transports are taken last** — after warships and other sea units, defenders assign hits to combat-capable ships before losing cargo capacity.

`eligible_casualties` in `domain/combat.rs` returns all defending stacks with no ordering preference. Casualty validation (`validate_defender_casualties`, `validate_attacker_casualties`) checks count and unit identity but does not enforce transport-last ordering.

## Why deferred

[Combat resolution](d1fef260-6916-45cd-b3c6-4fffe225e05f) focused on hit constraints, multi-side allies, submerge, and first-strike phases. Transport ordering was noted as a follow-up TODO at implementation time rather than blocking the combat pipeline.

## Suggested approach

1. Identify transports via unit ability (`Cargo` on transports) or a dedicated catalog tag — avoid hard-coding unit id 0.
2. During casualty validation, if the selection includes a transport while other eligible non-transport sea casualties remain unassigned for the same hit bucket, reject with a specific error (or auto-sort only if UI sends unordered selections — prefer explicit validation).
3. Apply on both attacker and defender sea battles where the rule applies (confirm 1942 scope: defender sea casualties; attacker when applicable).
4. Add unit tests with mixed transport + destroyer stacks under partial hit assignment.

## Code references

- Eligibility: `server/src/domain/combat.rs` — `eligible_casualties`, `validate_defender_casualties`, `validate_attacker_casualties`
- Action layer: `server/src/action/casualties.rs` — `apply_attacker`, `apply_defender`
- Transport catalog: `server/config/aa_1942.json` — transport unit entry with `Cargo` ability

## Edition context

Standard in 1942 / Revised / Global for naval combat casualty order. Some editions add nuances (e.g. empty transports); start with 1942 2e.
