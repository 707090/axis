# Unit profiles: Air units (Fighters, Bombers) in 1942 Second Edition

Rules-compliance audit of the "AIR UNITS" intro and the Fighter/Bomber unit-profile blocks
against `axis-engine`. Scope is movement-COUNTING mechanics and carrier launch/land interaction
specifics; landing *legality* (where an air unit may touch down) is audited in depth by the
territory-status survey's "Air moves through hostile spaces and lands in friendly ones" grouping,
and is only cross-referenced here. Strategic Bombing Raid specifics are cross-referenced to the
SBR audit. The antiaircraft-artillery firing mechanic itself is cross-referenced to the land/AAA
audit; this document only confirms it applies the same way to fighters and bombers as attackers.

| | |
| --- | --- |
| Edition | Axis & Allies 1942 Second Edition (printed rulebook) |
| Engine baseline | `32892a5059a35f858b861f07dcecad43ebce79ad` (re-verified after rebasing onto `origin/master`; was `cc2cd119d39f64ac4d2f8183834d8b6da5efc429`) |
| Rules | 8 |
| Book references | 14 |

Each rule has:

- **Fit** — `match`, `partial`, or `gap` against the rulebook text.
- **Engine** — how `axis-engine` implements (or fails to implement) the rule.
- **Code** — indexed paths / symbols, including empirical verification notes where a scratch test
  was used.
- **Book** — for each printed reference: a short **Summary** (paraphrase) plus an **Exact quote**
  (verbatim from the rulebook text extract; whitespace normalized from PDF extraction).

## Contents

- [Air movement counts each space entered "after takeoff," with a carrier-launch exception and no island special-casing needed](#air-movement-counts-each-space-entered-after-takeoff-with-a-carrier-launch-exception-and-no-island-special-casing-needed)
- [A fighter must launch from its carrier before the carrier moves to take part in combat](#a-fighter-must-launch-from-its-carrier-before-the-carrier-moves-to-take-part-in-combat)
- [Fighters land on carriers only via Noncombat Move's end-of-phase restow, never mid-move; capacity is two per carrier](#fighters-land-on-carriers-only-via-noncombat-moves-end-of-phase-restow-never-mid-move-capacity-is-two-per-carrier)
- [A carrier must move to meet a fighter that already ended its move in a sea zone, and cannot move farther that turn](#a-carrier-must-move-to-meet-a-fighter-that-already-ended-its-move-in-a-sea-zone-and-cannot-move-farther-that-turn)
- [Fighter and Bomber stat blocks match the catalog exactly](#fighter-and-bomber-stat-blocks-match-the-catalog-exactly)
- [The Bomber's dedicated profile is thin: its substance is the shared Air Units intro plus a Strategic Bombing Raid pointer](#the-bombers-dedicated-profile-is-thin-its-substance-is-the-shared-air-units-intro-plus-a-strategic-bombing-raid-pointer)
- [Antiaircraft fire exposure applies the same way to attacking fighters and bombers](#antiaircraft-fire-exposure-applies-the-same-way-to-attacking-fighters-and-bombers)
- [Air units can hit submarines only when a friendly destroyer is present in the battle](#air-units-can-hit-submarines-only-when-a-friendly-destroyer-is-present-in-the-battle)

## Air movement counts each space entered "after takeoff," with a carrier-launch exception and no island special-casing needed

**Fit:** match

### Engine

Air (and every other domain's) Travel is a plain BFS over the territory-adjacency graph: each
edge crossed costs exactly one hop, and the BFS starts counting at distance 0 from the unit's
current position (`bfs_travel` seeds `queue` with `(origin, 0)` and increments `dist` once per
neighbor expanded). This reproduces the book's "count each space your air unit enters after
takeoff" rule for free, with no unit-domain-specific distance logic:

- **Carrier's own sea zone not counted as the first space.** A fighter's Travel `origin` is
  wherever it currently sits on the board. Since all of the active power's carrier-borne fighters
  are unconditionally extracted from carrier cargo into the open sea zone at Combat Move phase
  entry (`launch_active_power_aircraft_from_carriers`, called from
  `GameState::begin_combat_move`), a combat-launched fighter's origin for pathfinding is always
  the carrier's position *before* the carrier itself travels that phase — and that origin itself
  is never counted as a hop. The BFS distance to the carrier's own zone is 0; the first counted
  space is the first *different* territory the fighter enters.
- **Island + its surrounding sea zone each count as one space.** The engine has no concept of
  "island" distinct from an ordinary land territory — an island is simply a `Land` territory
  connected to its surrounding sea zone(s) by an ordinary adjacency edge, so leaving an island
  costs exactly one hop into the sea zone, and the sea zone costs one more hop into the next
  space, with no special-casing required or present.
- **Every territory↔territory, sea↔sea, and territory↔sea edge costs one point.** `distance_travelled()` is simply `self.travel_steps().count()`, i.e. the number of `MoveAction::Travel` entries in the committed path, regardless of the domain kind of either endpoint.
- **An air unit's movement limit spans the whole turn, not per phase.** Fuel is refreshed to the
  catalog movement value only once, at Combat Move phase entry (`refresh_air_fuel_for_power`,
  called from the same `begin_combat_move`), and is decremented by hops spent in Combat Move
  (`UnitStack::spend_fuel`); whatever remains carries into Noncombat Move via `travel_budget`,
  which reads the same remaining-fuel field rather than resetting it. This is the mechanism behind
  the book's "An air unit's movement in any complete turn is limited to its total move value"
  (already covered under the territory-status survey's landing-legality grouping; noted here only
  because it is what makes the shared fuel pool, not a per-phase one, the correct distance
  accounting).

**Empirical check against the rulebook's own worked examples.** The committed `config/components/1942/geometry.json`-backed `config/components/1942/base.json` board reproduces both of page 25's illustrated paths edge-for-edge:

- *"The U.S. fighter leaves Hawaiian Islands and enters sea zone 53. From there it enters sea zone 44, then on into sea zone 45. The U.S. fighter then enters Eastern Australia to land. It has used its full movement."* — Hawaiian Islands (territory id 104) has exactly one adjacency, to sea zone 53 (id 52); id 52 → id 43 ("sea zone 44") → id 44 ("sea zone 45") → id 88 (Eastern Australia) are all adjacent in `rules.board.edges`. That is 4 edges for a unit with `movement: 4` (Fighter) — exact match, with no leftover.
- *"During the Combat Move phase, this U.S. fighter leaves its carrier and enters sea zone 50. From there the fighter enters sea zone 48. The fighter then enters the Philippine Islands territory... During the Noncombat Move phase, the U.S. carrier leaves sea zone 52 and enters sea zone 50. From there the carrier enters sea zone 48. The fighter uses its fourth and final movement to return to sea zone 48 and land on the carrier."* — carrier and fighter both start at sea zone 52 (id 51); id 51 → id 49 ("sea zone 50") → id 47 ("sea zone 48") → id 132 (Philippine Islands) are all adjacent (3 hops for the fighter's outbound combat move), and id 51 → id 49 → id 47 are adjacent (2 hops, matching the carrier's `movement: 2`) for its noncombat move. The fighter's first hop out of sea zone 52 is "enters sea zone 50" — the carrier's own starting zone is never itself counted, exactly as the rule states.

### Code

- `engine/src/action/movement/travel_search.rs` — `bfs_travel` (BFS seeded at `(origin, 0)`, one hop per adjacency edge, domain-agnostic)
- `engine/src/action/movement/path.rs` — `travel_budget` (remaining fuel, else catalog movement), `validate_movement_limit` (`hops = unit_move.distance_travelled()` compared against remaining fuel)
- `engine/src/domain/stack/movement.rs` — `UnitMove::distance_travelled` (`travel_steps().count()`), `UnitMove::travel_steps`
- `engine/src/domain/stack/unit_stack.rs` — `spend_fuel` (decrements remaining fuel by hops, does not reset between phases), `refresh_fuel`
- `engine/src/action/transition.rs` — `begin_combat_move` (`refresh_air_fuel_for_power` once per turn, at Combat Move entry only)
- `engine/src/action/movement/air_carrier.rs` — `launch_active_power_aircraft_from_carriers` (forced carrier-to-open-sea extraction before any Travel is processed, fixing the fighter's pathfinding origin)
- `engine/src/domain/board/mod.rs` — plain undirected adjacency graph; no island/territory-kind-specific edge weighting exists anywhere in the module
- `config/components/1942/base.json` — `rules.board.territories`/`rules.board.edges` (verified: Hawaiian Islands id 104 ↔ 52; Philippine Islands id 132 ↔ 47; the two worked-example paths above both check out edge-for-edge against this file)
- `engine/src/action/movement/travel_search.rs` tests — `movement_limit_blocks_third_hop`, `fuel_limits_air_reach`, `canal_block_excludes_destinations` (generic edge-counting, exercised for both land and air units)

### Book

#### Reference 1 — p. 25

**Summary:** Count each space entered after takeoff. The first sea zone from a coastal territory or island counts as one space. Flying to an island group, the surrounding sea zone and the island itself each count as one space. Moving a fighter off a carrier does not count the carrier's own sea zone as the first space. Each boundary crossed, territory or sea zone, uses one movement point.

**Exact quote:**

> To determine movement range, count each space your air unit enters "after takeoff." When moving over water from a coastal territory or an island group, count the first sea zone entered as one space. When flying to an island group, count the surrounding sea zone and the island group itself as one space each. (An island is considered a territory within a sea zone; air units based on an island cannot defend the surrounding sea zone.) When moving a fighter from a carrier, do not count the carrier's sea zone as the first space—your fighter is in that sea zone already. In other words, each time an air unit crosses a boundary between spaces, whether territories or sea zones, it uses one movement point.

#### Reference 2 — p. 25

**Summary:** Worked example: a fighter leaves Hawaiian Islands, crosses three sea zones, and lands in Eastern Australia, using its full 4 movement.

**Exact quote:**

> The U.S. fighter leaves Hawaiian Islands and enters sea zone 53. From there it enters sea zone 44, then on into sea zone 45. The U.S. fighter then enters Eastern Australia to land. It has used its full movement.

#### Reference 3 — p. 25

**Summary:** Worked example: a fighter launches from its carrier, crosses two sea zones to attack the Philippine Islands, and on the following Noncombat Move phase returns two sea zones to land on the same carrier (which itself has also moved two sea zones to meet it), for a 4-space total.

**Exact quote:**

> During the Combat Move phase, this U.S. fighter leaves its carrier and enters sea zone 50. From there the fighter enters sea zone 48. The fighter then enters the Philippine Islands territory and conducts combat. . . . During the Noncombat Move phase, the U.S. carrier leaves sea zone 52 and enters sea zone 50. From there the carrier enters sea zone 48. The fighter uses its fourth and final movement to return to sea zone 48 and land on the carrier.

#### Reference 4 — p. 25

**Summary:** An air unit's movement for the whole turn is limited to its total move value — it is not a separate budget per phase.

**Exact quote:**

> An air unit that moves in the Combat Move phase must generally reserve part of its move value for the Noncombat Move phase, at which point it must return to a safe landing spot using its remaining movement. An air unit's movement in any complete turn is limited to its total move value.

## A fighter must launch from its carrier before the carrier moves to take part in combat

**Fit:** match

### Engine

At Combat Move phase entry, `begin_combat_move` unconditionally extracts every aircraft sitting in
cargo on any of the active power's (or an allied power's) carriers into the open sea zone, before
any player-submitted Travel is processed. This happens whether or not that fighter is going to
participate in combat this turn, which is exactly what the book's parenthetical says. Because the
extraction runs before the batch of submitted moves is validated or committed, a fighter's Travel
`origin` for Combat Move is architecturally always the carrier's position at the *start* of Combat
Move, never wherever the carrier ends up after its own (separately submitted) move — a player
cannot "move the carrier first, then combat-launch the fighter from its new position" because the
fighter is already off the carrier, sitting at the carrier's old position, before either stack's
move is committed.

### Code

- `engine/src/action/movement/air_carrier.rs` — `launch_active_power_aircraft_from_carriers`, called unconditionally (not gated on whether the fighter will actually fight)
- `engine/src/action/transition.rs:126-132` — `begin_combat_move` (fuel refresh, then forced launch, then phase set to `CombatMove` — all before the player submits any Combat Move action)
- `engine/src/action/movement/air_carrier.rs` tests — `active_power_aircraft_take_off_at_combat_move_start` (asserts the fighter is off the carrier and on the open map immediately after Purchase resolves, before any Combat Move is submitted)

### Book

#### Reference 1 — p. 25

**Summary:** To participate in combat, a fighter must take off from its carrier before the carrier moves; otherwise it is cargo.

**Exact quote:**

> To participate in combat, a fighter must take off from its carrier before the carrier moves, otherwise it is cargo.

#### Reference 2 — p. 26

**Summary:** A fighter must be launched from the carrier's initial position to participate in combat that turn.

**Exact quote:**

> A fighter must be launched from the carrier's initial position to participate in combat this turn.

#### Reference 3 — p. 26

**Summary:** Each fighter based on an attacking carrier launches before combat, even if it will not participate in that combat.

**Exact quote:**

> Each of your fighters based on your attacking carrier launches before combat (even if it is not participating in combat) and can retreat to a friendly territory, island, or carrier within range if it survives combat.

## Fighters land on carriers only via Noncombat Move's end-of-phase restow, never mid-move; capacity is two per carrier

**Fit:** match

### Engine

A carrier's cargo profile caps fighters at 2 slots (`cargo_profile` → `CargoSlot { min: 0, max: 2,
filter: Include(Fighter) }` in both the catalog and `config/components/1942/base.json`). Aircraft
are never merged back into carrier cargo mid-Travel: the only code paths that move an aircraft
stack from the open map into a carrier's hold are `stow_aircraft_on_carriers` /
`stow_aircraft_on_carriers_for`, which run once, after the whole Noncombat Move batch has
committed (`transition.rs` — the Noncombat Move → Mobilization transition), and again during
stranded-aircraft-landing processing. There is no code path that restows an aircraft onto a
carrier while that carrier's own Travel is being processed, or during Combat Move at all — which
matches the parenthetical "a fighter cannot land on a carrier during the carrier's movement":
landing is a post-hoc, whole-sea-zone-sharing check applied only once movement for the phase is
finished, never folded into the act of either unit's own Travel.

### Code

- `engine/src/domain/catalog/defs.rs` / `config/components/1942/base.json` — carrier (unit 9) cargo profile: 1 slot, `max: 2`, `Include: [4]` (Fighter only — Bomber is never cargo-eligible, so it can never be "stationed on a carrier")
- `engine/src/action/movement/air_carrier.rs` — `stow_aircraft_on_carriers_for` / `stow_aircraft_on_carriers` (restow pass, same-alliance `CarrierStowPolicy::Allied`)
- `engine/src/action/transition.rs:211` — restow called once, at the Noncombat Move → Mobilization boundary
- `engine/src/action/movement/stranded.rs:90,165` — restow also runs as part of stranded-aircraft-landing resolution (cross-ref: territory-status survey)
- `engine/src/action/movement/air_carrier.rs` tests — `stows_aircraft_on_carriers_after_noncombat_move` (fighter left on the open map through Combat Move is only merged back into cargo after Noncombat Move commits)

### Book

#### Reference 1 — p. 26

**Summary:** Up to two friendly fighters can be on a carrier at a time; a fighter can land on a carrier during Noncombat Move (even if retreating) or any other noncombat move, but not during the carrier's own movement.

**Exact quote:**

> Land on Aircraft Carriers: Fighters can be carried by aircraft carriers. Up to two fighters can be on a friendly aircraft carrier at a time. A fighter must be launched from the carrier's initial position to participate in combat this turn. However, it can land on a carrier in the Noncombat Move phase (even if retreating) or during any other noncombat move. (A fighter cannot land on a carrier during the carrier's movement.)

## A carrier must move to meet a fighter that already ended its move in a sea zone, and cannot move farther that turn

**Fit:** gap

### Engine

No code anywhere references another stack's position when validating or bounding a carrier's own
Travel. `validate_noncombat_move_order` validates each submitted `UnitMove` purely against the
board, canals, domain, passability, and that unit's own movement/fuel budget — it never inspects
where a friendly fighter of the same power has already ended its move. There is no
`MovementError` variant, no obligation check at phase-advance time, and no test anywhere in
`engine/tests/` or the unit-test modules for this mechanic (searched for "chase", "must do so if
it is able", "cannot move any farther", and the surrounding carrier/fighter test names in
`air_carrier.rs`, `movement.rs`, `stranded_aircraft_landing.rs`).

**Empirical check.** A throwaway integration test (`engine/tests/zz_scratch_carrier_chase.rs`,
written for this audit and deleted afterward — not part of the committed suite) set up: sea0 —
sea1 — sea2 in a line; a RED carrier A at sea0 (movement 2); a RED fighter already parked at sea1;
and a second RED carrier B also at sea1 (so the parked fighter's landing is legal independently of
whatever carrier A does, isolating the chase/cap rule from the unrelated landing-legality check).
Carrier A was then given a Noncombat Move Travel path of `[sea0, sea1, sea2]` — i.e. sailing
straight through the sea zone containing its own power's already-parked fighter and on to a
second sea zone beyond it, with no path at all that stops at sea1 to "collect" the fighter. This
move was accepted by `state.play_wire` with `Ok(())`. The book's text requires the opposite on
both counts: the carrier "must" (if able) stop at the fighter's sea zone, and even then "cannot
move any farther that turn." The engine enforces neither the obligation to divert to the fighter's
zone nor the cap once there; a carrier can currently sail straight past a stranded or parked
friendly fighter in its own path without consequence.

This is a narrow, strategically-marginal rule (it mainly governs whether an opponent's attack on
the fighter's current sea zone can be avoided by a well-timed carrier reposition, and whether a
carrier escorting a vulnerable fighter can be forced into a known, exposed square), but it is a
genuine mechanical gap, not a simplification that is otherwise subsumed by a broader check — the
two halves of the rule (forced rendezvous; capped-there) are each independently absent.

### Code

- `engine/src/action/movement/air_carrier.rs` — no symbol exists for this mechanic (confirmed by inspecting every public/private function in the module)
- `engine/src/action/movement/error.rs` — `MovementError` variant list (confirmed no `CarrierMustFollowFighter` / similar; searched the full enum)
- `engine/src/action/movement/noncombat.rs` — `validate_noncombat_move_order` validates each `UnitMove` independently, with no sibling-stack-position awareness beyond the ACC-capacity check already used for air *landing* legality (`other_moves` is only consulted by `validate_air_noncombat_destination`, itself cross-referenced to the territory-status survey, and does not implement a movement cap)
- Scratch probe (written and deleted for this audit): `engine/tests/zz_scratch_carrier_chase.rs` — `probe_carrier_can_pass_through_own_parked_fighters_zone`, result `Ok(())`

### Book

#### Reference 1 — p. 26

**Summary:** A carrier can move to a sea zone where one of its own fighters has ended its move, and in fact must do so if able, but cannot move any farther that turn.

**Exact quote:**

> Your aircraft carrier can move to a sea zone where one of your fighters has ended its move (and in fact, it must do so if it is able) but cannot move any farther that turn.

## Fighter and Bomber stat blocks match the catalog exactly

**Fit:** match

### Engine

`config/components/1942/base.json` carries unit id 4 (Fighter) with attack 3 / defense 4 /
movement 4 / cost 10, and unit id 5 (Bomber) with attack 4 / defense 1 / movement 6 / cost 12 —
an exact match to both printed stat blocks. The carrier's (unit id 9) cargo profile caps fighters
at 2 (see above), also an exact match. Fighter carries `BomberEscort` / `BomberInterceptor` /
`JetUpgradable` abilities (SBR-adjacent; cross-ref SBR audit); Bomber carries only
`StrategicBomber`.

### Code

- `config/components/1942/base.json` — `rules.units["4"]` (Fighter: `{attack:3, defense:4, movement:4, cost:10}`), `rules.units["5"]` (Bomber: `{attack:4, defense:1, movement:6, cost:12}`), `rules.units["9"]` (Carrier cargo `max: 2`, `Include: [4]`)
- `engine/src/domain/catalog/test.rs` — `UNIT_FIGHTER`/equivalent test fixtures mirror the same stats for unit tests

### Book

#### Reference 1 — p. 26

**Summary:** Fighter: cost 10, attack 3, defense 4, move 4.

**Exact quote:**

> Fighters
> Cost: 10
> Attack: 3
> Defense: 4
> Move: 4

#### Reference 2 — p. 26

**Summary:** Bomber: cost 12, attack 4, defense 1, move 6.

**Exact quote:**

> Bombers
> Cost: 12
> Attack: 4
> Defense: 1
> Move: 6

## The Bomber's dedicated profile is thin: its substance is the shared Air Units intro plus a Strategic Bombing Raid pointer

**Fit:** n/a (documentation observation, not a compliance check)

### Engine

n/a — this entry records a scope finding for the audit rather than an engine-vs-book comparison.

### Code

n/a

### Book

Page 26's "Bombers" block, in full, past the stat line, is exactly one paragraph:

#### Reference 1 — p. 26

**Summary:** A bomber can fight normally or make a strategic bombing raid against an enemy industrial complex; SBR damage on an IC is capped at twice the territory's IPC value.

**Exact quote:**

> Unit Characteristics
> Strategic Bombing Raids: A bomber can either participate in normal combat or make an economic attack against an enemy industrial complex. Such an attack on an industrial complex is a strategic bombing raid (see "Strategic Bombing Raids", page 14). The maximum total damage strategic bombing raids can inflict on an industrial complex is twice the territory's IPC value.

Every other substantive thing true of a Bomber in these two pages — movement counting, launching
before the carrier it's never actually aboard moves, landing-only-in-friendly-territory, AAA
exposure, defending/attacking in territories and sea zones, the submarine-immunity interaction
below — comes entirely from the shared "AIR UNITS" intro at the top of page 25 (which covers
fighters and bombers together) or from the Strategic Bombing Raid rules on page 14 (fully
out of scope here; see the SBR audit). The Bomber's own dedicated "Unit Characteristics" text
contributes nothing beyond the SBR pointer and damage cap — it has no bomber-only movement,
landing, or carrier interaction rule at all (a Bomber is never carrier cargo: the carrier's cargo
filter includes only unit id 4, Fighter).

## Antiaircraft fire exposure applies the same way to attacking fighters and bombers

**Fit:** match

### Engine

AAA opening-fire dice are capped by the count of *all* attacking `UnitDomain::Air` units in the
battle stack (`aaa_opening_fire_dice` filters `attacker & UnitDomain::Air`), with no distinction
between Fighter and Bomber unit ids. Casualty assignment from an AAA hit is likewise restricted to
the air domain generically, not to a specific air unit type (cross-ref: land/AAA audit for the
AAA mechanic itself — gun count, 3-dice-per-gun cap, threshold/Radar — this entry only confirms
the attacker-side domain filter is unit-id-agnostic).

### Code

- `engine/src/domain/combat/mod.rs` — `aaa_opening_fire_dice` (`stacks.filter_units(rules, attacker & UnitDomain::Air)`, domain-generic — not `& UnitAbilityTag::StrategicBomber` or any fighter/bomber-specific filter)
- `engine/src/action/combat/roll.rs` — `roll_aaa` (consumes the same domain-generic dice list)

### Book

#### Reference 1 — p. 25

**Summary:** Air units move through hostile spaces as if friendly, but are exposed to antiaircraft fire whenever they attack a hostile territory containing an antiaircraft artillery unit.

**Exact quote:**

> Air units can move through hostile territories and sea zones as if they were friendly. However, they are exposed to antiaircraft fire during combat whenever they attack a hostile territory that contains an antiaircraft artillery unit.

## Air units can hit submarines only when a friendly destroyer is present in the battle

**Fit:** match

### Engine

The catalog Submarine unit (id 6) carries an `Immunity` ability `from: Include([4, 5])` — i.e.
immune to being hit by Fighter (4) and Bomber (5) specifically — `suppressed_by: AntiSubmarine`
(the destroyer's tag). With no friendly destroyer in the battle, that immunity is active and air
hits against the submarine are discarded regardless of which air unit fired them; with a
destroyer present, the suppression lifts and air fire can land hits on the submarine like any
other combat participant. This is unit-id-generic across both Fighter and Bomber, matching the
book's "air units," not a fighter-only or bomber-only restriction.

### Code

- `config/components/1942/base.json` — `rules.units["6"].abilities` (Submarine's `Immunity` ability, `from.Include: [4, 5]`, `suppressed_by: "AntiSubmarine"`)
- `engine/src/domain/combat/mod.rs` test fixtures — `submarine_unit()` (mirrors the same `Immunity(Include([FIGHTER])).suppressed(AntiSubmarine)` shape for unit tests)
- `engine/src/domain/stack/unit_predicate.rs` — `with_active_submersible`-adjacent immunity/suppression plumbing shared by this and the `Submersible`/`FirstStrike`/`SubnauticalMovement` abilities, all suppressed by the same `AntiSubmarine` tag

### Book

#### Reference 1 — p. 25

**Summary:** Air units can hit submarines only if a friendly destroyer is in the battle; with no enemy destroyer present when a round starts, submarines cannot be hit by air units.

**Exact quote:**

> Air units can hit submarines only if a friendly destroyer is in the battle. Whenever a round of combat starts and there is no enemy destroyer, submarines cannot be hit by air units.

---

## Notes

- **Scope boundary — landing legality.** This document deliberately does not re-derive where an
  air unit may legally land (ally land held since turn start; a friendly carrier with room; the
  one-space stranded/interceptor-displacement movement; the "safe landing demonstration" honor-
  system check before rolling any battle; the ACC-mobilization sea-zone exception). All of that is
  owned by the territory-status survey's "Air moves through hostile spaces and lands in friendly
  ones" grouping, which already cites page 25 Reference 9 and page 26 Reference 10 (the same
  paragraphs this document's carrier-capacity and fighter-retreat-after-battle quotes are drawn
  from) and should be treated as authoritative for that subject. The two paragraphs on page 26
  about a defending carrier-fighter's post-battle landing, and an attacking carrier-fighter's
  retreat/destruction-if-unlanded, are landing-legality content by that grouping's own definition
  and are not re-audited here beyond the launch-timing and carrier-capacity facts this document
  does own.
- **Scope boundary — Strategic Bombing Raids.** The Bomber's SBR ability, the SBR damage cap, SBR
  escort/interceptor combat (`BomberEscort`/`BomberInterceptor` on the Fighter), and the
  return-to-friendly-territory/cannot-fight-elsewhere constraints on a raiding bomber are all
  cross-referenced to the SBR audit (`strategic-bombing-raids.md` in this same directory) rather
  than re-verified here.
- **Scope boundary — the AAA mechanic itself.** Gun count, the 3-dice-per-gun / total-attacking-
  air cap, Radar's threshold effect, and casualty-selection mechanics for an AAA hit are
  cross-referenced to the land/AAA audit. This document only confirms the attacker-side filter
  (`UnitDomain::Air`) is not narrowed to one air unit type.
- **Verification method.** Movement-counting claims were checked three ways: (1) static reading of
  `travel_search.rs`/`path.rs`/`movement.rs`, which is domain- and unit-agnostic BFS edge-counting
  with no island or carrier-zone special-casing anywhere in the source; (2) cross-checking the two
  worked examples printed on page 25 against the actual territory ids and edges in
  `config/components/1942/base.json`, which reproduced both diagrams edge-for-edge; and (3) a
  throwaway Rust integration test (`cargo test -p axis-engine --features test-support`) used to
  probe the carrier-chase/cap mechanic empirically, since no static code path addresses it one way
  or the other. The scratch test file was deleted after use and is not part of the committed
  suite; its setup and result are reproduced in prose under the relevant finding above for
  traceability.
- Quotes are from a `pdftotext` extract of the printed 1942 2e rulebook
  (`/tmp/claude-0/-home-user-axis/14899fcc-4994-538a-a162-230a17038791/scratchpad/rulebook_pages/page_25.txt`
  and `page_26.txt`, matching `/tmp/aa1942.txt` at generation time). Two-column layout artifacts
  (page-footer numerals, a sidebar illustration's caption text running inline with body text) were
  filtered when assembling the worked-example quotes above; wording is otherwise verbatim.
- **Re-verification (post-fix sweep).** After rebasing onto `origin/master` (which fixed four of
  the other five open findings from this audit), this file's carrier-chase-fighter finding was
  re-checked and is still `gap`: a fresh throwaway test (same setup as the original — a carrier at
  sea0, movement 2, with its own power's fighter already parked at sea1 and a second carrier there
  too) confirmed a carrier can still Travel straight through `[sea0, sea1, sea2]` with `Ok(())`, no
  obligation to stop at the fighter's zone and no cap once there. Nothing in the rebase's commit
  range touched carrier movement validation or added anything matching "chase" anywhere in
  `engine/src/`.
