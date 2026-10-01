//! End-to-end coverage for amphibious assault sequencing: a `PendingBattle` is keyed by the
//! invaded land, and selecting it auto-chains through every invading sea zone (and shore
//! bombardment, if selected) straight into the land battle — no second, separate
//! `ResolveCombat` action required at any step.
//!
//! Combat units use ordinary 1942 2e stats (infantry 1/2, destroyer 2/2, battleship 4/4).
//! Outcomes are pinned with forced dice — not 0-defense "never hits back" catalog tricks, which
//! future defenseless-combat auto-resolve would treat as a different code path. Each fight is
//! set up so the attacker scores the one hit that ends it and the defender misses, so a battle
//! still finishes after one `SelectDefenderCasualties` (press/retreat is never offered). This
//! keeps the tests focused on *sequencing* rather than combat-roll mechanics.

use axis_engine::domain::api::convert::test::{bombard_selection, combat_move, resolve_combat_kind, select_bombardment, select_defender_casualties};
use axis_engine::domain::api::convert::test::{
    unit_stacks_single, wire_load, wire_move_with_actions, wire_stack_carrier, wire_stack_new, wire_travel, wire_unload,
};
use axis_engine::domain::api::openapi_gen::GameConfig;
use axis_engine::domain::api::openapi_gen::GameConfigOptionalRules;
use axis_engine::domain::api::openapi_gen::{Territory, TerritoryKind, Unit};
use axis_engine::domain::catalog::test::{
    BLUE, HIT, MISS, RED, UNIT_BATTLESHIP, UNIT_DESTROYER, UNIT_INFANTRY, UNIT_TRANSPORT, alliances_axis_allies, powers_red_blue,
};
use axis_engine::domain::catalog::{Catalogs, TerritoryId};
use axis_engine::domain::combat::BattleKind;
use axis_engine::domain::pending_battle::PendingBattle;
use axis_engine::domain::phase::{CombatStep, TurnPhase};
use axis_engine::domain::ruleset::Ruleset;
use axis_engine::domain::ruleset::test::GameConfigBuilder;
use axis_engine::domain::stack::BattleSide;
use axis_engine::domain::state::GameState;
use axis_engine::random::test::TestCombatRng;

const INFANTRY: u16 = 0;
const TRANSPORT: u16 = 1;
const DESTROYER: u16 = 2;
const BATTLESHIP: u16 = 3;

fn catalog_units() -> Vec<Unit> {
    vec![UNIT_INFANTRY.clone(), UNIT_TRANSPORT.clone(), UNIT_DESTROYER.clone(), UNIT_BATTLESHIP.clone()]
}

fn build(name: &str, territories: Vec<Territory>, edges: Vec<(u16, u16)>, stacks: Vec<(u16, axis_engine::domain::api::openapi_gen::UnitStack)>) -> GameConfig {
    GameConfigBuilder::new(name)
        .alliances(alliances_axis_allies())
        .powers(powers_red_blue())
        .units(catalog_units())
        .catalog_territories(territories)
        .edges(edges)
        .stacks(stacks)
        .expect_build("test ruleset")
}

/// Answers exactly one `CombatDefenderCasualties` prompt. Callers force attacker-hit /
/// defender-miss dice for the fight that just rolled, so the battle ends on this step (the
/// attacker never takes a hit, so press/retreat is never offered). Left as a single step, not a
/// loop, so callers can observe each auto-chained hop in between — a chained sea-to-sea or
/// sea-to-land transition reaches `CombatDefenderCasualties` again immediately, within the very
/// call that answers the previous one. The next fight's dice are rolled inside that same call,
/// so re-force rolls *before* answering when the chained battle's die count differs.
fn answer_defender_casualties<'a>(state: &mut GameState<'a>, catalogs: &Catalogs<'a>, ruleset: &Ruleset<'a>, rng: &mut TestCombatRng) {
    assert_eq!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::Casualties {
                battleside: BattleSide::Defender,
                firststrike: false
            }
        },
        "expected a defender-casualties prompt"
    );
    let battle = state.active_battle.as_ref().expect("defender casualties phase implies an active battle");
    let hits = battle.attacker_hits.total();
    let territory = battle.territory.id;
    let defender_unit = if battle.territory.kind == TerritoryKind::Sea { DESTROYER } else { INFANTRY };
    let available =
        state.board.stacks_in(territory).iter().filter(|s| s.power.id.get() == BLUE && s.unit.id.get() == defender_unit).map(|s| s.count).sum::<u16>();
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &select_defender_casualties(unit_stacks_single(wire_stack_new(BLUE, defender_unit, hits.min(available)))),
            rng,
        )
        .unwrap();
}

/// Red Shore -> Pickup (friendly sea) -> Channel (sea, Blue destroyer defends) -> Blue Beach
/// (land, Blue infantry defends): the minimal single sea zone, single land amphibious assault.
/// The transport loads in Pickup; Channel is already hostile.
fn single_channel_config() -> GameConfig {
    build(
        "amphibious-auto-chain-basic",
        vec![Territory::land(1, RED), Territory::sea(), Territory::land(1, BLUE), Territory::sea()],
        vec![(0, 1), (1, 2), (0, 3), (3, 1)],
        vec![
            (0, wire_stack_new(RED, INFANTRY, 2)),
            (3, wire_stack_carrier(RED, TRANSPORT, Vec::new())),
            (1, wire_stack_new(RED, DESTROYER, 1)),
            (1, wire_stack_new(BLUE, DESTROYER, 1)),
            (2, wire_stack_new(BLUE, INFANTRY, 1)),
        ],
    )
}

#[test]
fn sea_battle_auto_chains_into_land_battle_without_a_second_action() {
    let mut rng = TestCombatRng::new();
    // Channel: transport (atk 0, no dice) + destroyer (atk 2) vs destroyer (def 2).
    // Zero-attack units do not consume forced rolls (`roll_hits` short-circuits on threshold 0).
    rng.force_rolls_cycling([HIT, MISS]);
    let game_config = single_channel_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move(vec![wire_move_with_actions(
                3u16,
                [wire_load(0u16, wire_stack_new(RED, INFANTRY, 2)), wire_travel(1u16), wire_unload(2u16)],
                wire_stack_carrier(RED, TRANSPORT, Vec::new()),
            )]),
            &mut rng,
        )
        .unwrap();

    let pending = state.pending_battles(&ruleset.board);
    assert_eq!(
        pending,
        vec![PendingBattle::new(2u16, BattleKind::Amphibious)],
        "the assault is one pending battle keyed by the invaded land, not the sea zone"
    );

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &resolve_combat_kind(2u16, BattleKind::Amphibious),
            &mut rng,
        )
        .unwrap();
    assert_eq!(
        state.active_battle.as_ref().unwrap().territory.id,
        TerritoryId::new(1),
        "opens the Channel sea battle first"
    );
    assert_eq!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::Casualties {
                battleside: BattleSide::Defender,
                firststrike: false
            }
        }
    );

    // Answering Channel's defender casualties auto-chains straight into the land battle — no
    // second `ResolveCombat` was issued. Land is 2 infantry (atk 1) vs 1 infantry (def 2).
    rng.force_rolls_cycling([HIT, MISS, MISS]);
    answer_defender_casualties(&mut state, &catalogs, &ruleset, &mut rng);

    let battle = state.active_battle.as_ref().expect("auto-chained straight into the land battle");
    assert_eq!(battle.territory.id, TerritoryId::new(2));
    assert_eq!(battle.kind, BattleKind::Amphibious);
    assert_eq!(
        battle.amphibious_target, None,
        "the land battle resets the amphibious target, since it identifies the land itself"
    );
    assert_eq!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::Casualties {
                battleside: BattleSide::Defender,
                firststrike: false
            }
        },
        "no bombard commitment here, straight to round 1"
    );

    answer_defender_casualties(&mut state, &catalogs, &ruleset, &mut rng);

    assert!(state.active_battle.is_none());
    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    assert_eq!(
        state.owner(TerritoryId::new(2)).unwrap().id.get(),
        RED,
        "attacker captures the now-undefended land"
    );
}

#[test]
fn two_invading_sea_zones_auto_chain_before_the_land_battle() {
    let mut rng = TestCombatRng::new();
    // Each contested sea: transport (atk 0) + destroyer vs destroyer — one attack die + one defense.
    rng.force_rolls_cycling([HIT, MISS]);
    let game_config = build(
        "amphibious-auto-chain-two-seas",
        vec![
            Territory::land(1, RED),
            Territory::sea(),
            Territory::sea(),
            Territory::land(1, BLUE),
            Territory::sea(),
            Territory::sea(),
        ],
        vec![(0, 1), (0, 2), (1, 3), (2, 3), (0, 4), (4, 1), (0, 5), (5, 2)],
        vec![
            (0, wire_stack_new(RED, INFANTRY, 4)),
            (4, wire_stack_carrier(RED, TRANSPORT, Vec::new())),
            (1, wire_stack_new(RED, DESTROYER, 1)),
            (1, wire_stack_new(BLUE, DESTROYER, 1)),
            (5, wire_stack_carrier(RED, TRANSPORT, Vec::new())),
            (2, wire_stack_new(RED, DESTROYER, 1)),
            (2, wire_stack_new(BLUE, DESTROYER, 1)),
            (3, wire_stack_new(BLUE, INFANTRY, 1)),
        ],
    );
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move(vec![
                wire_move_with_actions(
                    4u16,
                    [wire_load(0u16, wire_stack_new(RED, INFANTRY, 2)), wire_travel(1u16), wire_unload(3u16)],
                    wire_stack_carrier(RED, TRANSPORT, Vec::new()),
                ),
                wire_move_with_actions(
                    5u16,
                    [wire_load(0u16, wire_stack_new(RED, INFANTRY, 2)), wire_travel(2u16), wire_unload(3u16)],
                    wire_stack_carrier(RED, TRANSPORT, Vec::new()),
                ),
            ]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(
        state.pending_battles(&ruleset.board),
        vec![PendingBattle::new(3u16, BattleKind::Amphibious)],
        "both invading sea zones are subsumed into the single land-keyed pending battle"
    );

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &resolve_combat_kind(3u16, BattleKind::Amphibious),
            &mut rng,
        )
        .unwrap();
    let first_sea = state.active_battle.as_ref().unwrap().territory.id;
    assert_eq!(first_sea, TerritoryId::new(1), "lowest territory id resolves first (TODO: player choice)");

    // Answering Channel A's defender casualties auto-chains straight into Channel B, not back to
    // `CombatSelectBattle`.
    answer_defender_casualties(&mut state, &catalogs, &ruleset, &mut rng);
    let second_battle = state.active_battle.as_ref().expect("auto-chained into Channel B");
    assert_eq!(second_battle.territory.id, TerritoryId::new(2));
    assert_eq!(second_battle.kind, BattleKind::Amphibious);

    // Both sea zones clear — now auto-chained into the land battle itself (4 infantry vs 1).
    rng.force_rolls_cycling([HIT, HIT, HIT, HIT, MISS]);
    answer_defender_casualties(&mut state, &catalogs, &ruleset, &mut rng);
    let land_battle = state.active_battle.as_ref().expect("auto-chained into the land battle");
    assert_eq!(land_battle.territory.id, TerritoryId::new(3));
    assert_eq!(land_battle.kind, BattleKind::Amphibious);
    assert_eq!(
        land_battle.amphibious_target, None,
        "the land battle resets the amphibious target, since it identifies the land itself"
    );

    answer_defender_casualties(&mut state, &catalogs, &ruleset, &mut rng);
    assert_eq!(state.phase, TurnPhase::NoncombatMove);
}

#[test]
fn shared_sea_zone_auto_continues_only_the_selected_lands_assault() {
    let mut rng = TestCombatRng::new();
    // Two transports (atk 0) + destroyer vs destroyer — only the destroyer rolls.
    rng.force_rolls_cycling([HIT, MISS]);
    let mut two_transports = wire_stack_carrier(RED, TRANSPORT, Vec::new());
    two_transports.count = 2;
    let game_config = build(
        "amphibious-auto-chain-shared-sea",
        vec![
            Territory::land(1, RED),
            Territory::sea(),
            Territory::land(1, BLUE),
            Territory::land(1, BLUE),
            Territory::sea(),
        ],
        vec![(0, 1), (1, 2), (1, 3), (0, 4), (4, 1)],
        vec![
            (0, wire_stack_new(RED, INFANTRY, 4)),
            (4, two_transports),
            (1, wire_stack_new(RED, DESTROYER, 1)),
            (1, wire_stack_new(BLUE, DESTROYER, 1)),
            (2, wire_stack_new(BLUE, INFANTRY, 1)),
            (3, wire_stack_new(BLUE, INFANTRY, 1)),
        ],
    );
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move(vec![
                wire_move_with_actions(
                    4u16,
                    [wire_load(0u16, wire_stack_new(RED, INFANTRY, 2)), wire_travel(1u16), wire_unload(2u16)],
                    wire_stack_carrier(RED, TRANSPORT, Vec::new()),
                ),
                wire_move_with_actions(
                    4u16,
                    [wire_load(0u16, wire_stack_new(RED, INFANTRY, 2)), wire_travel(1u16), wire_unload(3u16)],
                    wire_stack_carrier(RED, TRANSPORT, Vec::new()),
                ),
            ]),
            &mut rng,
        )
        .unwrap();

    let pending = state.pending_battles(&ruleset.board);
    assert!(pending.contains(&PendingBattle::new(2u16, BattleKind::Amphibious)));
    assert!(pending.contains(&PendingBattle::new(3u16, BattleKind::Amphibious)));

    // Pick land A; this opens the (shared) Channel battle.
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &resolve_combat_kind(2u16, BattleKind::Amphibious),
            &mut rng,
        )
        .unwrap();
    assert_eq!(state.active_battle.as_ref().unwrap().territory.id, TerritoryId::new(1));
    // Land A is 2 infantry vs 1; those dice are rolled as this answer auto-chains.
    rng.force_rolls_cycling([HIT, MISS, MISS]);
    answer_defender_casualties(&mut state, &catalogs, &ruleset, &mut rng);

    // Land A auto-continues into its own land battle...
    let battle = state.active_battle.as_ref().expect("auto-chained into land A");
    assert_eq!(battle.territory.id, TerritoryId::new(2));
    assert_eq!(battle.kind, BattleKind::Amphibious);
    assert_eq!(
        battle.amphibious_target, None,
        "the land battle resets the amphibious target, since it identifies the land itself"
    );
    // ...but land B, whose only invading sea zone also just cleared, was not auto-opened — it's
    // a separate assault the player didn't pick.
    let pending_after = state.pending_battles(&ruleset.board);
    assert!(
        pending_after.contains(&PendingBattle::new(3u16, BattleKind::Amphibious)),
        "land B is independently resolvable now"
    );

    answer_defender_casualties(&mut state, &catalogs, &ruleset, &mut rng);
    assert!(state.active_battle.is_none());
    assert_eq!(state.phase, TurnPhase::CombatSelectBattle, "land B still needs its own explicit pick");
}

/// Blue Beach invaded from two sea zones: Channel (contested — must be fought) and Home Sea
/// (uncontested, but also unloaded troops so a battleship there may bombard). The Battleship
/// sits in Home Sea, which never hosts a battle, so it stays bombard-eligible.
fn bombard_via_chain_config() -> GameConfig {
    build(
        "amphibious-auto-chain-bombard",
        vec![
            Territory::land(1, RED),
            Territory::sea(),
            Territory::sea(),
            Territory::land(1, BLUE),
            Territory::sea(),
        ],
        vec![(0, 1), (1, 3), (0, 2), (2, 3), (0, 4), (4, 1)],
        vec![
            (0, wire_stack_new(RED, INFANTRY, 4)),
            (4, wire_stack_carrier(RED, TRANSPORT, Vec::new())),
            (1, wire_stack_new(RED, DESTROYER, 1)),
            (1, wire_stack_new(BLUE, DESTROYER, 1)),
            (2, wire_stack_carrier(RED, TRANSPORT, Vec::new())),
            (2, wire_stack_new(RED, BATTLESHIP, 1)),
            (3, wire_stack_new(BLUE, INFANTRY, 1)),
        ],
    )
}

#[test]
fn bombard_fires_after_the_auto_chained_sea_battle() {
    let mut rng = TestCombatRng::new();
    // Channel: transport (atk 0) + destroyer vs destroyer.
    rng.force_rolls_cycling([HIT, MISS]);
    let game_config = bombard_via_chain_config();
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move(vec![
                wire_move_with_actions(
                    4u16,
                    [wire_load(0u16, wire_stack_new(RED, INFANTRY, 2)), wire_travel(1u16), wire_unload(3u16)],
                    wire_stack_carrier(RED, TRANSPORT, Vec::new()),
                ),
                wire_move_with_actions(
                    2u16,
                    [wire_load(0u16, wire_stack_new(RED, INFANTRY, 2)), wire_unload(3u16)],
                    wire_stack_carrier(RED, TRANSPORT, Vec::new()),
                ),
            ]),
            &mut rng,
        )
        .unwrap();

    assert_eq!(
        state.pending_battles(&ruleset.board),
        vec![PendingBattle::new(3u16, BattleKind::Amphibious)],
        "Home Sea is uncontested so only Channel gates the assault"
    );

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &resolve_combat_kind(3u16, BattleKind::Amphibious),
            &mut rng,
        )
        .unwrap();
    assert_eq!(
        state.active_battle.as_ref().unwrap().territory.id,
        TerritoryId::new(1),
        "Channel is the only contested invading sea zone"
    );

    answer_defender_casualties(&mut state, &catalogs, &ruleset, &mut rng);

    let battle = state.active_battle.as_ref().expect("auto-chained into the land battle");
    assert_eq!(battle.territory.id, TerritoryId::new(3));
    assert_eq!(battle.kind, BattleKind::Amphibious);
    assert_eq!(
        battle.amphibious_target, None,
        "the land battle resets the amphibious target, since it identifies the land itself"
    );
    assert_eq!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::SelectBombardment
        },
        "the battleship in the untouched Home Sea is eligible after the Channel sea battle"
    );

    rng.constant(HIT);
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &select_bombardment(vec![bombard_selection(2u16, 3u16, wire_stack_new(RED, BATTLESHIP, 1))]),
            &mut rng,
        )
        .unwrap();
    assert_eq!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::BombardCasualties
        }
    );
}

#[test]
fn bombard_fires_immediately_when_no_sea_combat_is_needed() {
    let mut rng = TestCombatRng::new();
    rng.constant(HIT);
    let game_config = build(
        "amphibious-auto-chain-bombard-no-sea-combat",
        vec![Territory::land(1, RED), Territory::sea(), Territory::land(1, BLUE)],
        vec![(0, 1), (1, 2)],
        vec![
            (0, wire_stack_new(RED, INFANTRY, 2)),
            (1, wire_stack_carrier(RED, TRANSPORT, Vec::new())),
            (1, wire_stack_new(RED, BATTLESHIP, 1)),
            (2, wire_stack_new(BLUE, INFANTRY, 1)),
        ],
    );
    let catalogs = game_config.try_catalogs().expect("validated");
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(&catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &combat_move(vec![wire_move_with_actions(
                1u16,
                [wire_load(0u16, wire_stack_new(RED, INFANTRY, 2)), wire_unload(2u16)],
                wire_stack_carrier(RED, TRANSPORT, Vec::new()),
            )]),
            &mut rng,
        )
        .unwrap();

    // No defenders at all in Home Sea, so the land shows up as `Regular` from the very start —
    // the same `attempt_resolve_combat` path as every other step, just with zero hops first.
    assert_eq!(state.pending_battles(&ruleset.board), vec![PendingBattle::new(2u16, BattleKind::Amphibious)]);

    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &resolve_combat_kind(2u16, BattleKind::Amphibious),
            &mut rng,
        )
        .unwrap();
    let battle = state.active_battle.as_ref().unwrap();
    assert_eq!(battle.territory.id, TerritoryId::new(2));
    assert_eq!(battle.kind, BattleKind::Amphibious);
    assert_eq!(
        battle.amphibious_target, None,
        "the land battle resets the amphibious target, since it identifies the land itself"
    );
    assert_eq!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::SelectBombardment
        },
        "bombard select is offered on the very first action, no chain needed"
    );
    state
        .play_wire(
            &catalogs,
            &ruleset,
            &GameConfigOptionalRules::default(),
            &select_bombardment(vec![bombard_selection(1u16, 2u16, wire_stack_new(RED, BATTLESHIP, 1))]),
            &mut rng,
        )
        .unwrap();
    assert_eq!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::BombardCasualties
        }
    );
}
