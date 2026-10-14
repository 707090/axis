# Unit profiles: sea units in 1942 Second Edition

Durable write-up of the Sea Units unit-profile pages (pp. 27–30) against the `axis-engine` rules
engine. Scoped to the unit-profile content on these pages that is **not** already covered, by name,
in the territory-status survey (submarine/destroyer "Treat Hostile Sea Zones as Friendly" and its
cancellation, submarines/transports not making a sea zone hostile, transport loading/offloading/
bridging, and the warships-vs-transports-vs-submarines terminology as a *status* concept) — see
`## Notes` for the exact list of what is deferred and to which doc.

| | |
| --- | --- |
| Edition | Axis & Allies 1942 Second Edition (printed rulebook) |
| Engine baseline | `cc2cd119d39f64ac4d2f8183834d8b6da5efc429` |
| Rules | 13 (all match on that baseline) |
| Book references | 20 |
| Pages | 27, 28, 29, 30 |

Each rule has:

- **Engine** — how `axis-engine` implements it.
- **Code** — indexed paths / symbols.
- **Book** — for each printed reference: a short **Summary** (paraphrase) plus an **Exact quote**
  (verbatim from the rulebook text extract; whitespace normalized from PDF extraction).

## Contents

- [All sea units can move up to two sea zones](#all-sea-units-can-move-up-to-two-sea-zones)
- [Battleships, carriers, cruisers, and destroyers are surface warships; transports are not warships; submarines are warships but not surface warships](#battleships-carriers-cruisers-and-destroyers-are-surface-warships-transports-are-not-warships-submarines-are-warships-but-not-surface-warships)
- [Transports can carry only land units; aircraft carriers can carry only fighters](#transports-can-carry-only-land-units-aircraft-carriers-can-carry-only-fighters)
- [Aircraft Carrier: cost 14, attack 1, defense 2, move 2, and carries up to two fighters](#aircraft-carrier-cost-14-attack-1-defense-2-move-2-and-carries-up-to-two-fighters)
- [Carrier fighters defend in the air even when only submarines attack](#carrier-fighters-defend-in-the-air-even-when-only-submarines-attack)
- [Battleship: cost 20, attack 4, defense 4, move 2](#battleship-cost-20-attack-4-defense-4-move-2)
- [Battleships require two hits to destroy](#battleships-require-two-hits-to-destroy)
- [Battleships and cruisers can conduct Offshore Bombardment](#battleships-and-cruisers-can-conduct-offshore-bombardment)
- [Cruiser: cost 12, attack 3, defense 3, move 2](#cruiser-cost-12-attack-3-defense-3-move-2)
- [Destroyer: cost 8, attack 2, defense 2, move 2, and the Anti-sub Vessel characteristic](#destroyer-cost-8-attack-2-defense-2-move-2-and-the-anti-sub-vessel-characteristic)
- [Submarine: cost 6, attack 2, defense 1, move 2, and cannot hit or be hit by air units](#submarine-cost-6-attack-2-defense-1-move-2-and-cannot-hit-or-be-hit-by-air-units)
- [Transport: cost 7, attack 0, defense 0, move 2, and has no combat value](#transport-cost-7-attack-0-defense-0-move-2-and-has-no-combat-value)
- [Transport cargo capacity is one land unit plus one additional infantry, and transports are chosen last as a casualty](#transport-cargo-capacity-is-one-land-unit-plus-one-additional-infantry-and-transports-are-chosen-last-as-a-casualty)

## All sea units can move up to two sea zones

**Fit:** match

### Engine

Every 1942 sea unit's `movement` stat is `2` in the catalog: submarine, destroyer, cruiser,
aircraft carrier, battleship, and transport. Movement pathing (`travel_budget`) reads this stat
generically; no sea unit gets a special-cased move value.

### Code

- `config/components/1942/base.json` — units `6`–`11` (submarine, destroyer, cruiser, carrier,
  battleship, transport), each `"movement": 2`
- `engine/src/action/movement/path.rs` — `travel_budget` reads `UnitDef.stats.movement` generically

### Book

#### Reference 1 — p. 27

**Summary:** All sea units can move up to two sea zones.

**Exact quote:**

> All sea units can move up to two sea zones.

## Battleships, carriers, cruisers, and destroyers are surface warships; transports are not warships; submarines are warships but not surface warships

**Fit:** match

### Engine

The engine has no separate `Warship`/`SurfaceWarship` tag. The functional content of this
taxonomy — "which enemy sea units make a zone hostile" — is carried entirely by the generic
`Passive` ability tag (see the territory-status doc's "Land has three conditions; sea zones have
two" and "Enemy submarines and transports do not make a sea zone hostile" rules, which this doc
defers to). In the 1942 catalog, `Passive` is set on exactly the submarine and the transport, so
"surface warship" reduces to "non-`Passive` sea unit" — battleship, carrier, cruiser, and destroyer
all lack `Passive` and so are surface warships; the submarine has `Passive` but is otherwise fully
combat-capable (it is a "warship" in the book's prose sense); the transport has `Passive` *and*
zero combat stats (`attack`/`defense` both `0`) and so is additionally "not part of the group
called warships." No engine rule needs to distinguish "submarine (warship, non-surface)" from
"transport (non-warship)" as separate categories — every place the book's warship/surface-warship
language matters mechanically (hostile-sea-zone status, "cancels enemy movement" exemptions,
retreat eligibility) is already driven by `Passive` plus the transport's own zero attack/defense,
both independently verified below. The taxonomy itself is therefore correctly modeled, just not as
a reified "warship" enum — see `## Notes`.

### Code

- `config/components/1942/base.json` — submarine (`6`) and transport (`11`) both carry
  `{"ability":"Passive"}`; destroyer (`7`), cruiser (`8`), carrier (`9`), battleship (`10`) do not
- `engine/src/domain/territory_status.rs` — `is_territory_hostile` / `is_territory_friendly` key
  off `!UnitAbilityTag::Passive` for sea zones
- `engine/src/domain/catalog/defs.rs` — `Unit::is_1942_transport` (`Passive` + a cargo profile) is
  the engine's explicit "this is specifically a transport, not just any `Passive` unit" check,
  used to distinguish the transport from the submarine wherever that distinction (rather than
  "surface warship or not") is what matters — e.g. `resolve_trivial_transport_sea`,
  `is_trivial_transport_only_sea` (see "No Combat Value" below)

### Book

#### Reference 1 — p. 27

**Summary:** Battleships, carriers, cruisers, and destroyers are surface warships. Transports are
not part of the warship group. Submarines are warships, but not surface warships.

**Exact quote:**

> For the sake of these rules, the following are surface warships: battleships, carriers, cruisers, and destroyers. Transports are not part of the group called warships. Submarines are warships, but they are not surface warships.

## Transports can carry only land units; aircraft carriers can carry only fighters

**Fit:** match

### Engine

Cargo eligibility is a per-unit `UnitAbilityCargo` profile made of filtered slots, checked
generically by `cargo_matches`/`layout_matches` against the unit IDs a slot's `UnitFilter` includes
— not by a hardcoded "transport" or "carrier" identity check. The transport's profile has two
slots, both filtered to land-unit IDs (one restricted to infantry only, the other to any of
infantry/artillery/tank/AAA — see the capacity rule below); the carrier's profile has one slot
filtered to the fighter ID only, `max: 2`. Loading/unloading validation (`load.rs`) and in-battle
cargo ejection both route through this same generic machinery, so a fighter cannot be boarded onto
a transport and a tank cannot be boarded onto a carrier — both are simply outside the matching
slot's `UnitFilter`.

### Code

- `config/components/1942/base.json` — transport (`11`) cargo layout: slot `{min:0,max:1,
  filter:Include([0])}` (infantry) + slot `{min:0,max:1,filter:Include([0,1,2,3])}` (any land
  unit); carrier (`9`) cargo layout: slot `{min:0,max:2,filter:Include([4])}` (fighter only)
- `engine/src/domain/stack/cargo.rs` — `cargo_matches`, `layout_matches`, `unit_matches_filter`,
  `cargo_accepts_unit`, `cargo_remaining_capacity_for_unit` — generic slot/filter matching, with
  unit tests `accepts_two_infantry_on_transport_layout`, `accepts_infantry_plus_tank`,
  `rejects_two_tanks`, `accepts_up_to_two_fighters_on_carrier`
- `engine/src/action/movement/load.rs` — load/unload validation calls into the same cargo profile

### Book

#### Reference 1 — p. 27

**Summary:** Some sea units can carry other units. Transports can carry only land units. Aircraft
carriers can carry only fighters.

**Exact quote:**

> Some sea units can carry other units. Transports can carry only land units. Aircraft carriers can carry only fighters.

## Aircraft Carrier: cost 14, attack 1, defense 2, move 2, and carries up to two fighters

**Fit:** match

### Engine

The carrier's own stat block matches the catalog exactly, including a nonzero attack value
independent of any fighters it carries — the carrier fights as an ordinary sea unit with
`attack: 1`, `defense: 2` in the general combat dice roll, the same generic path every sea unit's
stats go through (no special-casing needed or present). Its `Cargo` ability caps its hold at two
fighters (see the cargo-type rule above); nothing in the catalog or combat code treats the carrier
as combat-value-less the way the transport is.

### Code

- `config/components/1942/base.json` — unit `9`: `{"attack":1,"defense":2,"movement":2,"cost":14}`,
  ability `{"ability":"Cargo","layouts":[{"slots":[{"min":0,"max":2,"filter":{"Include":[4]}}]}]}`
  (fighter is unit `4`)
- `engine/src/domain/catalog/defs.rs` — `Unit::cargo_profile` (generic; no carrier-specific combat
  override)

### Book

#### Reference 1 — p. 27

**Summary:** Cost 14, attack 1, defense 2, move 2. Carries up to two fighters, including a friendly
power's, which may only take off/land on the carrier owner's turn.

**Exact quote:**

> Aircraft Carriers
> Cost: 14
> Attack: 1
> Defense: 2
> Move: 2
>
> Unit Characteristics
> Carry Fighters: An aircraft carrier can carry up to two fighters, including those belonging to friendly powers. Fighters from friendly powers can take off and land from your carriers, but only during that power's turn. Any fighters belonging to the aircraft carrier owner move independently of the carrier. These fighters can make a combat move from the carrier's original sea zone, or they can remain in the original sea zone until the Noncombat Move phase. Fighters belonging to friendly powers on attacking carriers are always treated as cargo, because it is not their turn. Your aircraft carrier can move to or remain in a sea zone where one of your fighters will end its noncombat move (and in fact, it must do so if it is able).

## Carrier fighters defend in the air even when only submarines attack

**Fit:** match

### Engine

When a carrier is attacked, its cargo fighters are generically freed from the carrier and merged
back into the territory's fighting stacks as independent defending air units (not destroyed with
the carrier, not excluded from the roll), regardless of whether the only attackers present are
submarines. A submarine's `hit_constraint: Sea` (see the submarine rule below) is what then
prevents those submarines from actually assigning a hit to the freed fighters — the "fighters fight
normally, but a submarine hit can't land on them" split is produced by two independent, generic
mechanisms (launch-on-attack + hit-constraint), not a special "fighter defense" rule hardcoded to
carriers. This is the air-unit side of the interaction; the detailed air-unit stacking/launch
mechanics belong to the air-unit-profile doc — this doc only confirms the carrier's own combat role
is not reduced to "just its fighters."

### Code

- `engine/src/action/movement/air_carrier.rs` — `launch_defender_aircraft_from_carriers` (frees
  cargo fighters into the territory's fighting stacks before the battle rolls)
- `engine/src/action/combat/casualties/apply.rs` doc comment — "Defending carrier fighters are
  already free on the sea when combat starts ... so destroying a carrier never needs to eject air
  cargo"
- `engine/src/action/combat/casualties/hits.rs` — `hit_can_apply` (submarine `hit_constraint: Sea`
  rejects air targets) — see submarine rule below

### Book

#### Reference 1 — p. 27

**Summary:** A carrier's fighters (even a friendly power's) defend in the air normally when the
carrier is attacked, even if only submarines attack and those submarines cannot hit them absent a
defending destroyer — though a fighter still can't be chosen as a casualty from a submarine's hit,
since submarines can only attack sea units.

**Exact quote:**

> Fighter Defense: Whenever a carrier is attacked, its fighters (even those belonging to friendly powers) are considered to be defending in the air and fight normally, even if only submarines are attacking and the fighters cannot hit them because there is no defending destroyer. (However, a fighter cannot be chosen as a casualty from a submarine hit, because submarines can attack only sea units).

## Battleship: cost 20, attack 4, defense 4, move 2

**Fit:** match

### Engine

Matches the catalog exactly.

### Code

- `config/components/1942/base.json` — unit `10`: `{"attack":4,"defense":4,"movement":2,
  "cost":20}`

### Book

#### Reference 1 — p. 27

**Summary:** Cost 20, attack 4, defense 4, move 2.

**Exact quote:**

> Battleships
> Cost: 20
> Attack: 4
> Defense: 4
> Move: 2

## Battleships require two hits to destroy

**Fit:** match

### Engine

1942 Second Edition does give battleships a 2-hit mechanic (unlike some other AA editions' base
rules, this isn't assumed — it's explicit on p. 27). The engine models it with a per-unit damage
flag rather than destroying on the first hit: the `SustainDamage` ability tag is set only on the
battleship (unit `10`), and each `UnitStack`'s `AbilityState.sustain_damage: bool` tracks whether
*that* stack of battleships is currently damaged. A casualty intent against an undamaged
(`sustain_damage: false`) stack flips it to damaged and leaves it on the board (one hit absorbed,
"turn it on its side"); a destroy intent (`sustain_damage: true`) against an already-damaged stack
removes it (second hit kills); a destroy intent against a still-undamaged stack costs *two* hit
slots at once (`take_casualty_intent` / `consume_casualty_intent` in
`casualties/validate.rs`), matching "if a battleship is hit once ... do not remove it unless it
takes a second hit **in the same combat**." Because `sustain_damage` is part of a `UnitStack`'s
merge identity, a mixed force of damaged and undamaged battleships is naturally represented as two
separate stacks (same unit, same power, different flag) rather than losing per-ship granularity —
so the engine correctly tracks which individual battleships are already damaged even when several
are present together. Damage clears (`repair_sustained_damage`) once all of that turn's pending
battles are drained and the board's combat overlays flatten back to `Default` — equivalent to
"return it upright" at the end of combat, since no single battleship can be a participant in two
separate battles within one Conduct Combat phase (it occupies one sea zone for the whole phase), so
clearing once at phase-end behaves identically to clearing per-battle.

Empirically verified: `domain::stack::unit_stack::tests::sustain_damage_seeds_undamaged_for_battleship_only`
and `domain::state::tests::repair_sustained_damage_clears_damaged_battleships_and_merges` both pass
(`cargo test -p axis-engine --lib sustain`).

### Code

- `config/components/1942/base.json` — unit `10` (battleship) ability
  `{"ability":"SustainDamage"}`; no other 1942 unit carries it
- `engine/src/domain/stack/unit_stack.rs` — `AbilityState.sustain_damage`, `UnitAbilityView::
  sustain_damage`, `UnitAbilityViewMut::sustain_damage_mut` (gated strictly on `has_ability
  (SustainDamage)`)
- `engine/src/action/combat/casualties/validate.rs` — `take_casualty_intent` (1 hit to damage / 1
  hit to kill an already-damaged ship / 2 hits to kill an undamaged ship in one go),
  `expand_absorb_slots` (undamaged sustain-damage units can absorb 2 hits)
- `engine/src/action/combat/casualties/apply.rs` — `apply_casualty_in_active_battle_at_layer`
  (flip-to-damaged vs. destroy)
- `engine/src/domain/stack/board_placements.rs` — `repair_sustained_damage`,
  `flatten_overlays_to_default` (clears all damage markers once pending battles for the phase are
  drained)

### Book

#### Reference 1 — p. 27

**Summary:** Attacking and defending battleships require 2 hits to destroy. A single hit (even a
submarine's Surprise Strike) only damages it for that combat; a second hit in the same combat
destroys it; if it survives the combat having taken only one hit, it returns to full strength.

**Exact quote:**

> Two Hits to Destroy: Attacking and defending battleships require 2 hits to destroy. If a battleship is hit once, even by a submarine's Surprise Strike, turn it on its side to mark its damaged status. In the case of an attacking battleship, do not remove it from play unless it takes a second hit in the same combat. In the case of a defending battleship, do not move it behind the casualty strip unless it takes a second hit in the same combat. If a battleship survives a combat having taken one hit, return it upright to the game board.

## Battleships and cruisers can conduct Offshore Bombardment

**Fit:** match

### Engine

Bombardment eligibility is a catalog flag, not a hardcoded unit-ID check: any unit carrying a
`Bombard` ability (`{"ability":"Bombard","attack":N}`) is eligible to fire during the amphibious
bombardment step, via `Unit::bombard_attack()` returning `Some(N)`. In the 1942 catalog that is
exactly the cruiser (`attack: 3`, matching its own combat attack stat) and the battleship
(`attack: 4`, matching its own combat attack stat) — no other sea unit carries `Bombard`. The
bombardment *sequence* itself (selection, per-sea unload cap, min-arrived check, firing order) is
the amphibious-assault doc's territory; this doc only confirms the two eligible unit types are
correctly flagged.

### Code

- `config/components/1942/base.json` — cruiser (`8`) ability `{"ability":"Bombard","attack":3}`;
  battleship (`10`) ability `{"ability":"Bombard","attack":4}`
- `engine/src/domain/catalog/defs.rs` — `Unit::bombard_attack`
- `engine/src/action/combat/bombard.rs` — `is_eligible_firer` gates on
  `stack.unit.resolve(&rules).bombard_attack().is_some()`

### Book

#### Reference 1 — p. 27 (battleship profile)

**Summary:** Battleships (along with cruisers) can conduct offshore bombardment during an
amphibious assault.

**Exact quote:**

> Offshore Bombardment: Your battleships (along with your cruisers) can conduct offshore bombardment during an amphibious assault (see "Amphibious Assaults: Step 2. Battleship & Cruiser Bombardment", page 15).

#### Reference 2 — p. 28 (cruiser profile)

**Summary:** Cruisers (along with battleships) can conduct offshore bombardment during an
amphibious assault.

**Exact quote:**

> Offshore Bombardment: Your cruisers (along with your battleships) can conduct offshore bombardment during an amphibious assault (see "Amphibious Assaults: Step 2. Battleship & Cruiser Bombardment", page 15).

## Cruiser: cost 12, attack 3, defense 3, move 2

**Fit:** match

### Engine

Matches the catalog exactly. The cruiser's profile paragraph on p. 28 contains no characteristic
beyond Offshore Bombardment (covered above) — there is no additional cruiser-only ability to
verify.

### Code

- `config/components/1942/base.json` — unit `8`: `{"attack":3,"defense":3,"movement":2,"cost":12}`

### Book

#### Reference 1 — p. 28

**Summary:** Cost 12, attack 3, defense 3, move 2.

**Exact quote:**

> Cruisers
> Cost: 12
> Attack: 3
> Defense: 3
> Move: 2

## Destroyer: cost 8, attack 2, defense 2, move 2, and the Anti-sub Vessel characteristic

**Fit:** match

### Engine

Matches the catalog exactly. The destroyer carries exactly one named ability, `AntiSubmarine`,
declared once on the destroyer's own unit definition; every submarine characteristic it cancels
(`Submersible`, `FirstStrike`, the fighter/bomber `Immunity`, and `SubnauticalMovement`) is wired
as `suppressed_by: AntiSubmarine` on the *submarine's* abilities, so the destroyer's single tag is
the one source of all four cancellations — there is no second, hidden destroyer-only mechanic.
Re-reading the destroyer's full profile paragraph (p. 28) confirms it describes only this one
characteristic; nothing else is listed for destroyers in the book, and nothing else is modeled for
them in the catalog (`hit_constraint: Any`, no other abilities). The "cancels the sea-zone-friendly
characteristic" and "cancels Surprise Strike / Submersible / Cannot Be Hit by Air Units" halves of
this ability are both already verified in depth by the territory-status doc's "Submarines treat
hostile sea zones as friendly unless a destroyer is present" rule and by this doc's submarine
section below (immunity/hit-constraint); this section exists to confirm the destroyer's *own*
profile declares the ability correctly and has no other characteristic.

### Code

- `config/components/1942/base.json` — unit `7`: `{"attack":2,"defense":2,"movement":2,"cost":8}`,
  abilities: `[{"ability":"AntiSubmarine"}]` (the only ability)
- `config/components/1942/base.json` — submarine (`6`) abilities each carry
  `"suppressed_by":"AntiSubmarine"`: `Submersible`, `FirstStrike`, `Immunity` (from fighter/bomber),
  `SubnauticalMovement`
- `engine/src/domain/stack/unit_predicate.rs` — `enemy_has_suppressor` resolves suppression against
  only the *opposing battle side's* units (so a friendly-to-the-attacker destroyer sharing the sea
  zone but not participating in the battle does not suppress), matching the book's "destroyers
  belonging to a power friendly to the attacker ... do not actually participate in it; therefore,
  they do not cancel" note

### Book

#### Reference 1 — p. 28

**Summary:** Cost 8, attack 2, defense 2, move 2. Anti-sub Vessel: destroyers cancel many unit
characteristics of enemy submarines — Surprise Strike, Submersible, and Cannot Be Hit By Air Units
if in the battle, and the submarine's Treat Hostile Sea Zones as Friendly if sharing its sea zone.
Destroyers of a power friendly to the attacker that merely share the sea zone, without
participating in the battle, do not cancel anything.

**Exact quote:**

> Destroyers
> Cost: 8
> Attack: 2
> Defense: 2
> Move: 2
>
> Unit Characteristics
> Anti-sub Vessel: Destroyers are specially equipped for anti-submarine warfare. As a result, they have the capability of cancelling many of the unit characteristics of enemy submarines.
>
> A destroyer cancels the Treat Hostile Sea Zones as Friendly unit characteristic of any enemy submarine that moves into the sea zone with it. This means that the submarine must immediately end its movement, whether combat or noncombat, upon entering the sea zone. If a submarine ends its combat movement in a sea zone with an enemy destroyer, combat will result.
>
> If a destroyer is in a battle, it cancels the following unit characteristics of all enemy submarines in that battle: Surprise Strike, Submersible, and Cannot Be Hit Be Air Units. Note that destroyers belonging to a power friendly to the attacker that happen to be in the same sea zone as the battle do not actually participate in it; therefore, they do not cancel any of these characteristics of defending submarines.

## Submarine: cost 6, attack 2, defense 1, move 2, and cannot hit or be hit by air units

**Fit:** match

### Engine

Matches the catalog exactly. Surprise Strike, Submersible, Treat Hostile Sea Zones as Friendly, and
the destroyer-cancellation of all three are already covered by the territory-status doc's
submarine/destroyer rule and are not re-derived here. Re-reading the full p. 29 profile for
anything else turns up two more submarine-only characteristics, both correctly modeled:

- **Cannot Hit Air Units** — the submarine is the only 1942 unit with `hit_constraint: Sea` (every
  other unit, including transports, has `hit_constraint: Any`). Casualty eligibility
  (`hit_can_apply`) checks `constraint.can_hit(target_unit)` before a hit from that firer can ever
  land on a given target, so a submarine's hits can never be assigned to an air-domain casualty,
  full stop — this is what lets a carrier's defending fighters "fight normally" against a
  submarine-only attack per the carrier rule above.
- **Cannot Be Hit by Air Units** (unless a friendly-to-the-air-units destroyer is in the battle) —
  the same `Immunity` ability already cited under the destroyer rule (`from: Include([fighter,
  bomber])`, `suppressed_by: AntiSubmarine`). `Unit::active_immunity_blocks` is checked for the
  *target* (the submarine) against the *firer*'s unit id, so an attacking/defending fighter or
  bomber cannot select a submarine as a casualty unless an `AntiSubmarine` unit belonging to the
  air units' own side is present in that same battle.

"Does Not Block Enemy Movement" is the submarine half of the territory-status doc's "Enemy
submarines and transports do not make a sea zone hostile" rule and is not re-derived here.

### Code

- `config/components/1942/base.json` — unit `6`: `{"attack":2,"defense":1,"movement":2,"cost":6}`,
  `"hit_constraint":"Sea"`, abilities include `{"ability":"Immunity","from":{"Include":[4,5]}}`
  (fighter `4`, bomber `5`) `suppressed_by: AntiSubmarine`
- `engine/src/action/combat/casualties/hits.rs` — `hit_can_apply` (`constraint.can_hit(target)`
  gate, then `active_immunity_blocks`)
- `engine/src/domain/catalog/defs.rs` — `Unit::active_immunity_blocks`
- `engine/src/domain/combat/mod.rs` tests — `asw_battle_config`, destroyer-suppression unit tests

### Book

#### Reference 1 — p. 29

**Summary:** Cost 6, attack 2, defense 1, move 2.

**Exact quote:**

> Submarines
> Cost: 6
> Attack: 2
> Defense: 1
> Move: 2

#### Reference 2 — p. 29

**Summary:** Submarines cannot hit air units when attacking or defending.

**Exact quote:**

> Cannot Hit Air Units: When attacking or defending, submarines cannot hit air units.

#### Reference 3 — p. 29

**Summary:** Hits scored by air units cannot be assigned to submarines unless a destroyer friendly
to those air units is in the battle.

**Exact quote:**

> Cannot Be Hit by Air Units: When attacking or defending, hits scored by air units cannot be assigned to submarines unless there is a destroyer that is friendly to the air units in the battle.

## Transport: cost 7, attack 0, defense 0, move 2, and has no combat value

**Fit:** match

### Engine

Matches the catalog exactly. Zero attack and zero defense are plain catalog stats — the generic
combat dice-roll code (shared by every unit domain) rolls `count × attack` dice for a firer, so a
transport stack always rolls zero dice regardless of count; no transport-specific exclusion from
the "attacking units'/defending units' fire steps" is needed because the stat value alone already
produces that effect. "Transports may not attack ... without being accompanied by at least one unit
with an attack value" is enforced for the specific case the book is illustrating — voluntarily
attacking a sea zone that holds only enemy submarines/transports: `is_trivial_transport_only_sea`
requires at least one *non*-transport attacking unit (i.e., one with a real combat role) before
that attack can even be resolved as a sea-kill; a lone transport cannot trigger it. For an ordinary
contested sea battle (real warships present), a lone attacking transport is still covered by the
zero-attack stat alone — it simply cannot contribute a hit, which is the complete mechanical content
of "no combat value" in that case.

### Code

- `config/components/1942/base.json` — unit `11`: `{"attack":0,"defense":0,"movement":2,"cost":7}`
- `engine/src/domain/pending_battle.rs` — `is_trivial_transport_only_sea` requires
  `stacks.filter_units(..., BattleSide::attacking(attacker)).any(|s| !s.unit.resolve(&rules)
  .is_1942_transport())` before treating an attack on a transport-only defending zone as resolvable
- `engine/src/action/combat/trivial.rs` — `resolve_trivial_transport_sea` (automatic transport
  destruction with no dice roll, once the above attacker-composition gate is satisfied)

### Book

#### Reference 1 — p. 30

**Summary:** A transport has a combat value of 0 and cannot fire in either fire step, even though
it can be part of an attack or defense. Transports may not attack in a sea battle unless
accompanied by at least one unit with an attack value.

**Exact quote:**

> Transports
> Cost: 7
> Attack: 0
> Defense: 0
> Move: 2
>
> Unit Characteristics
> No Combat Value: Even though a transport can attack or defend, either alone or with other units, it has a combat value of 0. This means that a transport cannot fire in the attacking units' or the defending units' fire steps. Transports may not attack in a sea battle without being accompanied by at least one unit with an attack value.

## Transport cargo capacity is one land unit plus one additional infantry, and transports are chosen last as a casualty

**Fit:** match

### Engine

**Capacity.** The transport's cargo profile is two slots: one restricted to infantry only
(`max: 1`), one open to any land unit — infantry, artillery, tank, or AAA — (`max: 1`). That is the
engine's encoding of "any one land unit, plus one additional infantry": a full load is either two
infantry, or one infantry plus one of {artillery, tank, AAA}, verified directly by the unit tests
`accepts_two_infantry_on_transport_layout` and `accepts_infantry_plus_tank`, with
`rejects_two_tanks` confirming the second slot can't be used to stack a second non-infantry unit.
Industrial complexes are a `structures` catalog entity, never a `units` entry, so they are outside
every `UnitFilter` by construction — a transport cannot carry one, with no special-case exclusion
needed.

**Chosen Last.** The transport is the only 1942 unit (besides the catalog's generic mechanism being
available to any unit) carrying `LastCasualty`. `validate_last_casualties_last` rejects a casualty
selection that removes a `LastCasualty` unit while any non-`LastCasualty` unit remains eligible —
matching "Transports can only be chosen as a casualty if there are no other eligible units," and
correctly accounting for the fact that damaging (not yet destroying) a `SustainDamage` battleship
still leaves it on the board as an eligible unit that blocks transport casualties, per the book's
"Normally this will occur when only transports are left, but it can also occur under other
circumstances" and the comment on `validate_last_casualties_last`.

### Code

- `config/components/1942/base.json` — unit `11` cargo layout (see "Transports can carry only land
  units" above); abilities also include `{"ability":"LastCasualty"}`, `{"ability":"MoveLoading"}`
- `engine/src/domain/stack/cargo.rs` — `layout_matches`/`try_slots`, tests
  `accepts_two_infantry_on_transport_layout`, `accepts_infantry_plus_tank`, `rejects_two_tanks`,
  `accepts_single_infantry_partial_load`
- `engine/src/action/combat/casualties/validate.rs` — `validate_last_casualties_last`

### Book

#### Reference 1 — p. 30

**Summary:** A transport can carry land units belonging to you or friendly powers. Capacity is any
one land unit, plus one additional infantry — a full transport carries either two infantry, or a
tank/artillery/AAA plus an infantry. It cannot carry an industrial complex. Cargo cannot attack or
defend at sea and is destroyed with its transport.

**Exact quote:**

> Carry Land Units: A transport can carry land units belonging to you or to friendly powers. Its capacity is any one land unit, plus one additional infantry. Thus, a full transport may carry either two infantry or a tank, an artillery, or an antiaircraft artillery unit plus an infantry. A transport cannot carry an industrial complex. Land units on a transport are cargo; they cannot attack or defend while at sea and are destroyed if their transport is destroyed.

#### Reference 2 — p. 30

**Summary:** Transports can only be chosen as a casualty when no other eligible unit remains — most
often when only transports are left, but not exclusively.

**Exact quote:**

> Chosen Last: Transports can only be chosen as a casualty if there are no other eligible units. Normally this will occur when only transports are left, but it can also occur under other circumstances. For example, fighters attacking transports and submarines will hit the transports because they cannot hit the submarines without an attacking destroyer present.

---

## Notes

- **Scope.** This doc covers pp. 27–30's unit-profile content that is not already captured, by
  name, in the territory-status survey
  (`/root/.claude/uploads/14899fcc-4994-538a-a162-230a17038791/5572fa1e-territory-status-1942.md`).
  Deferred to that doc, and not re-derived here:
  - "Land has three conditions; sea zones have two" (the friendly/hostile/neutral and
    friendly-sea/hostile-sea taxonomy itself, including the warship/surface-warship status
    language)
  - "Enemy submarines and transports do not make a sea zone hostile" / "Sea units that already
    share a zone with the enemy" (submarines' and transports' "Does Not Block Enemy Movement" /
    "Doesn't Block Enemy Movement")
  - "Submarines treat hostile sea zones as friendly unless a destroyer is present" (Surprise
    Strike, Submersible, and Treat Hostile Sea Zones as Friendly themselves, and the destroyer's
    cancellation of them)
  - "Transports load in friendly seas and offload by phase" (loading, offloading, bridging,
    allied-transport load/carry/unload staging)
  - "Amphibious assaults go into hostile land; the sea may start hostile" (the transport's
    hostile-territory-offload exception)
- **Bombardment sequence.** This doc verifies only that battleships and cruisers are correctly
  flagged bombardment-eligible in the catalog (`bombard_attack()` / `Bombard` ability). The
  sequence itself — selection, per-sea unload cap, min-arrived check, firing order, and the
  interaction with disengaged/ignored-submarine seas — belongs to the amphibious-assault audit doc.
- **Defenseless Transports.** The "transport has no combat value" stat and the "needs a
  companion with an attack value" gate for attacking a submarine/transport-only sea zone are
  verified here from the unit's own profile paragraph. The general-combat doc's "Defenseless
  Transports" coverage (if any) is the place for broader casualty-selection and sea-battle-sequence
  interactions beyond this unit-profile scope.
- 1942 Second Edition's own rulebook, not other AA editions, was used to confirm the battleship
  2-hit mechanic actually exists in this edition (p. 27, "Two Hits to Destroy") before checking the
  engine's `SustainDamage` implementation against it.
- Quotes are from a `pdftotext` extract of the printed 1942 2e rulebook
  (`/tmp/aa1942.txt` / `/tmp/claude-0/-home-user-axis/14899fcc-4994-538a-a162-230a17038791/scratchpad/rulebook_pages/page_{27,28,29,30}.txt`
  at generation time). Wording is verbatim aside from whitespace normalization.
