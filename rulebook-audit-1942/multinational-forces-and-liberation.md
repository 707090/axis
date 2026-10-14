# Multinational forces & liberation in 1942 Second Edition

Rules-compliance audit slice covering **Multinational Forces** (p. 19, with supporting material on pp. 11, 13, 14) and
**Liberating a Territory / Capturing and Liberating Capitals** (p. 19, with supporting material on pp. 21, 23) against the
`axis-engine` Rust crate.

| | |
| --- | --- |
| Edition | Axis & Allies 1942 Second Edition (printed rulebook) |
| Engine baseline | `cc2cd119d39f64ac4d2f8183834d8b6da5efc429` (HEAD) |
| Rules | 3 (2 match, 1 gap — an accepted divergence, not a bug; see that section) |
| Book references | 17 |

Each rule has:

- **Fit** — `match` (engine behavior matches the book) or `gap` (a divergence was found).
- **Engine** — how `axis-engine` implements (or fails to implement) the rule.
- **Code** — indexed paths / symbols, re-verified against HEAD.
- **Book** — for each printed reference: a short **Summary** (paraphrase) plus an **Exact quote** (verbatim from a fresh
  `pdftotext` extraction of the printed rulebook, whitespace normalized).

## Contents

- [Friendly powers share spaces and do not attack each other](#friendly-powers-share-spaces-and-do-not-attack-each-other)
- [Liberating a friendly power's original territory gives it back](#liberating-a-friendly-powers-original-territory-gives-it-back)
- [Multinational defense: casualty agreement among allied defenders](#multinational-defense-casualty-agreement-among-allied-defenders)

## Friendly powers share spaces and do not attack each other

**Fit:** match

### Engine

Allied land is friendly to every power on that alliance, so it is never a valid attack destination, and allied units never
appear as "defenders" of a battle they are merely co-located with — both checks are alliance-based, not exact-power-based,
so a multinational force sharing a territory or sea zone is handled uniformly rather than as a special case. Income is
still per-power: collecting income sums only territories controlled by the *exact* current power, never by alliance-mates,
and the engine has no mechanism anywhere to transfer IPCs between powers, so "allies don't share income/IPCs" holds by
construction rather than by an explicit check. On your own Combat Move, your own aircraft always launch off any
alliance-mate's carrier they happen to be parked on (the carrier itself doesn't move unless it's that carrier's owner's
turn) — so an attacking fighter can launch from an ally's carrier while the ally's carrier stays put. Symmetrically, when a
territory/sea zone held by a multinational force is attacked, every defending-alliance aircraft (including an ally's guest
fighters) launches off its carrier before the battle starts, so guest fighters can defend alongside the host's units; the
"must remain aboard as cargo, and die with the carrier" fate is specific to the case where they're riding along on a
non-owner's Combat Move (i.e. the carrier is actually traveling on a turn that isn't the fighter owner's). A friendly
power's land units can ride another power's transport across turns: load (board only, no travel) on the cargo owner's
turn, carry (travel) on the carrier owner's turn, and unload (hostile land for an amphibious assault, or friendly land in
Noncombat) on a later turn of the cargo owner — the engine rejects a single move that both loads and unloads a foreign
carrier, enforcing three distinct turns/actors rather than two. An unload only ever releases the cargo belonging to the
power issuing it; any still-foreign cargo stays aboard.

### Code

- `engine/src/domain/territory_status.rs` — `is_territory_hostile` / `is_territory_friendly` (alliance match, not exact
  power, on land; `BattleSide::defending` filter on sea) — unchanged in meaning from the earlier audit, re-verified at HEAD
- `engine/src/domain/stack/unit_predicate.rs` — `BattleSide::defending(attacker)` / `BattleSidePred::matches` (`!self.attacker.resolve(rules).alliance.matches(rules, stack)`) — co-occupying ally units never match as "defenders" of your battle, so they can't be taken as losses and have no bearing on enemy-destroyer/submarine checks (which only look at the *enemy* side)
- `engine/src/action/movement/air_carrier.rs` — `launch_active_power_aircraft_from_carriers` (called from `begin_combat_move` in `engine/src/action/transition.rs`): launches the active power's own aircraft off **any carrier of its alliance** (`carrier.power.resolve(&rules).alliance == power.alliance`) at the start of every Combat Move, regardless of whether that carrier's owner is the one moving
- `engine/src/action/movement/air_carrier.rs` — `launch_defender_aircraft_from_carriers`: at battle start, launches **every defending-alliance aircraft** (`BattleSide::defending(attacker)`), including guest fighters, off carriers in the battle territory, so they can fight as independent defenders instead of riding as inert cargo
- `engine/src/action/movement/load.rs` — `validate_carrier_control` (ally guest Load XOR Unload, never both, and never with `unit_move.traveled()`) — enforces the three-turn handoff for both a friendly-land unload (`TurnPhase::NoncombatMove` branch of `validate_unload_step`) and a hostile-land amphibious unload (`TurnPhase::CombatMove` branch)
- `engine/src/action/movement/error.rs` — `AllyCarrierSameTurnLoadUnload`, `ForeignCargo`
- `engine/src/action/movement/load.rs` — `apply_unload_step` (`hold.filter_units(rules, current)` vs `!current`) — only the unloading power's own cargo comes off; ally-owned cargo remains aboard
- `engine/src/domain/state/mod.rs` — `collect_income` (`owner == self.current_power`, an exact `PowerId` comparison, not alliance) — income is never pooled across an alliance
- `engine/src/action/purchase/` — no IPC-transfer action exists in the engine at all, so "a power cannot lend or give IPCs to another power" holds by omission
- `engine/tests/allied_transport.rs` — 10/10 passing at HEAD (re-run; see Notes)

### Book

#### Reference 1 — p. 11

**Summary:** Units from the same alliance can freely share territories, sea zones, and carrier/transport space. Both powers must agree to it.

**Exact quote:**

> Units from the same side can freely share territories, sea zones, and space on aircraft carriers and transports with one another. These shared events must be agreed upon by both powers.

#### Reference 2 — p. 13

**Summary:** Fighters launch off a carrier before it moves and act independently. A friendly power's guest fighters aboard someone else's carrier must stay aboard as cargo if that carrier moves — they can't fight, and they're destroyed with the carrier.

**Exact quote:**

> Any fighters belonging to an aircraft carrier launch before the carrier moves and move independently of the carrier. These fighters can make a combat move from the carrier’s sea zone, or they can remain in the sea zone until the Noncombat Move phase.
>
> Guest fighters belonging to a friendly power on board another power’s carrier must remain on board as cargo if the carrier moves. They cannot take part in combat and are destroyed if the carrier is destroyed.

#### Reference 3 — p. 14

**Summary:** An Allied power cannot attack another Allied power, and an Axis power cannot attack another Axis power.

**Exact quote:**

> At no time can an Allied power attack another Allied power, or an Axis power attack another Axis power.

#### Reference 4 — p. 19

**Summary:** Units sharing a side can share a territory or sea zone as a multinational force; they defend together but cannot attack together. Sharing income between powers is explicitly ruled out — only the controlling power collects for a territory.

**Exact quote:**

> Units on the same side can share a territory or sea zone, constituting a multinational force. Such forces can defend together, but they cannot attack together. (This does not mean powers can share income: only the power that controls a territory collects income for that territory.)

#### Reference 5 — p. 19

**Summary:** A multinational force can't attack together because each power moves and attacks only with its own units on its own turn. An ally's units sharing the attacker's sea zone (other than cargo aboard the attacker's own ship) sit out the battle entirely: they can't participate, can't be taken as losses, and have no bearing on defending submarines.

**Exact quote:**

> A multinational force cannot attack the same space together, because each power moves and attacks with its own units only on its own turn. Any units in a sea zone in which a battle occurs that belong to an ally of the attacker (other than cargo on an attacker’s ship) cannot participate in the battle in any way. Such units cannot be taken as losses in the sea combat and have no effect on defending submarines.

#### Reference 6 — p. 19

**Summary:** A fighter can attack by launching from an ally's carrier, but that carrier itself only moves on its own owner's turn. An attacking carrier may likewise carry an ally's fighter as cargo, but that guest fighter cannot join the carrier's own attack.

**Exact quote:**

> An attacking fighter can launch from an aircraft carrier owned by an ally, but the ally’s carrier cannot move until its owner’s turn. Similarly, an attacking carrier can carry an ally’s fighter as cargo, but the ally’s fighter cannot participate in an attack by that carrier.

#### Reference 7 — p. 19

**Summary:** An attacking land unit can make an amphibious assault from an ally's transport, but only on the attacking unit's own owner's turn, and the usual transport-offload requirements still apply to the attacking power.

**Exact quote:**

> An attacking land unit can assault a coastal territory from an ally’s transport, but only on the turn of the attacking land unit’s owner. All of the normal requirements for transports offloading in a sea zone must still be met by the attacking power (see “Special Combat Movement: Transports”, page 13).

#### Reference 8 — p. 19

**Summary:** Transporting a friendly power's land units on your transport is a three-step process spanning three turns: they load on their owner's turn, you carry them (or not) on your turn, and they offload on their owner's later turn.

**Exact quote:**

> Transporting Multinational Forces: Transports belonging to a friendly power can load and offload your land units. This is a three-step process: 1. You load your land units aboard the friendly transport on your turn. 2. The transport’s owner moves it (or not) on that power’s turn. 3. You offload your land units on your next turn.

#### Reference 9 — p. 21

**Summary:** A power whose capital is enemy-held cannot collect income. Separately, and unconditionally, a power can never lend or give IPCs to another power, even an ally.

**Exact quote:**

> If your capital is under an enemy power’s control, you cannot collect income. A power cannot lend or give IPCs to another power, even if both powers are on the same side.

#### Reference 10 — p. 30

**Summary:** The transport unit profile repeats the three-step allied load/carry/offload rule, and notes it applies even if the transport never leaves that sea zone.

**Exact quote:**

> Land units belonging to friendly powers must load on their owner’s turn, be carried on your turn, and offload on a later turn of their owner. This is true even if the transport remains in the same sea zone.

## Liberating a friendly power's original territory gives it back

**Fit:** match

### Engine

Taking a territory originally held by a fellow alliance member liberates it: you do not keep it, control reverts to the
original owner (which also adjusts whose national-production level the territory counts toward), and any industrial complex
there reverts with it. The one exception is while that original owner's capital is itself enemy-held: then you capture the
territory for yourself (and may use any IC there) instead of liberating it, until that capital is liberated — at which point
the capital itself, and every other friendly-held original of that power, reverts immediately. Capturing an *enemy*
capital additionally steals that power's entire unspent IPC treasury; liberating an *allied* capital never does — the two
branches are mutually exclusive in the same function on the `original.alliance == current.alliance` test. A power whose
capital is enemy-held cannot collect income or purchase/mobilize units: turn routing skips straight from the previous
phase to Combat Move, and skips straight from Noncombat Move to ending the turn (no Mobilization, no Collect Income),
while Combat Move, Conduct Combat and Noncombat Move are unaffected.

### Code

- `engine/src/action/combat/decision.rs` — `capture_territory`: the single entry point for all land captures/blitzes/liberations
  - `original.alliance == current.alliance` branch: liberates to the original owner when taking the capital itself, or when `capital_controlled_by_original_owner` is already true for a non-capital original; otherwise captures for the active power (capital still enemy-held)
  - `original.alliance != current.alliance` branch: always captures for the active power; additionally zeroes and transfers the original capital-holder's entire IPC wallet when `is_capital` — this branch is unreachable for an ally's capital, since that case is routed through the first branch, so liberation never steals IPCs
  - `revert_friendly_held_originals`: on liberating a capital, reverts every other territory whose `original_owner` is that power and whose current controller shares that power's alliance
- `engine/src/action/combat/decision.rs` — `capital_controlled_by_original_owner` (free function, control-map + `Rules`): used only inside `capture_territory`
- `engine/src/domain/state/mod.rs` — `capital_controlled_by_original_owner` (method on `GameState`): used only by turn-phase routing (distinct implementation from the one above, same semantics)
- `engine/src/action/transition.rs` — `begin_turn_state` (Research/Purchase or straight to Combat Move), `after_noncombat` (Mobilization or straight to ending the turn), `end_turn` (Collect Income only when the capital is free) — all three gate on `self.capital_controlled_by_original_owner(self.current_power())`
- `engine/tests/liberation.rs` — 8/8 passing at HEAD (re-run; see Notes)

### Book

#### Reference 1 — p. 19

**Summary:** Capturing a territory originally controlled by another member of your side liberates it: you do not take control, the original controller regains it and adjusts national production, and any industrial complex there reverts to them.

**Exact quote:**

> If you capture a territory that was originally controlled by another member of your side, you “liberate” the territory. You do not take control of it; instead, the original controller regains the territory and the national production level is adjusted. Any industrial complex in that territory reverts to the original controller of the territory.

#### Reference 2 — p. 19

**Summary:** If the original controller's capital is enemy-held at the end of the turn you'd otherwise liberate their territory, you capture it instead and may use any IC there, until their capital is liberated.

**Exact quote:**

> If the capital of the original controller (the power whose territory you just liberated) is in enemy hands at the end of the turn in which you would otherwise have liberated the territory, you capture the territory instead. You adjust your national production level, and you can use any industrial complex there until the original controller’s capital is liberated.

#### Reference 3 — p. 19

**Summary:** Capturing an enemy capital follows the normal capture rules, adds its income to your production level, and also transfers all of that power's unspent treasury IPCs to you — even if your own capital is also enemy-held.

**Exact quote:**

> If you capture a territory containing an enemy capital (Washington, Moscow, London, Berlin, or Tokyo), follow the same rules as for capturing a territory. Add the captured territory’s income value to your national production level.
>
> In addition, you collect all unspent IPCs from the treasury of the original controller of the captured capital. For example, if Germany conquers Moscow while the Soviet Union’s player is holding 18 IPCs, those IPCs are immediately transferred to Germany’s player. You collect these IPCs even if your own capital is in enemy hands.

#### Reference 4 — p. 19

**Summary:** A power with a captured capital stays in the game but can't collect income or buy units; it skips every phase except Combat Move, Conduct Combat, and Noncombat Move until the capital is liberated, after which income collection on its remaining/reverted territories resumes.

**Exact quote:**

> The original controller of the captured capital is still in the game but cannot collect income from any territories he or she still controls and cannot buy new units. The player skips all but the Combat Move, Conduct Combat, and Noncombat Move phases until the capital is liberated. If that power or one on its side liberates the capital, the original controller can once again collect income from territories he or she controls, including territories reverting control to him or her.

#### Reference 5 — p. 19

**Summary:** Liberating a capital reverts its industrial complex, and any other territory/IC of that power currently held by a friendly power, back to the original controller immediately — and liberating a capital never costs the former holder any IPCs.

**Exact quote:**

> If a capital is liberated, the industrial complex in that capital territory reverts ownership to the original controller of the capital. Other territories and industrial complexes that were originally controlled by the newly liberated capital’s controller but are currently in the hands of friendly powers also revert control immediately.
>
> You do not collect IPCs from the controlling power when you liberate a capital.
>
> For example, if the United Kingdom’s player takes Moscow from Germany’s player, Germany’s player does not surrender any IPCs.

#### Reference 6 — p. 21

**Summary:** A power cannot collect income while its capital is under enemy control.

**Exact quote:**

> If your capital is under an enemy power’s control, you cannot collect income.

#### Reference 7 — p. 23

**Summary:** You can never mobilize at an industrial complex owned by a friendly power, even one you just liberated for them — the original controller gets to use it starting their next turn. A complex you captured (not liberated) is usable on your own next turn.

**Exact quote:**

> You can’t place your new units at an industrial complex owned by a friendly power. Even if you liberate a territory with an industrial complex in it, you can’t use the complex; the friendly original controller can use it on his or her next turn. If you capture it, not liberate it, you can use it on your next turn. You can use an industrial complex that you controlled at the beginning of your turn.

## Multinational defense: casualty agreement among allied defenders

**Fit:** gap — **accepted divergence, not a bug** (see "Why this is accepted" below)

### Engine

The book's multinational-defense rule has two layers: first, that all units sharing an attacked territory/sea zone defend
together (true in the engine — defender stacks are gathered by alliance, not by exact power); second, that when the
defending units belong to *different players*, those players mutually decide the casualties between themselves, and only
if they can't agree does the attacker get to pick. The engine does not implement the second layer. For every battle, it
deterministically appoints a single `defender_actor` — the lowest `PowerId` among the powers with defending stacks present
— and that one power alone is the seat authorized (and, on the live server, cryptographically required) to submit every
defender-casualty selection for the whole multinational force, for every round of that battle. There is no step where a
second defending power's player is consulted, no representation of agreement/disagreement, and no fallback that hands the
choice to the attacker. In a game where two different human players control two allied powers sharing a defended
territory, the engine's rule is effectively "one appointed seat always decides, unconditionally" rather than the book's
"the defending players agree, or the attacker decides."

This is a narrower and more clear-cut gap than it might first appear: it is not a bug in the single-defending-power case
(the overwhelmingly common one), and the alliance-based defender-matching, no-ally-losses-in-sea-combat, and no-effect-on-
submarines pieces of the broader Multinational Forces rule are all correctly implemented (see the section above). The gap
is specifically the casualty-selection authority when *multiple different powers* defend the same battle together.

### Why this is accepted, not a bug to fix

On review with the project owner: the book's "those players mutually determine the casualties, and if they cannot agree
the attacker chooses" is written for a physical game where negotiation is free and needs no protocol — two people talking
is the whole mechanism. A faithful digital implementation of that same rule is a different order of problem: it needs a
proposal/counter-proposal exchange between the two (or more) defending seats, a way to detect and represent disagreement,
and some arbitration or timeout handoff to the attacker when they don't converge — real multi-party state machinery, for
a rule that only engages when two *different human players* happen to be defending the same battle together, which is a
comparatively rare table shape. The project has decided this complexity isn't worth it for the edge case it serves, and is
deliberately diverging from the book here rather than building that machinery. That makes this a different category of
finding from the rest of this audit's `gap`/`partial`/`missing` entries: those are implementation defects to fix; this one
is a conscious, accepted trade-off for a digital adaptation. It's still tracked as a divergence from the printed rule (so
future readers of this audit know the book and the engine disagree here, and why), not quietly reclassified as `match`.

### The compromise itself is worth a second pass

Accepting the divergence doesn't mean the *specific* single-seat stand-in chosen is the best available one. The current
tie-break — lowest `PowerId` among the defending powers, i.e. whichever power happens to have been declared first in the
`GameConfig` — has no connection to anything about the battle. It isn't the power with more at stake, isn't the power
whose territory it is, and isn't influenced by troop presence in any way; it's an accident of catalog ordering that two
players would have no way to predict or reason about.

A better single-seat stand-in would tie the choice to something about the actual battle. Two candidates considered:

- **Territory ownership** — give the decision to whichever defending power owns the land territory under attack. This
  reads naturally for land battles (it's your land, you lead its defense) but has no analog for sea zones, which aren't
  owned by any power in this ruleset — a sea-battle multinational defense would still need a fallback rule, reintroducing
  a special case.
- **Most IPC value of defending units committed to this specific battle** — give the decision to whichever defending
  power has the most value at stake in *this* fight (sum of unit cost × count among its defending stacks there), ties
  broken by lowest `PowerId` for determinism. This has the most intuitive, defensible story — the power with the most to
  lose has the least incentive to assign casualties badly for itself, and it's the only candidate that applies uniformly
  to both land and sea battles without a territory-ownership special case.

"Most value committed" looks like the stronger default of the two, but this audit intentionally stops at the
recommendation: implementing it is an engine code change, out of scope for an audit, and a better call for the project
owner to make deliberately (including whether to track it as its own backlog item) rather than something to fold in here.

### Code

- `engine/src/domain/active_battle.rs` — `choose_defender_actor_from_stacks`: picks the lowest `PowerId` among all stacks matching `BattleSide::defending(attacker)` in the battle's territory; used for every `ActiveBattle::resolve` path (regular land/sea battles, strategic bombing, and the sea-then-land steps of an amphibious assault). This is the specific tie-break logic the "worth a second pass" discussion above is about.
- `engine/src/domain/active_battle.rs` — `ActiveBattle::defender_actor` field, set once at battle creation and never revisited mid-battle even if casualties change who else is present
- `engine/src/domain/state/mod.rs` — `acting_power()`: routes every defender-casualty-bearing phase (`CombatStep::Casualties { battleside: Defender }`, `CombatStep::BombardCasualties`, `SbrRaidStep::DefenderCasualties`, and the defender's `Submerge` decision) to `battle.defender_actor`, not to each defending power individually
- `server/src/lib.rs` — `verify_play_signature`: looks up the Ed25519 seat key for `game.state.acting_power()` only, so the server will accept a signed defender-casualty action only from the one appointed `defender_actor`'s seat — there is no code path for a second defending power's seat to submit or countersign that choice, and no attacker-arbitration fallback
- No occurrence of `mutual`, `agree`, `arbitrat`, or `negotiat` anywhere in `engine/src/` — confirms there is no attempt at modeling the book's agreement/arbitration procedure at all (checked by search, not merely by name)

### Book

#### Reference 1 — p. 19

**Summary:** When a space held by a multinational force is attacked, all its units defend together; if the defenders belong to different players, those players mutually decide the casualties, and only if they can't agree does the attacker choose.

**Exact quote:**

> Multinational Defense: When a space containing a multinational force is attacked, all its units defend together. If the defending units belong to powers under the control of different players, those players mutually determine the casualties. If they cannot agree, the attacker chooses.

---

## Notes

- This file carries forward, and re-verifies at the current HEAD, the two rule groupings from the earlier territory-status
  survey (`territory-status-1942.md`, baseline `eb67dae` / PR #65) that substantially overlapped this assignment's primary
  page (p. 19): **"Friendly powers share spaces and do not attack each other"** and **"Liberating a friendly power's
  original territory gives it back."** Both are reproduced here as the canonical, current-HEAD version so the final
  aggregate audit has one up-to-date file for this subject instead of only the earlier snapshot.
- Re-verification findings:
  - Every `### Code` symbol cited by the two carried-forward groupings still exists at HEAD and still does what the
    earlier audit said. `engine/src/domain/state.rs` has since become `engine/src/domain/state/mod.rs` (flat file →
    directory module during the `GameConfig` rules reshape); the symbols (`capital_controlled_by_original_owner`,
    `collect_income`, `acting_power`, etc.) are unchanged in meaning, so the path is corrected here but the **Fit** is
    unaffected.
  - `cargo test -p axis-engine --test liberation --test allied_transport --features test-support` : **18/18 passing**
    (8 liberation tests, 10 allied-transport tests) at `cc2cd11`.
  - The page 11 quote in the earlier audit's "Friendly powers share spaces" section ("share territories, sea zones, and
    space when they on aircraft carriers and transports with encounter a") was a garbled PDF-column-interleaving artifact.
    A fresh extraction gives the clean sentence used here as Reference 1; several other quotes in that grouping
    (pp. 13, 19, 30) were also truncated mid-sentence in the earlier audit and are given in full here. None of this
    changes **Fit** — the underlying rule was already correctly matched — but the exact-quote text is corrected.
  - Re-reading pages 11, 13, 14, 19, 21, 23 in full surfaced book content on p. 19 that neither carried-forward grouping's
    **Book** references had captured, even though the underlying rule *was* already covered by the carried-forward
    **Engine**/**Code** description: the income-is-not-shared aside, the ally-carrier-launch nuance, and the
    ally-transport-amphibious-assault nuance. These are added as new References (5–8) under "Friendly powers share
    spaces," each backed by a newly-identified supporting symbol (`collect_income`'s exact-power check,
    `launch_active_power_aircraft_from_carriers`, `launch_defender_aircraft_from_carriers`) that the earlier audit's
    Code list did not cite. The p. 21 "cannot lend or give IPCs" sentence and the fuller p. 30 transport-profile
    repetition are added for the same reason.
  - One piece of book content on p. 19 — the "Multinational Defense" paragraph on casualty agreement between different
    defending players — was **not** covered by either carried-forward grouping's Engine/Code description, and checking
    the engine against it surfaced a genuine implementation gap (a single deterministically-chosen `defender_actor`
    decides all casualties for a multinational defending force; there is no mutual-agreement or attacker-arbitration
    path). This is written up as a new third section with **Fit: gap**, the only Fit change in this file relative to
    the earlier survey's "match" rating for the page-19 material it drew from.
  - No other rule content on p. 19 (beyond "Capturing a Victory City," which is out of this assignment's scope and is
    covered by the victory-conditions slice of this audit) was found uncaptured.
- Quotes are from a fresh `pdftotext` extraction of the printed 1942 2e rulebook (`/tmp/aa1942.txt`, and the per-page
  files under the rulebook-pages scratchpad, read directly for this audit). Two-column layouts can still leave minor
  extraction artifacts; wording is otherwise verbatim.
- No scratch files were created or left behind for this slice; verification used only `grep`/`Read` of the existing
  source tree and the existing `engine/tests/liberation.rs` / `engine/tests/allied_transport.rs` test suites.
