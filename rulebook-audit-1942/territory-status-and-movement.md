# Territory status and movement in 1942 Second Edition

Durable write-up of the territory-status survey, re-verified against a later engine commit and
extended with movement-mechanics rules from pages 11–13 and 20 that the original survey's tighter
scope left out. Rules are grouped by subject rather than by each printed repetition.

| | |
| --- | --- |
| Edition | Axis & Allies 1942 Second Edition (printed rulebook) |
| Engine baseline | `cc2cd119d39f64ac4d2f8183834d8b6da5efc429` |
| Rules | 22 (18 carried forward from the prior audit, all re-verified as `match`; 4 added — see Part B in Notes) |
| Book references | 99 |

Each rule has:

- **Engine** — how the axis-engine implements it.
- **Code** — indexed paths / symbols, current as of the baseline commit above.
- **Book** — for each printed reference: a short **Summary** (paraphrase) plus an **Exact quote** (verbatim from the rulebook text extract; whitespace normalized from PDF extraction).

## Contents

- [Land has three conditions; sea zones have two](#land-has-three-conditions-sea-zones-have-two)
- [Neutral territories are impassable and never change hands](#neutral-territories-are-impassable-and-never-change-hands)
- [Combat movement ends in a hostile space](#combat-movement-ends-in-a-hostile-space)
- [Land and sea units may cross friendly spaces and must stop in hostile ones](#land-and-sea-units-may-cross-friendly-spaces-and-must-stop-in-hostile-ones)
- [Enemy submarines and transports do not make a sea zone hostile](#enemy-submarines-and-transports-do-not-make-a-sea-zone-hostile)
- [Sea units that already share a zone with the enemy](#sea-units-that-already-share-a-zone-with-the-enemy)
- [Air moves through hostile spaces and lands in friendly ones](#air-moves-through-hostile-spaces-and-lands-in-friendly-ones)
- [Amphibious assaults go into hostile land; the sea may start hostile](#amphibious-assaults-go-into-hostile-land-the-sea-may-start-hostile)
- [Tanks may blitz an unoccupied hostile territory](#tanks-may-blitz-an-unoccupied-hostile-territory)
- [Transports load in friendly seas and offload by phase](#transports-load-in-friendly-seas-and-offload-by-phase)
- [Submarines treat hostile sea zones as friendly unless a destroyer is present](#submarines-treat-hostile-sea-zones-as-friendly-unless-a-destroyer-is-present)
- [Noncombat movement stays in friendly spaces, with air and submarine exceptions](#noncombat-movement-stays-in-friendly-spaces-with-air-and-submarine-exceptions)
- [New units can enter a hostile sea; factories must be yours since turn start](#new-units-can-enter-a-hostile-sea-factories-must-be-yours-since-turn-start)
- [Only surviving land units capture a hostile territory](#only-surviving-land-units-capture-a-hostile-territory)
- [Attackers retreat to one friendly space they came through](#attackers-retreat-to-one-friendly-space-they-came-through)
- [Friendly powers share spaces and do not attack each other](#friendly-powers-share-spaces-and-do-not-attack-each-other)
- [Liberating a friendly power's original territory gives it back](#liberating-a-friendly-power-s-original-territory-gives-it-back)
- [Canals need friendly control of the land gates](#canals-need-friendly-control-of-the-land-gates)
- [All combat movement is declared and resolved as one simultaneous action](#all-combat-movement-is-declared-and-resolved-as-one-simultaneous-action)
- [Units that moved or fought in Combat Move cannot move again in Noncombat Move](#units-that-moved-or-fought-in-combat-move-cannot-move-again-in-noncombat-move)
- [Each phase gives land and sea units a fresh move value; air carries its budget across both movement phases](#each-phase-gives-land-and-sea-units-a-fresh-move-value-air-carries-its-budget-across-both-movement-phases)
- [Leaving a territory does not surrender control of it](#leaving-a-territory-does-not-surrender-control-of-it)

## Land has three conditions; sea zones have two

**Fit:** match

### Engine

Friendly land is your alliance. Hostile land is an enemy power. Unowned land is neither, which is neutral. Sea friendly is the complement of sea hostile. Hostile sea is an enemy unit that is not Passive. In the 1942 catalog that is every sea unit except the submarine and the transport, so it is a surface warship. An enemy aircraft in a sea zone is on an enemy carrier, and that carrier is already a surface warship.

### Code

- `engine/src/domain/territory_status.rs` — `is_territory_hostile`, `is_territory_friendly`, `is_territory_attackable` (unchanged signatures/logic)
- `engine/src/domain/state/mod.rs` — forwards the same helpers (moved from the old single-file `domain/state.rs` to a `domain/state/` module; no behavior change)
- `engine/src/queries.rs` / `engine/src/wasm.rs` — `is_territory_hostile_json` / `is_territory_friendly_json` / `is_territory_attackable_json` and their `WasmQueries` wrappers, same JSON-in/JSON-out shape as before

### Book

#### Reference 1 — p. 8

**Summary:** Friendly: controlled by you or a friendly power. Hostile: controlled by an enemy power. Neutral: controlled by no power, and control never changes.

**Exact quote:**

> All territories exist in one of three conditions: Friendly: Controlled by you or a friendly power (one on your side). Hostile: Controlled by an enemy power (one on the opposing side). Neutral: Not controlled by any power. Control of neutral territories never changes.

#### Reference 2 — p. 8

**Summary:** Sea zones are friendly or hostile. Friendly means no enemy surface warships. Hostile means enemy surface warships. Submarines and transports do not count.

**Exact quote:**

> Sea zones are either friendly or hostile. Friendly sea zones contain no enemy surface warships. Hostile sea zones contain enemy surface warships (this does not include enemy submarines and transports).

#### Reference 3 — p. 30

**Summary:** For the status of a sea zone, submarines and transports are ignored.

**Exact quote:**

> for purposes of determining the status of a sea zone, submarines and transports are ignored.

## Neutral territories are impassable and never change hands

**Fit:** match

### Engine

Impassable is the movement restriction: units cannot enter, pass through, or fly over those territories. They have no income. They never change hands because nothing can enter them. The Neutral trait does not need a second check. The optional Turkish straits closure is under canals.

### Code

- `engine/src/action/movement/path.rs` — `validate_territory_passable` (renamed from `check_territory_passable`; same early `TerritoryTrait::Impassable` rejection ahead of the domain match, so it still applies to every domain including air)
- `config/components/1942/base.json` — neutrals marked `Impassable` and `Neutral` (component moved from the old `engine/config/aa_1942.json`, which no longer exists — config now lives under the top-level `config/` library described in `CLAUDE.md`)
- `config/components/1942/turkish_straits.json` + `config/profiles/1942.json` (slot `turkish_straits`, default `off`) — optional Turkish Straits canal component (see Canals)

### Book

#### Reference 1 — p. 8

**Summary:** Spaces without a power emblem are neutral and aligned with no power.

**Exact quote:**

> Neutral territories (such as Turkey, Mongolia, or Sahara) do not have any power's emblem on them.

#### Reference 2 — p. 8

**Summary:** Control of neutral territories never changes.

**Exact quote:**

> Control of neutral territories never changes.

#### Reference 3 — p. 9

**Summary:** Neutrals such as Turkey, Mongolia, and Sahara are impassable. You cannot attack them, move through them, or move over them with air. They have no income.

**Exact quote:**

> They represent areas that are impassable for political or geographical reasons. You cannot attack neutral territories, move through them, or move over them with air units. Neutral and impassable territories do not have income values.

#### Reference 4 — p. 9

**Summary:** Optional: no sea unit may enter or leave sea zone 16, the Turkish straits.

**Exact quote:**

> No sea units may move into or out of sea zone 16, however, air units may move through this sea zone freely.

#### Reference 5 — p. 11

**Summary:** Units cannot move into or through neutral territories.

**Exact quote:**

> Units cannot move into or through neutral territories.

## Combat movement ends in a hostile space

**Fit:** match

### Engine

A land or sea combat destination must be hostile or attackable. Air must find a non-submarine enemy unit. Moving into a submarine-or-transport-only sea to attack it is allowed, and that zone is not hostile. A tank that blitzed may end in friendly land. Leaving a hostile sea (enemy surface warships) may end in a non-combat destination (escape). Bombard-capable ships and assaulting transports may Travel into a non-hostile sea that is part of an amphibious assault (bombard arrivals capped by unload count; transport paths must include a hostile-land unload).

### Code

- `engine/src/action/movement/path.rs` — `is_valid_travel_destination` (hostile/attackable dest, `via_blitz` friendly end, hostile-sea escape)
- `engine/src/action/movement/combat.rs` — `validate_combat_move` (renamed/reshaped from the old `plan_assault_moves`; now a per-move validator called once per order in the batch, taking `&GameState` + the sibling batch context instead of separate board/phase params)
- `engine/src/action/movement/combat.rs` — amphibious from sea (`!unit_move.traveled() && is_amphbious_hostile_unload_move(...)`)
- `engine/src/action/movement/combat.rs` — `is_uncontested_bombard_travel`
- `engine/src/action/movement/combat.rs` — `is_uncontested_amphibious_transport_travel`

### Book

#### Reference 1 — p. 11

**Summary:** During Combat Move, movement must end in a hostile space, with a few exceptions. Entering a hostile territory is combat movement whether or not it is occupied.

**Exact quote:**

> all movement must end in a hostile space, with a few exceptions (see below). Movement into a hostile territory counts as a combat movement whether that space is occupied or not. Additional movement that does not end in a hostile space occurs during the Noncombat Move phase (phase

#### Reference 2 — p. 11

**Summary:** Move into as many hostile territories and sea zones as you wish, including the same hostile space from different origins.

**Exact quote:**

> Move as many of your units into as many hostile territories and sea zones as you wish. You can move into a single hostile space from different spaces, as long as each moving unit can reach that space with a legal move.

#### Reference 3 — p. 11

**Summary:** You may move through friendly spaces, but you cannot end in a friendly space except for four cases: a blitz, an amphibious assault from an uncontested sea, an escape from an enemy-occupied sea, or an attack on submarines and/or transports in a sea zone that is not hostile.

**Exact quote:**

> However, units cannot end their movement in friendly spaces during the Combat Move phase except in four instances: Tanks that have blitzed through an unoccupied hostile space (see "Special Combat Movement: Tanks and Blitzing", page 13); Sea units that will be participating in an amphibious assault from an uncontested sea zone; Units moving from an enemy-occupied sea zone to escape combat as their combat move (see "Sea Units Starting in Enemy-Occupied Sea Zones", page 12); Units moving into a sea zone containing only enemy submarines and/or transports in order to attack those units. (Remember that such a sea zone is not considered hostile.)

#### Reference 4 — p. 11

**Summary:** Most land and sea units stop when they enter a hostile space. A move of 2 can be friendly then hostile, or only hostile.

**Exact quote:**

> Most units must stop when they enter a hostile space. Thus, a unit with a move value of 2 could move into a friendly space and then a hostile space, or just into a hostile space.

#### Reference 5 — p. 13

**Summary:** A transport in an amphibious assault must end in a friendly sea zone, or one that could become friendly after sea combat, from which it can conduct the assault.

**Exact quote:**

> A transport that is part of an amphibious assault must end its movement in a friendly sea zone (or one that could become friendly as result of sea combat) from which it can conduct the assault. However, a transport is no

## Land and sea units may cross friendly spaces and must stop in hostile ones

**Fit:** match

### Engine

Friendly land and a non-hostile sea can be crossed. A hostile intermediate stops land units and sea units without SubnauticalMovement. The destination may still be hostile. Air is not stopped by a hostile space. Submarine pass-through is SubnauticalMovement (see that rule).

### Code

- `engine/src/action/movement/path.rs` — `validate_territory_passable` (renamed from `check_territory_passable`; same behavior, now folds the SubnauticalMovement hostile-sea exception into the same function rather than a separate check)
- `engine/src/action/movement/path.rs` — hostile intermediates → `MovementError::PassedHostileTerritory`
- `engine/src/action/movement/path.rs` — destination checked separately (may be hostile) via `is_valid_travel_destination`

### Book

#### Reference 1 — p. 11

**Summary:** You can move units through friendly spaces en route to hostile spaces.

**Exact quote:**

> You can move units through friendly spaces en route to hostile spaces during this phase. H

#### Reference 2 — p. 11

**Summary:** Land units must end their movement when they encounter a hostile territory. Blitzing tanks are the exception.

**Exact quote:**

> Land units must end their movement when they encounter a hostile territory. (Blitzing tanks are an exception — see page 13.)

#### Reference 3 — p. 11

**Summary:** Sea units must end their movement when they encounter a hostile sea zone.

**Exact quote:**

> Sea units must end their movement when they encounter a hostile sea zone.

#### Reference 4 — p. 27

**Summary:** Sea units cannot move through hostile sea zones. If enemy units other than transports or submarines occupy a zone, it is hostile and your sea units stop and enter combat.

**Exact quote:**

> They cannot move through hostile sea zones. If enemy units other than transports or submarines occupy a sea zone, the sea zone is hostile and your sea units end their movement and enter combat. Submar

## Enemy submarines and transports do not make a sea zone hostile

**Fit:** match

### Engine

A zone that holds only enemy submarines or transports is friendly. Loading there is allowed. Land and sea units can still stop there to attack, because the zone is attackable. Noncombat movement can end there, because it is not hostile. Combat Move defaults to engaging Passive-only co-presence (pending battle); listing the sea in `disengaged_territories` opts out when every defender is Passive and attackers of the active power end there. Hostile seas (non-Passive defenders) cannot be disengaged. Some stacks may stop while others pass: only co-present attackers fight if the zone is not disengaged. `path.rs` still filters air Combat Move ends that hit only Submersible defenders (combat-hit overfitting, not status).

### Code

- `engine/src/domain/territory_status.rs` — sea hostile ignores Passive; attackable still sees Passive enemies
- `openapi/schemas/domain/CombatMoveOrders.yaml` — `disengaged_territories`
- `openapi/schemas/domain/TurnHistory.yaml` — `disengaged_territories`
- `engine/src/domain/state/mod.rs` — `is_battle_contested` (default engage; suppress when disengaged)
- `engine/src/action/movement/combat.rs` — `validate_disengaged_territories`
- `engine/tests/disengage_territories.rs`

### Book

#### Reference 1 — p. 8

**Summary:** Hostile sea zones contain enemy surface warships. This does not include enemy submarines and transports.

**Exact quote:**

> Hostile sea zones contain enemy surface warships (this does not include enemy submarines and transports). Neutral T

#### Reference 2 — p. 11

**Summary:** An enemy submarine and/or transport does not block movement, and does not prevent loading or offloading, with one transport exception.

**Exact quote:**

> An enemy submarine and/or transport does not Sea units must end their movement when they encounter a hostile block any of your units' movement, nor does it sea zone. The destroyer must stop in zone 31, however, the submarine prevent loading or offloading in that sea zone (with can pass through safely since the enemy unit is not a destroyer. one exception—see "Special Combat Movement: Transports", page 13). As the moving player, you have the option of attacking an enemy submarine and/or transport that shares a sea zone with you. However, if you choose to make such an attack with a unit, that unit must end its movement in that sea

#### Reference 3 — p. 11

**Summary:** You may attack those units, but then the attacker must stop and must attack all of them. You cannot attack some and ignore others. Some of your units may stop while others continue.

**Exact quote:**

> you must either attack all enemy submarines and transports in the sea zone, or you must ignore all of them. You may not attack some enemy units and ignore others in the same sea zone. It is possible that some of your units may stop to attack while others continue moving through t

#### Reference 4 — p. 11

**Summary:** A combat move into a sea zone that contains only enemy submarines and/or transports is allowed, and that zone is not hostile.

**Exact quote:**

> Units moving into a sea zone containing only enemy submarines and/or transports in order to attack those units. (Remember that such a sea zone

#### Reference 5 — p. 12

**Summary:** Sharing a sea zone with only enemy submarines and/or transports is a friendly sea zone.

**Exact quote:**

> sharing a sea zone with only enemy submarines and/or transports (a friendly sea zone) and you want t

#### Reference 6 — p. 30

**Summary:** A sea zone that contains only enemy transports does not stop sea movement. Sea units may also end noncombat movement there.

**Exact quote:**

> for purposes of determining the status of a sea zone, submarines and transports are ignored.

## Sea units that already share a zone with the enemy

**Fit:** match

### Engine

Loading checks the sea the transport is in, so a hostile starting zone cannot be the load zone. Units that moved cannot move again in noncombat. Leaving a hostile sea (enemy surface warships) may end Combat Move in a non-combat destination. Sharing a Passive-only sea: ignore via `disengaged_territories` (normal combat movement), or leave the list empty to engage; hostile seas cannot be disengaged.

### Code

- `engine/src/action/movement/path.rs` — the hostile-sea-escape check (`origin.kind == Sea && state.is_territory_hostile(origin, power)`) is now an inline `valid_hostile_sea_escape` local inside `is_valid_travel_destination`, not a separate named function; same condition as before
- `engine/src/action/movement/load.rs` — `MovementError::LoadInNonFriendlySea`
- Combat Move `disengaged_territories` — Passive-only ignore (default engage)
- Moved stacks — cannot move again in Noncombat Move (generalized beyond sea units — see [Units that moved or fought in Combat Move cannot move again in Noncombat Move](#units-that-moved-or-fought-in-combat-move-cannot-move-again-in-noncombat-move))

### Book

#### Reference 1 — p. 12

**Summary:** If you share a friendly sea zone with only submarines and/or transports and you ignore them, normal combat movement applies.

**Exact quote:**

> If your units are sharing a sea zone with only enemy submarines and/or transports (a friendly sea zone) and you want to ignore them, the normal rules for combat movement apply

#### Reference 2 — p. 12

**Summary:** If the zone is hostile, or you are attacking the submarines and/or transports, each unit must remain and fight, leave and fight elsewhere, leave and return to fight, or leave and not fight.

**Exact quote:**

> if they are sharing a sea zone with enemy surface warships (a hostile sea zone), or you are attacking enemy submarines and/or transports there, each of your units must do one of the following: • Remain in the sea zone and conduct combat, • Leave the sea zone, load units if desired, and conduct combat elsewhere, • Leave the sea zone, either to load units or to establish a retreat route, and return to the same sea zone to conduct combat

#### Reference 3 — p. 12

**Summary:** You can load only in friendly sea zones. If this zone is hostile, load elsewhere.

**Exact quote:**

> you can only load units in friendly sea zones, so if this sea zone is hostile, you must load them elsewhere. Once

#### Reference 4 — p. 12

**Summary:** Once these sea units have moved or fought, they cannot move in Noncombat Move.

**Exact quote:**

> Once these sea units have moved and/or participated in combat, they cannot move or participate in the Noncombat Move phase of the turn.

## Air moves through hostile spaces and lands in friendly ones

**Fit:** match

### Engine

Air pathing does not treat hostile land or sea as blocked. A combat air move must keep enough fuel to reach a landing. Legal landings are alliance land held since the start of the turn, or a carrier with room, including a carrier in a hostile sea. Land captured this turn is not an air landing, because it was hostile at turn start. Defending fighters that cannot safely remain where they are (carrier destroyed, or otherwise stranded on the board) get a one-space StrandedAircraftLanding before the active player's Noncombat Move; same-sea friendly carrier capacity restows and can skip the phase; unlanded stranded fighters are destroyed. Multiple defending powers each act in catalog order. SBR escort/interceptor combat is a separate feature; once those fighters exist as free stacks, stranded landing applies without a turn-history marker. A fighter may spend its entire move attacking a sea zone if a carrier can be there to receive it, and a carrier's own fighters can land on it in whichever phase the carrier finishes moving in — both covered by the same reachability check used for ordinary air landing.

### Code

- `engine/src/action/movement/path.rs` — air intermediates always passable (`validate_territory_passable`'s `UnitDomain::Air => Ok(())` arm)
- `engine/src/action/movement/air_landing.rs` — `is_ally_land_landing_zone`
- `engine/src/action/movement/air_landing.rs` — `is_acc_landing_zone`
- `engine/src/action/movement/air_landing.rs` — `validate_air_combat_landing_reachable` (checks a full-move-value landing on a potential carrier, matching the p.12 fighter example)
- `TurnPhase::StrandedAircraftLanding` — openapi + `engine/src/action/movement/stranded.rs`
- Stranded detection — board-based (friendly land / ACC capacity)

### Book

#### Reference 1 — p. 11

**Summary:** Air units can move through a hostile space as if it were friendly.

**Exact quote:**

> Air units can move through a hostile space as if it were friendly.

#### Reference 2 — p. 12

**Summary:** A bomber cannot spend its whole move reaching a hostile space. It must save enough movement to reach a friendly territory. A fighter may spend its whole move on a sea attack only if a carrier can be there to land on.

**Exact quote:**

> An air unit that moves in the Combat Move phase must generally reserve part of its move value for the Noncombat Move phase, at which point it must return to a safe landing spot using its remaining movement. An air unit's movement in any complete turn is limited to its total move value. Thus, a bomber with a move value of 6 cannot move six spaces to get to a hostile space. It must save enough movement points to get to a friendly t

#### Reference 3 — p. 14

**Summary:** A bomber that strategic-bombs must return to a friendly territory in Noncombat Move.

**Exact quote:**

> Strategic Bombing Raids. . . . . . . . . . . . . . . . . . . . . . . . . . . . . . Amphibious Assaults. . . . . . . . . . . . . . . . . . . . . . . . . . . . . . . . . General Combat. . . . . . . . . . . . . . . . . . . . . . . . . . . . . . . . . . . . . Multinational Forces. . . . . . . . . . . . . . . . . . . . . . . . . . . . . .

#### Reference 4 — p. 14

**Summary:** If a defending interceptor's territory is captured, it may move one space to a friendly territory or friendly carrier during Noncombat Move, before the acting player moves.

**Exact quote:**

> fighter interceptors whose original territory is now under enemy control. These fighters are allowed movement of up to one space to find a friendly territory or carrier on which to land. If no landing space can be found, they are lost. This movement occurs before the ac

#### Reference 5 — p. 20

**Summary:** Only air units and submarines can move through hostile spaces in noncombat.

**Exact quote:**

> Only air units and submarines can move through hostile spaces during this phase. Stranded

#### Reference 6 — p. 20

**Summary:** Bombers and fighters land in territory that was friendly at the start of the turn. They cannot land in territory that was hostile at the start, including territory just captured.

**Exact quote:**

> Bombers and fighters can land in any territory that was friendly at the start of the current turn.

#### Reference 7 — p. 20

**Summary:** A fighter may land in a hostile sea zone adjacent to your industrial complex if you will mobilize a carrier there.

**Exact quote:**

> A fighter can land in a sea zone (even a hostile one) that is adjacent to an industrial complex you own if you will be mobilizing an aircraft carrier that you previou

#### Reference 8 — p. 20

**Summary:** Stranded defending fighters (carrier destroyed, or interceptors whose home is enemy-held) land up to one space before the acting player's noncombat moves.

**Exact quote:**

> Stranded defending fighters also land during this phase. These are carrier fighters whose aircraft carrier has been destroyed in combat or fighter interceptors whose original territory is now under enemy control. These fighters are allowed movement of up to one space to find a friendly territory or carrier on which to land. If no lan

#### Reference 9 — p. 25

**Summary:** Fighters and bombers land only in friendly territories, or fighters on friendly carriers. They move through hostile territories and sea zones as if friendly.

**Exact quote:**

> Air units can move through hostile territories and sea zones as if they were friendly. However, they are exposed to antiaircraft fire during combat whenever they attack a hostile territory that contains an antiaircraft a

#### Reference 10 — p. 26

**Summary:** A defending carrier fighter whose carrier is destroyed must land on another friendly carrier in the same sea, move one space to friendly land/island/carrier, or be destroyed, before the acting player's noncombat moves.

**Exact quote:**

> carrier fighters whose aircraft carrier has been destroyed in combat or fighter interceptors whose original territory is now under enemy control. These fighters are allowed movement of up to one space to find a friendly territory or carrier on which to land. If no landi

#### Reference 11 — p. 12

**Summary:** A fighter may spend its whole four-space move attacking a sea zone instead of reserving movement, but only if a carrier could be there to receive it by the end of Mobilize New Units.

**Exact quote:**

> A fighter can move its full four spaces to attack in a sea zone instead of saving movement, but only if a carrier could be there for it to land on by the conclusion of the Mobilize New Units phase.

#### Reference 12 — p. 13

**Summary:** A carrier lets friendly fighters land on it in whichever sea zone it finishes its move, whether it moved during Combat Move or Noncombat Move.

**Exact quote:**

> Whether it moves during the Combat Move or Noncombat Move phase, an aircraft carrier allows friendly fighters to land on it in the sea zone where it finishes its move.

## Amphibious assaults go into hostile land; the sea may start hostile

**Fit:** match

### Engine

Combat unload requires hostile land, so neutral land is rejected. A combat-move load or unload must include that hostile unload, and a path can unload only once. Contested invading seas are fought before the land battle. A transport may move into a hostile sea and unload, or Travel into an uncontested sea and unload for the assault. The unload may be declared while a contested sea is still hostile. Bombard ships may also Travel into an uncontested assault sea (arrival capped by unload count). Passive-only defenders in the assault sea: default engage fights the sea step (blocks shore bombardment); listing the sea in `disengaged_territories` skips that sea battle so bombardment can proceed. Disengaging a sea that still has enemy Submersible units requires a warship of the attacking power in that sea at end of Combat Move (own sub counts; own transport and ally ships do not); transports-only ignore needs no warship. If sea units withdraw, overland and air units still designated for that land remain contested there, so land combat opens without a separate forced-one-round rule.

The per-move escort gate (`validate_escort_for_move`, called while validating each Combat Move order against live board positions) is now the primary enforcement of the warship-escort requirement; the older whole-batch `validate_amphibious_ignored_sub_warship` check still exists but now runs only as a post-commit `debug_assert!` sanity check rather than a user-facing `Result`. Both paths agree in the current test suite (`engine/tests/disengage_territories.rs`), so this is a reshaping, not a behavior change.

### Code

- `engine/src/action/movement/load.rs` — `validate_unload_step` requires hostile land in `TurnPhase::CombatMove` (`MovementError::UnloadToNonHostileInCombat`); `validate_only_one_unload_per_path` (renamed from `validate_unloading_to_hostile_land`'s one-unload check)
- `engine/src/action/movement/combat.rs` — uncontested transport/bombard Travel (`is_uncontested_bombard_travel`, `is_uncontested_amphibious_transport_travel`)
- `engine/src/action/movement/combat.rs` — `CombatMoveOrders::disengaged_territories`
- `engine/src/action/movement/combat.rs` — `validate_escort_for_move` (primary, per-move) and `validate_amphibious_ignored_sub_warship` (backstop `debug_assert!`), both gated on sea ∧ `!is_1942_transport`
- `engine/src/domain/state/mod.rs` — `is_battle_contested` / invading seas
- `engine/src/domain/catalog/defs.rs` — `UnitDef::is_1942_transport`
- `engine/tests/disengage_territories.rs`

### Book

#### Reference 1 — p. 12

**Summary:** An amphibious assault offloads into a coastal territory or island. The sea zone may be friendly or hostile. If hostile, sea combat must make it friendly before the assault.

**Exact quote:**

> Moving transports and their cargo into a sea zone from which you plan to make an amphibious assault counts as a combat move, even if there are no defending surface warships there. This is also true of any battleships and/or cruisers that will support the assault. During the Conduct Combat phase, you Amphibious assault movement occurs during the Combat Move phase. After your can only launch amph

#### Reference 2 — p. 12

**Summary:** Moving transports and cargo into the assault sea is a combat move even when no defending surface warships are there. The same is true of bombarding ships.

**Exact quote:**

> even if there are no defending surface warships there. This is also true of any battleships and/or cruisers that will support the assault.

#### Reference 3 — p. 12

**Summary:** In the example, the battleship must clear the hostile sea zone so the transport can offload. Submarines and transports could be ignored or fought.

**Exact quote:**

> If there had been only defending submarines and/or transports, the attacking U.S. player could have ignored those units, or could have If an amphibious assault involves a sea

#### Reference 4 — p. 13

**Summary:** A transport that loaded in Combat Move must offload into a hostile territory for an amphibious assault, or retreat during the sea combat. It must end in a friendly sea zone, or one that could become friendly.

**Exact quote:**

> If a transport loads land units during the Combat Move phase, it must offload those units to attack a hostile territory as part of an amphibious assault during the Conduct Combat phase, or it must retreat during the sea combat step of the amphibious assault sequence while attempting to do so. A transport that is part of an amphibious assault must e

#### Reference 5 — p. 13

**Summary:** A transport cannot offload for an assault in a sea zone with ignored enemy submarines unless a warship of the attacking power is also there.

**Exact quote:**

> a transport is not allowed to offload land units for an amphibious assault in a sea zone containing one or more ignored enemy submarines unless at least one warship belonging to the attacking power is also present in the

#### Reference 6 — p. 15

**Summary:** Sea combat happens if defending surface warships are present. Only submarines and/or transports may be ignored or fought.

**Exact quote:**

> Step 1. Sea Combat: If there are defending surface warships, sea combat occurs. If there are only defending submarines and/or transports, the attacker can choose to ignore those units or conduct sea c

#### Reference 7 — p. 15

**Summary:** Land combat waits until the sea zone is cleared, except for transports and submarines that submerged.

**Exact quote:**

> Land combat can only take place if there was no sea battle or the sea zone has been cleared of all defending enemy units except transports and submarines that submerged during the

#### Reference 8 — p. 15

**Summary:** Land units from one transport offload into a single hostile territory.

**Exact quote:**

> Any land units offloading from a single transport can only be offloaded into a single hostile territory. If no land uni

#### Reference 9 — p. 15

**Summary:** If the sea units withdraw, other units designated for the land attack (overland and air still on that land) still fight there — one round follows from combat commencing with those units present, not a separate forced-round rule.

**Exact quote:**

> If no land units (carried as cargo) survived the sea combat, or if the attacking sea units withdrew from the sea combat, then any other units that were designated to participate in the land attack (including air units) must still conduct one round of

#### Reference 10 — p. 27

**Summary:** Transports are not warships. Submarines are warships but not surface warships.

**Exact quote:**

> Transports are not part of the group called warships. Submarines are warships, but they are not surface warships. All

#### Reference 11 — p. 30

**Summary:** Amphibious assault is the only time a transport may offload into a hostile territory.

**Exact quote:**

> That is the only time a transport can offload into a hostile territory. During a

## Tanks may blitz an unoccupied hostile territory

**Fit:** match

### Engine

In combat move, a tank may pass through an empty hostile territory with no industrial complex, end in a friendly or hostile territory (including returning to its origin), and take control of each blitzed intermediate on commit with no pending battle there. A unit in that territory, including antiaircraft artillery, or an industrial complex, stops the blitz. Noncombat and infantry through empty enemy land remain rejected. `travel_search` does not yet enumerate friendly blitz ends (client waypoints / Trello follow-up); crafted paths still validate.

### Code

- `engine/src/action/movement/path.rs` — `is_blitzable_territory`
- `engine/src/action/movement/path.rs` — `is_valid_travel_destination(..., via_blitz)` allows friendly Combat Move end
- `engine/src/action/movement/path.rs` — `path_has_blitz_intermediate`
- `engine/src/action/movement/combat.rs` — `validate_combat_move` (renamed from `plan_assault_moves`) sets `via_blitz` from `path_has_blitz_intermediate`
- `engine/src/action/movement/commit.rs` — `capture_territory` on each blitzed intermediate (not the final dest)
- `allow_blitz` — Combat Move only (`validate_unit_move_travel_path(state, unit_move, true)` in `validate_combat_move`)

### Book

#### Reference 1 — p. 11

**Summary:** Tanks that have blitzed through an unoccupied hostile space may end a combat move in a friendly space.

**Exact quote:**

> Tanks that have blitzed through an unoccupied hostile space

#### Reference 2 — p. 13

**Summary:** A tank blitzes through an unoccupied hostile territory and may end in a friendly or hostile territory. The whole move is during Combat Move. It takes control of the first territory, then moves on. Enemy units, antiaircraft artillery, or an industrial complex stop the blitz.

**Exact quote:**

> A tank can "blitz" by moving through an unoccupied hostile territory as the first part of a move that can end in a friendly or hostile territory. The complete move must occur during the Combat Move phase. The tank establishes control of the first territory before it moves to the next. Place your control marker on the first territory and adjust the national production levels as you blitz. A tank that encounters enemy units, including antiaircraft

#### Reference 3 — p. 24

**Summary:** Unit profile repeats the blitz: unoccupied hostile, then a second territory that can be friendly or hostile, during Combat Move, taking control of the first.

**Exact quote:**

> blitzed through an unoccupied hostile space as if it was (see "Special Combat Movement: Tanks and Blitzing", page 13), friendly. • Sea units that will be part

## Transports load in friendly seas and offload by phase

**Fit:** match

### Engine

Loading checks the sea the transport is in, and that sea must be friendly. Own-power cargo must be an unmoved stack of the current power. Ally land units may board a same-alliance transport on the cargo owner's turn (guest Load only, no Travel), the owner moves on their turn, and the cargo owner Unloads on a later turn (guest Unload only; partial unload of active-power hold). Same-turn Load+Unload on a foreign transport is rejected. Combat unload requires hostile land. Noncombat unload requires friendly land (own or ally), including land captured earlier this turn; neutral and enemy coasts are rejected. A transport already in a hostile sea can still declare a combat unload, which is the assault before the sea is cleared. A path cannot unload twice. Bridging works when the sea is friendly and the transport does not travel.

### Code

- `engine/src/action/movement/load.rs` — load requires friendly sea (`validate_load_step`)
- `engine/src/action/movement/load.rs` — `MovementError::ForeignCargo` for non-active cargo on own-stack loads
- `engine/src/action/movement/load.rs` — `validate_carrier_control` (ally guest Load XOR Unload)
- `engine/src/action/movement/error.rs` — `MovementErrorAllyCarrierSameTurnLoadUnload`
- `engine/src/action/movement/load.rs` — `validate_unload_step`: combat unload → hostile land (`UnloadToNonHostileInCombat`); noncombat → friendly land (`UnloadToNonFriendlyInNoncombat`)
- `engine/src/action/movement/path.rs` — `validate_stack_ownership` (renamed from `check_stack_ownership`) → `validate_carrier_control`
- `engine/tests/allied_transport.rs`

### Book

#### Reference 1 — p. 12

**Summary:** Load only in friendly sea zones.

**Exact quote:**

> you can only load units in friendly sea zones, so if this se

#### Reference 2 — p. 13

**Summary:** A transport can load in any friendly sea zone along its route, including the zone it started in.

**Exact quote:**

> A transport can load units while in any friendly sea zone along its route, including the sea zone it started in. If a tr

#### Reference 3 — p. 13

**Summary:** If it meets hostile surface warships after it begins to move, not counting the zone it started in, its movement ends and it conducts sea combat.

**Exact quote:**

> If a transport encounters hostile surface warships (not enemy submarines and/or transports) AFTER it begins to move (not counting the sea zone it started in), its movement for that turn ends, and it m

#### Reference 4 — p. 20

**Summary:** In noncombat, transports can move to friendly coastal territories and load or offload, unless they already loaded, moved, offloaded, or fought.

**Exact quote:**

> transports). Neutral Territories Neutral territories (such as Turkey, Mongolia, or Sahara) do not have any power's emblem on them. They represent areas that are impassable for political or geographical reasons. You cannot attack neutral territories, move through them, or move over them with air units. Neutral and impassable territories do not have income values. Optional Rule: In order to maint

#### Reference 5 — p. 30

**Summary:** Load from territories in or adjacent to friendly sea zones the transport occupies, before, during, and after it moves.

**Exact quote:**

> transport can load cargo from one or two territories in or adjacent to friendly sea zones that it occupies before, during, and after it moves. A transport can pick up cargo, move one sea zone, pi

#### Reference 6 — p. 30

**Summary:** In noncombat, offload any number of units into a single friendly territory.

**Exact quote:**

> any number of units aboard can offload into a single friendly territory. Land units b

#### Reference 7 — p. 30

**Summary:** A transport cannot load or offload while in a hostile sea zone.

**Exact quote:**

> A transport cannot load or offload while in a hostile sea zone. Remember that hostile

#### Reference 8 — p. 30

**Summary:** Bridging: load and offload without leaving the friendly sea zone. One offload territory, then it cannot move, load, or offload again.

**Exact quote:**

> A transport can load and offload units without moving from the friendly sea zone it is in (this is known as "bridging"). Each such transport is still limited to its cargo capacity. It can offload in only one territo

## Submarines treat hostile sea zones as friendly unless a destroyer is present

**Fit:** match

### Engine

In combat and noncombat, a unit with SubnauticalMovement may cross or enter a hostile sea that has no enemy AntiSubmarine unit. Entering a sea with an enemy destroyer ends the path there (combat move opens combat; noncombat stops). Surface ships without the ability still cannot enter or cross hostile seas. Combat still suppresses Surprise Strike, Submersible, and air immunity when a destroyer is in the battle.

### Code

- `UnitAbilityTag::SubnauticalMovement` on Submarine (`suppressed_by` AntiSubmarine) — `config/components/1942/base.json` (+ `larry_harris.json` / `turkish_straits.json` optional layers)
- `engine/src/action/movement/path.rs` — `validate_territory_passable` allows hostile sea intermediates when SubnauticalMovement is active (no enemy ASW)
- `engine/src/action/movement/path.rs` — noncombat `is_valid_travel_destination` may end in hostile sea with that ability
- Destroyer sea — may be final hop but not intermediate

### Book

#### Reference 1 — p. 13

**Summary:** With no enemy destroyer, a submarine can move through a sea zone containing enemy warships. Entering a zone with an enemy destroyer in Combat Move ends its movement and starts combat.

**Exact quote:**

> If there are no enemy destroyers present, a submarine can move through a sea zone containing enemy warships without stopping. However, if a submarine enters a sea zone containing an enemy destroyer during the Combat Move phase, its movement ends imme

#### Reference 2 — p. 20

**Summary:** In noncombat, submarines can move through and into hostile sea zones, but must stop on entering a zone with an enemy destroyer.

**Exact quote:**

> Only air units and submarines can move through hostile spaces during this phase. Stranded

#### Reference 3 — p. 27

**Summary:** Submarines can pass through a hostile sea zone unless an enemy destroyer is present.

**Exact quote:**

> Submarines are an exception: They can pass through a hostile sea zone without stopping, unless there is an enemy destroyer present (see "Destroyers",

#### Reference 4 — p. 28

**Summary:** A destroyer cancels Treat Hostile Sea Zones as Friendly for an enemy submarine that moves into its zone. The submarine's movement ends.

**Exact quote:**

> A destroyer cancels the Treat Hostile Sea Zones as Friendly unit characteristic of any enemy submarine that moves into the sea zone with it. This means that the submarine must immediately end its movement, whether combat or noncombat, upon

#### Reference 5 — p. 29

**Summary:** Treat Hostile Sea Zones as Friendly: a submarine can move through enemy units in combat or noncombat, but an enemy destroyer ends the move. Ending a combat move in a hostile sea zone causes combat.

**Exact quote:**

> Treat Hostile Sea Zones as Friendly: A submarine can move through a sea zone that contains enemy units, either in combat or noncombat movement. However, if a submarine enters a sea zone containing an enemy destroyer, it must end its movement there. If it ends its combat move in a

## Noncombat movement stays in friendly spaces, with air and submarine exceptions

**Fit:** match

### Engine

Empty enemy land is hostile, so land cannot enter or cross it. Land can enter a territory captured earlier this turn. Air cannot land there. A sea zone with only enemy submarines or transports can be entered. Submarines (SubnauticalMovement) may move through and into hostile seas in noncombat, stopping if they enter a destroyer zone. Antiaircraft artillery can move in this phase and cannot combat-move.

### Code

- `engine/src/action/movement/path.rs` — noncombat destinations must not be hostile, except SubnauticalMovement may end in a hostile sea
- `engine/src/action/movement/path.rs` — air still flies through hostile intermediates
- `config/components/1942/base.json` — antiaircraft artillery has `UnitAbilityTag::NoCombatMovement`, so it is rejected only as a combat destination

### Book

#### Reference 1 — p. 11

**Summary:** Movement that does not end in a hostile space happens in Noncombat Move.

**Exact quote:**

> Additional movement that does not end in a hostile space occurs during the Noncombat Move phase (phase 4). Mo

#### Reference 2 — p. 20

**Summary:** Only air units and submarines can move through hostile spaces in this phase.

**Exact quote:**

> Only air units and submarines can move through hostile spaces during this phase. Stranded

#### Reference 3 — p. 20

**Summary:** A land unit can move into any friendly territory, including territories captured this turn. It cannot move into or through a hostile territory, even an empty enemy-controlled one. This is the only phase in which antiaircraft artillery can move.

**Exact quote:**

> A land unit can move into any friendly territory, including territories that were captured in the current turn. It cannot move into or through a hostile territory (not even one that contains no combat units but is enemy-controlled). Note, this is the only phase in which

#### Reference 4 — p. 20

**Summary:** A sea unit can move through friendly sea zones and cannot move into or through a hostile sea zone.

**Exact quote:**

> sea units are placed. Combat Forces Power Starting Income Color Take the plastic pieces that represent your power's

#### Reference 5 — p. 27

**Summary:** Sea units cannot move through hostile sea zones.

**Exact quote:**

> They cannot move through hostile sea zones. If enemy units o

## New units can enter a hostile sea; factories must be yours since turn start

**Fit:** match

### Engine

Only a factory you own, and have controlled since the start of the turn, can produce. An ally's factory, and one captured or bought this turn, cannot. New sea units can be placed in an adjacent sea even when it is hostile, and that placement does not start combat. New fighters may stow only on a carrier owned by the mobilizing power (existing or newly placed); an ally carrier's deck does not count. Movement-phase landing on allied carriers is unchanged (`CarrierStowPolicy::Allied`).

### Code

- `engine/src/domain/structure/mod.rs` — `MobilizationSite::at_location` (moved from the old single-file `domain/structure.rs`, and from a free `mobilization_site` function into this method) requires current-power ownership (`is_territory_owned_by`) and control at turn start (`turn_history.controlled_at_turn_start`)
- `engine/src/action/mobilization/mod.rs` — `valid_mobilize_destination` allows adjacent sea with no hostile check
- `engine/src/action/movement/air_carrier.rs` — sea fighter stow `CarrierStowPolicy::OwnPower`

### Book

#### Reference 1 — p. 21

**Summary:** You cannot use an industrial complex you captured or purchased this turn, or one controlled by a friendly power.

**Exact quote:**

> industrial complex controlled by a friendly power. For each industrial complex, you can mobilize only as many units as the IPC income value of the territory containing the industrial complex. This l

#### Reference 2 — p. 21

**Summary:** New sea units can enter a hostile sea zone. No combat occurs, because Conduct Combat is over.

**Exact quote:**

> hostile sea zone. No combat occurs because the Conduct Combat phase is over. Place fighters into t

#### Reference 3 — p. 21

**Summary:** Place fighters at your industrial complex, or on your carrier in an adjacent sea zone, even a hostile one. You cannot place a new fighter on a friendly power's carrier.

**Exact quote:**

> Place fighters into territories containing an industrial complex controlled by your power from the start of your turn, or on an aircraft carrier owned by your power in a sea zone (even a hostile one) adjacent to a territory with such an industrial complex. The aircraft carrier ma

#### Reference 4 — p. 23

**Summary:** You cannot place new units at an industrial complex owned by a friendly power. A liberated complex is used by the original controller on that power's next turn.

**Exact quote:**

> industrial complexes that occurs during a strategic bombing raid. One chip is placed under the industrial complex for each point of damage it receives. (See "Strategic Bombing Raids", page 14.) National Control Markers National control markers indicate status in the game. They mark conquered territories and indicate national production levels. T

## Only surviving land units capture a hostile territory

**Fit:** match

### Engine

Sea units do not capture. Air alone does not capture. Defending antiaircraft artillery in a taken territory is destroyed. Empty hostile land, or hostile land with only an industrial complex and/or antiaircraft artillery, is taken without a combat round when a land attacker survives. Capture is gated on `UnitDomain::Land` rather than an infantry/artillery/tank list; that is equivalent because antiaircraft artillery cannot move in Combat Move, so the only land attackers that can be present are infantry, artillery, and tanks.

### Code

- `engine/src/action/transition.rs` — `end_battle` captures when attacking land-domain unit survives and no defenders remain
- `engine/src/action/combat/trivial.rs` — defending AAA destroyed (`destroy_defending_aaa`), not captured
- `engine/src/action/combat/decision.rs` — `capture_territory`
- Antiaircraft artillery — cannot combat-move (`NoCombatMovement` ability; path.rs / noncombat-only)

### Book

#### Reference 1 — p. 16

**Summary:** Unoccupied hostile territories, or hostile territories with only industrial complexes and/or antiaircraft artillery, skip to Conclude Combat. Antiaircraft artillery still fires at attacking air, then those guns are removed.

**Exact quote:**

> Simply skip to step 7 (Conclude Combat) for each of these territories and remove any antiaircraft artillery units that may be in them. Step

#### Reference 2 — p. 18

**Summary:** If you win in a territory and have at least one surviving land unit, you take control. Otherwise it stays with the defender. Sea units cannot take control.

**Exact quote:**

> surviving land units there, you take control of it. Otherwise, it remains in the defender's control. (If all units on both sides were destroyed, the territory remains in the defender's control.) Sea units can't take control of a territory; they must stay at sea. If you have captured the territory. place your control marker on the territ

#### Reference 3 — p. 20

**Summary:** Antiaircraft artillery can move only in Noncombat Move.

**Exact quote:**

> this is the only phase in which antiaircraft artillery units can move.

#### Reference 4 — p. 23

**Summary:** Only infantry, artillery, and tanks can capture hostile territories.

**Exact quote:**

> Only infantry, artillery, and tanks can capture hostile territories. Land units

## Attackers retreat to one friendly space they came through

**Fit:** match

### Engine

Retreat destinations are adjacent territories an overland attacker actually came from. Seaborne units on the beach cannot retreat. Air stays in the contested space and lands in noncombat. A sea retreat destination must appear in the turn-start sea-friendly snapshot (no enemy surface warships then); a zone cleared earlier this turn is still illegal. Passive-only enemy presence at turn start remains friendly. Land destinations keep attack-source and adjacency only.

### Code

- `engine/src/action/combat/decision.rs` — `validate` (renamed from `validate_retreat`) and `validate_retreat_location` (the actual destination-legality check, also renamed), plus `legal_retreat_destinations` (unchanged name)
- `engine/src/domain/turn_history.rs` — `sea_friendly_at_turn_start` snapshot field; `sea_was_friendly_at_turn_start` accessor (both unchanged)
- `openapi/schemas/domain/TurnHistory.yaml` — `sea_friendly_at_turn_start`

### Book

#### Reference 1 — p. 18

**Summary:** The attacker retreats all attacking land and sea units to a single adjacent friendly space from or through which at least one of them moved. For sea units, that space must have been friendly at the start of the turn.

**Exact quote:**

> from or through which at least one of the original attacking land or sea units moved. In the case of sea units, that space must have been friendly at the start of the turn (if no such space exists, retreat is not possible). All such units must retreat together to the same territory or sea zone, regardless of where they came from. Retreating air units

#### Reference 2 — p. 15

**Summary:** Seaborne land units cannot retreat. Overland land units and aircraft can, and the overland units must retreat together to a territory at least one of them entered from.

**Exact quote:**

> Attacking seaborne units cannot retreat. Attacking overland land units and aircraft can retreat (between rounds of combat). All attacking overland land units must retreat together as a group. They can only retreat to a territory from which at least one of them entered the contest

## Friendly powers share spaces and do not attack each other

**Fit:** match

### Engine

Allied land is friendly, so it is not a combat destination. Units of the same alliance can share a territory. Only the current power moves on its turn. Allied ships are not defenders in your sea battle. Guest fighters stay aboard when your carrier moves, because only your own aircraft launch. A friendly transport can carry another power's land units across turns: guest Load on the cargo owner's turn, owner Travel on theirs, guest Unload later (not Load and Unload in one move).

### Code

- `is_territory_hostile` — other alliance (allied land not a combat destination)
- `BattleSide::defending` — other alliance
- `engine/src/action/movement/load.rs` — `MovementError::ForeignCargo` for own-stack loads
- `engine/src/action/movement/load.rs` — `validate_carrier_control` for three-step ally guest Load/Unload

### Book

#### Reference 1 — p. 11

**Summary:** Units from the same side can share territories, sea zones, and space on carriers and transports. Both powers must agree.

**Exact quote:**

> share territories, sea zones, and space when they on aircraft carriers and transports with encounter a

#### Reference 2 — p. 14

**Summary:** An Allied power cannot attack another Allied power, and an Axis power cannot attack another Axis power.

**Exact quote:**

> At no time can an Allied power attack another Allied power, or an Axis power attack another Axis power. 1. Strate

#### Reference 3 — p. 13

**Summary:** Guest fighters of a friendly power stay aboard as cargo if the carrier moves. They do not fight and die with the carrier.

**Exact quote:**

> Guest fighters belonging to a friendly power on board another power's carrier must remain on board as cargo if the carrier moves. They cannot take part in combat and are destroyed

#### Reference 4 — p. 19

**Summary:** Multinational forces defend together and cannot attack together. An ally's units in a sea battle do not participate and cannot be taken as losses.

**Exact quote:**

> Units on the same side can share a territory or sea zone, constituting a multinational force. Such forces can defend together, but they cannot attack together. (Other units belonging to a friendly power that occupy the same sea zone as an attacker — other than cargo on an attacker's ship — cannot participate in the battle in any way. Such units cannot be taken as losses in the sea combat.)

#### Reference 5 — p. 19

**Summary:** A friendly transport can carry your land units: you load on your turn, the owner moves on their turn, and you offload on a later turn of yours.

**Exact quote:**

> Land units belonging to friendly powers must load on their owner's turn, be carried on your turn, and offload on a later turn of their owner. This is true

#### Reference 6 — p. 30

**Summary:** The same three-step allied load is repeated on the transport profile.

**Exact quote:**

> Land units belonging to friendly powers must load on their owner's turn, be carried on your turn, and offload on a later turn of their owner. This is true

## Liberating a friendly power's original territory gives it back

**Fit:** match

### Engine

Taking an ally's original territory returns control to that power when their capital is free. While their capital is enemy-held, you capture it for yourself until the capital is liberated, at which point friendly-held originals revert immediately. Conquering an enemy capital steals that power's unspent IPC; liberating an ally capital does not. A capital-held power skips Purchase, Mobilization, and income collection and only plays Combat Move through Noncombat Move.

### Code

- `engine/src/action/combat/decision.rs` — `capture_territory` liberates ally originals when `capital_controlled_by_original_owner`
- `engine/src/action/combat/decision.rs` — captures for active power while that capital is enemy-held
- `engine/src/action/combat/decision.rs` — steals IPC only on enemy capital conquest; liberating a capital reverts friendly-held originals (`revert_friendly_held_originals`)
- `engine/src/action/transition.rs` — `begin_turn_state` / `after_noncombat` / `end_turn` skip Purchase, Mobilization, Collect Income while capital enemy-held
- `engine/tests/liberation.rs`

### Book

#### Reference 1 — p. 19

**Summary:** If you capture a territory originally controlled by another member of your side, you liberate it. The original controller regains it. You do not take control.

**Exact quote:**

> Liberating a Territory If you capture a territory that was originally controlled by another member of your side, you "liberate" the territory. You do not take control of it; instead, the original controller regains the territory and the national production level is adjusted. Any industrial complex in that territory reverts to the original controller of the territory. If the capital of the original controller (the power whose territory you just

#### Reference 2 — p. 19

**Summary:** If that power's capital is enemy-held, you capture the territory instead, until the capital is liberated. Friendly-held original territories of that power then revert as well.

**Exact quote:**

> If the capital of the original controller (the power whose territory you just liberated) is in enemy hands at the end of the turn in which you would otherwise have liberated the territory, you capture the territory instead. You adjust your national production level, and you can use any industrial complex there until the original controller's capita

#### Reference 3 — p. 19

**Summary:** A capital-held power cannot collect income or buy units and skips all but Combat Move, Conduct Combat, and Noncombat Move until the capital is liberated.

**Exact quote:**

> The original controller of the captured capital is still in the game but cannot collect income from any territories he or she still controls and cannot buy new units. The player skips all but the Combat Move, Conduct Combat, and Noncombat Move phases until the capital is liberated.

#### Reference 4 — p. 21

**Summary:** If your capital is under enemy control, you cannot collect income.

**Exact quote:**

> capital is under an enemy power's control, you cannot collect income. A power cannot lend or give IPCs to another p

#### Reference 5 — p. 23

**Summary:** A liberated industrial complex is used by the friendly original controller on that power's next turn.

**Exact quote:**

> liberated) is in enemy hands at the end of the turn in which you would otherwise have liberated the territory, you capture the territory instead. You adjust your national production level, and you can use any industrial complex there until the origin

## Canals need friendly control of the land gates

**Fit:** match

### Engine

Each canal gate must have been controlled by your alliance at the start of the turn. A capture during the current combat does not open or close the canal. This is separate from whether the sea zone itself is friendly or hostile. The optional Turkish straits rule is a separate ruleset that adds a canal owned by unowned Turkey, so `alliance_controlled_at_turn_start` always fails and sea units cannot enter or leave sea zone 14–15; air still ignores canals. The default `1942` profile keeps the straits off (open).

### Code

- `engine/src/action/movement/path.rs` — `validate_canal_edge` (renamed from `check_canal_edge`)
- Canal controllers — must have been alliance-controlled at turn start (`TurnHistory::alliance_controlled_at_turn_start`)
- `config/components/1942/base.json` — Panama (`controllers: [82]`, Central America), Suez (`controllers: [91, 146]`, Egypt + Trans-Jordan)
- `config/components/1942/turkish_straits.json` + `config/profiles/1942.json` (slot `turkish_straits`, default `off`) — optional Turkish Straits canal, endpoints `[14, 15]`, `controllers: [147]` (Turkey; no power owns 147, so the alliance-control check can never pass)

### Book

#### Reference 1 — p. 9

**Summary:** Optional Turkish straits: no sea unit may move into or out of sea zone 16; air may pass freely.

**Exact quote:**

> No sea units may move into or out of sea zone 16, however, air units may move through this sea zone freely. Canals Th

#### Reference 2 — p. 9

**Summary:** Sea units need your side to control the canal gates at the start of your turn. Air is unaffected by canals.

**Exact quote:**

> If you want to move sea units through a canal, your side (but not necessarily your power) must control it at the start of your turn (that is, you cannot use it the turn you capture it). The side that controls Central America controls the Panama Canal. The side that controls both Egypt and Trans-Jordan controls the Suez Canal. If one side controls E

---

## All combat movement is declared and resolved as one simultaneous action

**Fit:** match

### Engine

`PhaseAction::CombatMove` carries the entire Combat Move phase's orders — every unit's full path, cargo loads/unloads, and the disengage list — as one batch (`CombatMoveOrders`), validated together and committed together by `validate_combat_move_orders` before the phase transitions into `CombatSelectBattle`. There is no action shape that lets a caller move one unit, resolve a battle, and then move another unit within the same Combat Move phase: the engine only ever sees "all of Combat Move" as a single `PhaseAction`, matching the rulebook's "all combat movement is considered to take place at the same time." Because pending battles are computed only after that single action commits, nothing can be added to an already-opened battle territory either — by the time a battle exists, Combat Move has already ended. The rulebook's one named exception (a transport offloading after its escorting sea battle resolves) is handled later, inside Conduct Combat, and is covered under "Amphibious assaults go into hostile land; the sea may start hostile" above.

### Code

- `engine/src/action/mod.rs` — `PhaseAction::CombatMove(CombatMoveOrders)` takes the whole phase's `moves` + `disengaged_territories` in one action; no partial/incremental Combat Move action exists
- `engine/src/action/movement/combat.rs` — `validate_combat_move_orders` validates every move in the batch against the same pre-move state, then dry-runs the full relocation (`commit::commit_relocation`) before any live mutation
- `engine/src/action/transition.rs` — `attempt_combat_move` commits the batch in one step and transitions directly to `TurnPhase::CombatSelectBattle`

### Book

#### Reference 1 — p. 11

**Summary:** All combat movement happens simultaneously: you cannot move a unit, fight, then move it again in the same phase. The one exception is a transport offloading after its escorting sea battle.

**Exact quote:**

> All combat movement is considered to take place at the same time: Thus, you cannot move a unit, then conduct combat, then move that unit again during this phase. The only exception to this is land units making an amphibious assault that is preceded by a sea battle (see "Amphibious Assaults", page 12), as they must offload after the sea battle is successfully completed.

#### Reference 2 — p. 11

**Summary:** You cannot move additional units into an embattled space once an attack has begun.

**Exact quote:**

> You cannot move additional units into an embattled space once an attack has begun.

## Units that moved or fought in Combat Move cannot move again in Noncombat Move

**Fit:** match

### Engine

Any current-power stack that travels during Combat Move, or that stays in a battle territory and participates in combat (including a submarine that stays and submerges), is marked spent-movement when the move commits or the battle concludes: `moved = true` for land/sea stacks, or fuel consumption for air stacks. Noncombat Move's stack-take path rejects taking any non-air stack still marked `moved`. This generalizes the sea-specific case already covered under "Sea units that already share a zone with the enemy" (Reference 4, p. 12) to land units, and to any unit that fought without physically relocating.

### Code

- `engine/src/action/combat/mod.rs` — `mark_participating_stacks_moved` marks every current-power land/sea stack present in a battle territory as moved; air stacks are left alone (they spend fuel instead)
- `engine/src/action/movement/commit.rs` — `commit_unit_move` sets `moved = true` (via `UnitStack::with_moved`) for any traveled non-air stack
- `engine/src/domain/stack/unit_stack.rs` — `UnitStack::moved`, `with_moved`, `clear_moved`
- `engine/src/domain/stack/board_placements.rs` — `TakeMode::ForMove` rejects taking an already-`moved` stack, surfaced as `MovementError::AlreadyMoved`

### Book

#### Reference 1 — p. 20

**Summary:** In Noncombat Move you may move any unit that did not move or participate in combat during Combat Move / Conduct Combat.

**Exact quote:**

> In this phase, you can move any of your units that did not move in the Combat Move phase or participate in combat during your turn.

## Each phase gives land and sea units a fresh move value; air carries its budget across both movement phases

**Fit:** match

### Engine

`travel_budget` returns the unit's full catalog movement value for land/sea stacks every time it is called — nothing persists a used-up counter for them from Combat Move into Noncombat Move, so a land or sea unit that used its whole Combat Move allowance still has its full allowance again in Noncombat Move. Air stacks instead carry a `fuel` field in their `AbilityState` that persists stack-to-stack across the whole turn: Combat Move spends it down by distance travelled, and Noncombat Move keeps spending from whatever remains, so an air unit's combined two-phase travel never exceeds its catalog movement value, while a fighter that never left in Combat Move still has its entire value available in Noncombat Move. This is exercised directly by the existing `aircraft_combat_then_noncombat_spends_remaining_fuel` test. The rulebook's air-specific restatement of the same rule ("An air unit's movement in any complete turn is limited to its total move value...") is already quoted under "Air moves through hostile spaces and lands in friendly ones" above (Reference 2).

### Code

- `engine/src/action/movement/path.rs` — `travel_budget` (full catalog movement for land/sea on every call; remaining `fuel` for air)
- `engine/src/domain/stack/unit_stack.rs` — `UnitAbilityView::fuel` / `UnitAbilityViewMut::fuel_mut` (air-only remaining-movement counter, carried on the stack across the turn)
- `engine/src/action/movement/commit.rs` — `commit_unit_move` spends fuel by distance travelled for air, vs. setting `with_moved(true)` for non-air
- `engine/tests/movement.rs` — `aircraft_combat_then_noncombat_spends_remaining_fuel`

### Book

#### Reference 1 — p. 20

**Summary:** Land and sea units each get their full move value in this phase. Air units get their move value minus whatever they already spent in Combat Move; air units that didn't move in Combat Move get their entire allowance here.

**Exact quote:**

> Your land and sea units can move a number of spaces up to their move values. Your air units can move a number of spaces up to their move values, less the number spaces they may have moved during the Combat Move phase. Air units that did not move at all during the Combat Move phase may use their entire movement allowance in this phase.

## Leaving a territory does not surrender control of it

**Fit:** match

### Engine

`GameState::control` is a plain map from territory to owning power. It is mutated only by `capture_territory` — at the end of a battle, for a blitzed intermediate, and for liberation/capital-steal bookkeeping — plus the initial setup. No code path clears or reassigns a territory's controller merely because the controlling power's units leave it, so a territory a power vacates (by moving all its units out, or because every unit there died) stays under that power's control until an opposing unit actually enters and captures it.

### Code

- `engine/src/action/combat/decision.rs` — `capture_territory` is the only writer of `GameState::control` beyond initial setup
- `engine/src/domain/state/mod.rs` — `control: BTreeMap<TerritoryId, PowerId>` is read directly for ownership checks; nothing clears an entry on unit departure

### Book

#### Reference 1 — p. 11

**Summary:** If you move all your units out of a territory you control, you keep control of it until an enemy moves in and captures it.

**Exact quote:**

> If you move all of your units out of a territory you control, you still retain control of that territory until an enemy moves into and captures it (the territory remains in control of the power that controlled it at the start of the turn).

---

## Notes

- **Baseline moved on.** This file re-verifies the 18 rules from the prior `territory-status-1942` audit (baseline: master through PR #65 / `eb67dae`) against HEAD `cc2cd119d39f64ac4d2f8183834d8b6da5efc429`. All 18 are still `match`; every integration test named in the task (`disengage_territories`, `allied_transport`, `liberation`, `movement`, `transport_amphibious`, `amphibious_auto_chain`, `amphibious_bombardment`, `stranded_aircraft_landing`) passes on this HEAD. No regression was found in this rule family — every drift was a rename, file move, or internal reshaping with equivalent behavior:
  - `engine/src/domain/state.rs` → `engine/src/domain/state/mod.rs`; `engine/src/domain/structure.rs` → `engine/src/domain/structure/mod.rs` (module-ization, no behavior change).
  - `check_territory_passable` → `validate_territory_passable`; `check_stack_ownership` → `validate_stack_ownership`; `check_canal_edge` → `validate_canal_edge` (naming convention sweep to `validate_*`).
  - `plan_assault_moves` → `validate_combat_move` (now a per-order validator taking `&GameState` + sibling-batch context, rather than separate board/phase parameters — the "dropped redundant board/phase params" reshaping the task description flagged).
  - `validate_retreat` → `validate` + `validate_retreat_location` in `combat/decision.rs` (split, same logic).
  - `mobilization_site` (free function) → `MobilizationSite::at_location` (method) in the now-modularized `domain/structure/`.
  - `valid_hostile_sea_escape` went from a named function to an inline local in `is_valid_travel_destination` — same condition.
  - The amphibious ignored-submarine warship-escort check (`validate_amphibious_ignored_sub_warship`) is no longer the primary enforcement path; `validate_escort_for_move`, called per Combat Move order against live board state, now does that job, and the old whole-batch check survives only as a post-commit `debug_assert!`. Both paths agree in `engine/tests/disengage_territories.rs`, so this is flagged as a reshaping, not a behavior change — but it is worth a second look if that `debug_assert!` is ever compiled out of a release profile where the per-move check has a bug, since it would then be silent.
  - Config moved from `engine/config/aa_1942*.json` (which no longer exists) to the top-level `config/components/1942/*.json` + `config/profiles/1942.json` library described in `CLAUDE.md`. Canal/Turkish-Straits territory numbering also drifted slightly (the old doc said SZ 15–16 for the straits; the current component uses endpoints `[14, 15]`), which is noted in the Canals section's Code list.
  - `engine/src/wasm.rs` gained a real-type pilot export (`carrier_can_accept_cargoes`, operating on `Rules`/`UnitStack` directly rather than JSON) alongside the existing JSON-based `WasmQueries` methods this rule family uses (`is_territory_hostile`/`is_territory_friendly`/`is_territory_attackable`, still JSON-in/JSON-out) — noted for completeness, but it does not touch any rule in this file.
  - No `Fit` verdict changed from the baseline's `match`.

- **Part A additions within existing rules.** Two Book references were added under "Air moves through hostile spaces and lands in friendly ones" (p. 12's "a fighter can move its full four spaces... if a carrier could be there" and p. 13's "whether it moves during Combat Move or Noncombat Move phase, an aircraft carrier allows friendly fighters to land on it") — both were already implemented by the section's existing Code refs (`air_landing.rs`'s reachability check), just not quoted in the baseline doc.

- **Part B: four new rules added** (pages 11–13 and 20), none of them duplicates of the 18 — they are about movement mechanics (total movement accounting, declaration order, re-movement) rather than friendly/hostile/neutral status per se:
  - *All combat movement is declared and resolved as one simultaneous action* — the "you cannot move a unit, then conduct combat, then move that unit again" / "no reinforcing an embattled space" rule (p. 11), structurally guaranteed by `PhaseAction::CombatMove` being a single whole-phase batch action.
  - *Units that moved or fought in Combat Move cannot move again in Noncombat Move* — generalizes the sea-specific version already in "Sea units that already share a zone with the enemy" (p. 12, Reference 4) to land units and to units that fought in place, per the general p. 20 statement.
  - *Each phase gives land and sea units a fresh move value; air carries its budget across both movement phases* — the total-movement-value accounting rule (p. 20's precise arithmetic, with p. 12's air-specific restatement cross-referenced from the existing Air rule rather than re-quoted).
  - *Leaving a territory does not surrender control of it* — a small, easily-missed p. 11 rule (control only changes on capture, never on a power simply vacating a space); included because it is squarely in this file's territory-status scope and was not covered by any of the 18.

  One candidate was considered and **not** added as a new rule because it was already fully covered: the p. 12 "fighter can move its full four spaces to attack a sea zone... if a carrier could be there" sentence and the carrier-landing-regardless-of-phase sentence — both folded into the existing Air rule's references instead (see above), since they're implemented by the same landing-reachability code already indexed there.

- **Page scope.** This file covers pages 8–9, 11–15, 16, 18–21, 23–30 as touched by the 18 carried-forward rules, plus a full re-read of pages 11–13 and 20 for Part B. Deferred to other agents' files, per the task brief: amphibious-assault *sequence* steps beyond status/timing (the full Conduct Combat step order, offshore bombardment mechanics, casualty assignment), general-combat mechanics (dice, hit allocation, AAA fire, cargo-as-casualty rules such as p. 13's "cargo cannot take part in sea combat and is destroyed if the transport is destroyed"), and strategic bombing raids (SBR) mechanics beyond the air-landing interaction already covered here.

- Quotes are from a `pdftotext` extract of the printed 1942 2e rulebook (`/tmp/aa1942.txt` / `rulebook_pages/page_NN.txt` at generation time). Two-column layouts may leave minor OCR artifacts; wording is otherwise verbatim. A sample of quotes (pages 8, 9, 27, 30, and the full text of 11–13 and 20) was re-checked against the page files during this update and matched verbatim.
