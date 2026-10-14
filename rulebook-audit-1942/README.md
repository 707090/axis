# Axis & Allies 1942 Second Edition — rules-compliance audit

A full, section-by-section audit of `axis-engine` against every rule in the printed
*Axis & Allies: 1942 Second Edition* rulebook (`rulebooks/axis-allies-rules-1942-2nd-edition.pdf`).
Produced by ten parallel passes, each scoped to a contiguous rulebook section, following the
quote-by-quote / grouped-by-rule-identity format established by an earlier survey of the
"territory status" rule family alone. This index ties those ten files together and surfaces every
finding that needs attention in one place.

| | |
| --- | --- |
| Edition | Axis & Allies 1942 Second Edition (printed rulebook) |
| Engine baseline | `cc2cd119d39f64ac4d2f8183834d8b6da5efc429` |
| Rulebook pages covered | 6–30 (front matter, table of contents, and the blank "Notes" page are out of scope — they carry no rules) |
| Files | 10 section audits + this index |
| Rules audited | 108 |
| Book references quoted | 268 (core page citations; a handful of additional brief cross-references into other sections are noted inline but not double-counted) |
| Fit distribution | 97 `match` · 3 `partial` · 2 `gap` · 1 `missing` · 5 `n/a` (no sensible digital analog) |

**Not in scope** (per the audit's instructions): other rulebook editions (1941, Europe 1940, Pacific
1940), frontend/client code, and browser-based testing. Verification was done by reading engine
source, running `cargo test`, and — where static reading left ambiguity — writing throwaway
integration tests under `engine/tests/` (deleted immediately after use; none were left in the repo)
or driving the `axis-cli` scenario tool against a scratch store. No product code was modified by
any audit pass.

## How to read this

Each linked file uses the same structure: a metadata table, a Contents list, then one `##` section
per underlying rule with **Fit** (`match` / `partial` / `gap` / `missing` / `n/a`), **Engine**
(what the code actually does), **Code** (file/symbol references), and **Book** (verbatim quotes
with page numbers). Rules that genuinely span two files (e.g. a unit's base stat block vs. its
special ability, or a status rule vs. the combat mechanic it feeds into) are covered once, by name,
and cross-referenced rather than re-derived — each file's own `## Notes` section says exactly what
it deferred and to where, so nothing in the rulebook was silently skipped between files.

## Section index

| File | Rulebook scope | Rules | Book refs | Fit summary |
| --- | --- | --- | --- | --- |
| [territory-status-and-movement.md](territory-status-and-movement.md) | pp. 8–9, 11–13, 20 (territory/sea-zone status, blitz, loading, submarines, retreats, liberation, canals, plus added movement-sequencing rules) | 22 | 99 | 22 match |
| [victory-conditions-economy.md](victory-conditions-economy.md) | pp. 6–7, 22 (victory cities, combatants, income, Collect Income, capital-capture income block) | 14 | 25 | 9 match · 1 missing · 4 n/a |
| [purchase-and-mobilization.md](purchase-and-mobilization.md) | pp. 10, 21 (Purchase Units, Mobilize New Units) | 11 | 24 | 11 match |
| [strategic-bombing-raids.md](strategic-bombing-raids.md) | p. 14 (SBR base rule + optional escort/interceptor sub-system) | 12 | 14 | 12 match |
| [amphibious-assaults.md](amphibious-assaults.md) | p. 15 + air split on p. 16 (sequence steps, bombardment, forced round) | 5 | 11 | 4 match · 1 partial |
| [general-combat-sequence.md](general-combat-sequence.md) | pp. 16–18 (battle strip, surprise strike, hit allocation, press/retreat, conclude combat) | 10 | 24 | 9 match · 1 partial |
| [multinational-forces-and-liberation.md](multinational-forces-and-liberation.md) | p. 19 (+ pp. 11,13,14,21,23) (shared spaces, liberation, capital capture) | 3 | 17 | 2 match · 1 gap |
| [unit-profiles-land-and-aaa.md](unit-profiles-land-and-aaa.md) | pp. 23–24 (Industrial Complex, Infantry, Artillery, Tanks, AAA) | 10 | 20 | 9 match · 1 partial |
| [unit-profiles-air.md](unit-profiles-air.md) | pp. 25–26 (Fighters, Bombers, movement counting, carrier launch/land) | 8 | 14 | 6 match · 1 gap · 1 n/a |
| [unit-profiles-sea.md](unit-profiles-sea.md) | pp. 27–30 (warship taxonomy, carriers, battleships, cruisers, destroyers, submarines, transports) | 13 | 20 | 13 match |

## Findings that need attention

Five rules came back as implementation defects — a clean `match` is possible and the engine doesn't
hit it — in rulebook page order. Each was confirmed by reading the relevant code and, in most cases,
by an empirical throwaway test (written, run, and deleted during the audit — not left in the repo).
A sixth finding, covered separately under "Accepted divergences from the rulebook" below, is a
deliberate, reviewed trade-off rather than a defect.

### 1. Multi-power-per-side is not enforced (`missing`)
**[victory-conditions-economy.md § "Up to five players, each side gets one or more; multi-power players stay on one side"](victory-conditions-economy.md#up-to-five-players-each-side-gets-one-or-more-multi-power-players-stay-on-one-side)**
The book requires that a player controlling more than one power keep all of them on the same side.
`server/src/lobby/mod.rs::claim_seat` has no `AllianceId` concept at all — nothing stops one player
from claiming both an Axis and an Allied seat in the same room.

### 2. Cargo can never be lost to a failed sea battle (`partial`)
**[amphibious-assaults.md § "A beaten sea battle still forces one round of land combat for the survivors"](amphibious-assaults.md#a-beaten-sea-battle-still-forces-one-round-of-land-combat-for-the-survivors)**
The engine physically unloads cargo onto the landing territory at Combat Move time, before Conduct
Combat's sea battle is ever fought. This makes two book rules structurally unreachable: cargo can
never be destroyed by a sunk transport (p. 13), and the "no land units survived the sea combat"
trigger for the forced round (p. 15) can never actually fire from a sea-combat loss — the forced
round always happens, but never for the reason the book gives.

### 3. Defenseless-transports shortcut only runs before combat, not during it (`partial`)
**[general-combat-sequence.md § "Defenseless Transports: an unrolled auto-destroy shortcut"](general-combat-sequence.md#defenseless-transports-an-unrolled-auto-destroy-shortcut)**
The book's sidebar rule (p. 17) says that the moment a defender is reduced to transports-only against
an attacker that can still hit them, the transports are destroyed immediately, no more rolling. The
engine only applies this as a *pre-battle* shortcut; if a side is reduced to transports-only mid-combat,
the attacker must keep explicitly pressing and rolling dice round after round instead. Outcomes end up
the same either way, but the book's time-saving shortcut isn't honored once combat is already underway.

### 4. Antiaircraft-artillery auto-destroy is wrong in two of its four cases (`partial`)
**[unit-profiles-land-and-aaa.md § "AAA-only defense is auto-destroyed after firing — unless the attack is air-only, where a survivor is required"](unit-profiles-land-and-aaa.md#aaa-only-defense-is-auto-destroyed-after-firing--unless-the-attack-is-air-only-where-a-survivor-is-required)**
The book's rule has a simple structure: an AAA-only defense is always destroyed after firing, *except*
when the attack is air-only, in which case at least one attacking air unit must survive AAA fire for
the AAA to actually die. The engine gets the two pure cases right (land-only attack: auto-destroy; all
attacking air killed by AAA: AAA survives) but gets both mixed/edge cases wrong:
- **Mixed land+air attack vs. AAA-only defense** opens an unnecessary full combat round with a
  press/retreat choice, instead of the book's unconditional auto-destroy.
- **Air-only attack that survives AAA's opening fire** opens a normal round that the attacker can
  immediately retreat from, leaving the AAA alive — directly contradicting "if at least one of them
  must survive the Air Defense in order to destroy the AAA."

### 5. A carrier isn't required to chase down its own already-landed fighter (`gap`)
**[unit-profiles-air.md § "A carrier must move to meet a fighter that already ended its move in a sea zone, and cannot move farther that turn"](unit-profiles-air.md#a-carrier-must-move-to-meet-a-fighter-that-already-ended-its-move-in-a-sea-zone-and-cannot-move-farther-that-turn)**
The book (p. 26) says a carrier *must* move to a sea zone where one of its own fighters has already
ended its move, if it is able, and then cannot move any farther that turn. No code anywhere checks a
carrier's path against its own power's already-landed fighters — a carrier can sail straight past (or
through) its own stranded fighter with no obligation to stop and no cap on continuing.

## Accepted divergences from the rulebook

Unlike the five findings above, this one is not a defect to fix — it's a deliberate, reviewed choice
to diverge from the printed rule because a faithful implementation is disproportionately complex for
what it buys. It's still tracked here (and `Fit: gap` in its file) so the divergence is visible and
explained, rather than silently reclassified as `match`.

### Multinational defense casualty authority (`gap`, accepted)
**[multinational-forces-and-liberation.md § "Multinational defense: casualty agreement among allied defenders"](multinational-forces-and-liberation.md#multinational-defense-casualty-agreement-among-allied-defenders)**
The book has defenders belonging to different players *mutually* decide casualty assignment, with the
attacker arbitrating disagreement — free-form negotiation a physical game can lean on for what is a
comparatively rare table shape (two different human players sharing one defended battle). A faithful
digital version needs real multi-party protocol (proposals, disagreement detection, an arbitration or
timeout handoff) for that edge case, and the project has decided that complexity isn't worth building.
The engine instead appoints a single power as the sole, cryptographically authorized seat for all
defender-casualty choices, unconditionally.

Accepting the divergence doesn't mean the current stand-in is the right one, though: it picks the
**lowest `PowerId`** among the defending powers — an accident of catalog declaration order, unrelated
to anything about the battle. The audit file works through two more meaningful alternatives and
recommends **most IPC value of defending units committed to that battle** (ties broken by lowest
`PowerId`) as the stronger default: it gives the decision to whichever power has the most at stake and
the least incentive to assign casualties badly for itself, and — unlike giving it to whichever power
owns the territory — it applies the same way to land and sea battles alike, since sea zones have no
owner. That's a recommendation only; it isn't implemented, since changing the tie-break is an engine
code change outside this audit's scope and worth a deliberate decision rather than folding into a docs
pass.

## Lower-priority observation (not a Fit downgrade)

**territory-status-and-movement.md**, Part A re-verification, flags that the amphibious
ignored-submarine warship-escort requirement's primary enforcement moved from a whole-batch check
(`validate_amphibious_ignored_sub_warship`) to a new per-move check (`validate_escort_for_move`); the
old check now survives only as a post-commit `debug_assert!`. The two paths agree in the current test
suite, so this was correctly left as `match`, not downgraded — but a `debug_assert!` compiles out of
release profiles, so if the newer per-move check ever regresses, the old backstop would no longer catch
it silently in production. Worth a second look, not urgent.

## Clean sections

Four of the ten audits came back with **no findings at all** — every rule in scope matched the
engine exactly, including some of the most mechanically dense pages in the book:

- **strategic-bombing-raids.md** — all 12 rules match, including the optional escort/interceptor
  sub-system (gated behind `rules.options.sbr_escorts_interceptors`, off by default as the book's
  "Optional Rule" labeling implies).
- **territory-status-and-movement.md** — all 22 rules match (18 re-verified from the earlier survey
  plus 4 newly added movement-sequencing rules), after a full re-verification against commits made
  since that survey's baseline.
- **unit-profiles-sea.md** — all 13 rules match, including confirming the battleship's "Two Hits to
  Destroy" mechanic is genuinely in the 1942 2e text (not assumed from another edition) and correctly
  modeled via a per-`UnitStack` sustain-damage flag.
- **purchase-and-mobilization.md** — all 11 rules match. The book's "return over-purchased units
  for a refund" rule (p. 21) is the physical game's mitigation for a human miscount, not a second
  legal path the rule intends; the engine correctly enforces the underlying "you may only purchase
  what you can mobilize" constraint up front instead of implementing a refund feature. A follow-up
  review also proved (and empirically confirmed) that Purchase's aggregate deploy-cap check is
  mathematically sufficient to guarantee a feasible per-complex split always exists at Mobilization
  — the two-complex scenario originally flagged as a possible gap here was not actually one.
