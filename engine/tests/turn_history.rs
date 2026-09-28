use axis_engine::action::{MobilizationError, NextPhaseError, legal_retreat_destinations};
use axis_engine::domain::api::convert::test::{
    combat_move, empty_combat_move, empty_noncombat_move, mobilization_on, noncombat_move, purchase_orders, purchase_stack, resolve_combat, retreat,
    select_attacker_casualty, select_defender_casualty,
};
use axis_engine::domain::api::convert::test::{empty_purchases, unit_stacks_single, wire_move_new, wire_stack_aircraft, wire_stack_carrier, wire_stack_new};
use axis_engine::domain::api::game_config::EngineGameConfig;
use axis_engine::domain::api::openapi_gen::Territory;
use axis_engine::domain::catalog::catalogs::test::{
    HIT, MISS, UNIT_DESTROYER, UNIT_FIGHTER, UNIT_INFANTRY, UNIT_SUBMARINE, UNIT_TRANSPORT, alliances_axis_allies, powers_red_blue,
};
use axis_engine::domain::catalog::ids::test::*;
use axis_engine::domain::catalog::{CatalogResolved, Catalogs, PowerId, StructureDef, StructureId, TerritoryDef, TerritoryId};
use axis_engine::domain::combat::CombatError;
use axis_engine::domain::phase::TurnPhase;
use axis_engine::domain::ruleset::Ruleset;
use axis_engine::domain::state::GameState;
use axis_engine::domain::structure::StructurePlacement;
use axis_engine::random::test::TestCombatRng;

#[test]
fn mobilization_rejects_ic_not_controlled_since_turn_start() {
    let mut rng = TestCombatRng::new();
    let game_config = EngineGameConfig::example_tiny();
    let catalogs = &game_config.catalogs;
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(catalogs, &ruleset);
    let westland = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(WESTLAND)));
    let ic = StructureDef::expect_from_wire(&catalogs, &(StructureId::new(0)));

    state.play_wire(catalogs, &ruleset, &purchase_stack(RED, INFANTRY, 1), &mut rng).unwrap();
    state.play_wire(catalogs, &ruleset, &empty_combat_move(), &mut rng).unwrap();
    state.play_wire(catalogs, &ruleset, &empty_noncombat_move(), &mut rng).unwrap();

    state.structures.insert(westland, StructurePlacement { structure: ic, damage: 0 });
    state.control.insert(westland, state.current_power());

    let err = state
        .play_wire(
            catalogs,
            &ruleset,
            &mobilization_on(westland.id, unit_stacks_single(wire_stack_new(RED, INFANTRY, 1))),
            &mut rng,
        )
        .unwrap_err();
    assert_eq!(err, NextPhaseError::Mobilization(MobilizationError::NotControlledSinceTurnStart(westland.id)));
}

#[test]
fn air_landing_rejects_ally_territory_lost_since_turn_start() {
    let mut rng = TestCombatRng::new();
    const RED_HOME: u16 = 0;
    const BLUE_HOME: u16 = 1;
    const FIGHTER: u16 = 0;
    let game_config = EngineGameConfig::from_parts(
        "ally-landing-turn-history",
        alliances_axis_allies(),
        powers_red_blue(),
        vec![UNIT_FIGHTER.unit.clone()],
        vec![Territory::land(2, RED), Territory::land(2, BLUE)],
        vec![],
        vec![(RED_HOME, BLUE_HOME)],
        vec![(RED_HOME, wire_stack_aircraft(RED, FIGHTER, 1, 4))],
        Vec::<(u16, u16)>::new(),
    )
    .expect("ruleset");
    let catalogs = &game_config.catalogs;
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(catalogs, &ruleset);
    let blue_home = TerritoryDef::expect_from_wire(&catalogs, &(TerritoryId::new(BLUE_HOME)));

    state.play_wire(catalogs, &ruleset, &purchase_orders(empty_purchases()), &mut rng).unwrap();
    state.play_wire(catalogs, &ruleset, &empty_combat_move(), &mut rng).unwrap();
    state.control.insert(blue_home, state.current_power());

    let err = state
        .play_wire(
            catalogs,
            &ruleset,
            &noncombat_move(vec![wire_move_new([RED_HOME, BLUE_HOME], wire_stack_aircraft(RED, FIGHTER, 1, 4))]),
            &mut rng,
        )
        .unwrap_err();
    assert!(matches!(err, NextPhaseError::MovementError(_)));
    assert_eq!(state.phase, TurnPhase::NoncombatMove);
}

#[test]
fn land_combat_without_combat_unload_is_not_amphibious_sea_battle() {
    let mut rng = TestCombatRng::new();
    const RED_SHORE: u16 = 0;
    const BLUE_BEACH: u16 = 1;
    const CHANNEL: u16 = 2;
    const INFANTRY: u16 = 0;
    const TRANSPORT: u16 = 1;
    let game_config = EngineGameConfig::from_parts(
        "walked-not-amphibious",
        alliances_axis_allies(),
        powers_red_blue(),
        vec![UNIT_INFANTRY.unit.clone(), UNIT_TRANSPORT.unit.clone()],
        vec![Territory::land(1, RED), Territory::land(1, BLUE), Territory::sea()],
        vec![],
        vec![(RED_SHORE, BLUE_BEACH), (BLUE_BEACH, CHANNEL)],
        vec![
            (RED_SHORE, wire_stack_new(RED, INFANTRY, 2)),
            (BLUE_BEACH, wire_stack_new(BLUE, INFANTRY, 1)),
            (CHANNEL, wire_stack_carrier(RED, TRANSPORT, Vec::new())),
        ],
        Vec::<(u16, u16)>::new(),
    )
    .expect("ruleset");
    let catalogs = &game_config.catalogs;
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;

    state
        .play_wire(
            catalogs,
            &ruleset,
            &combat_move(vec![wire_move_new([RED_SHORE, BLUE_BEACH], wire_stack_new(RED, INFANTRY, 2))]),
            &mut rng,
        )
        .unwrap();

    let pending = state.pending_battles(&ruleset.board);
    assert!(pending.iter().any(|battle| battle.territory == TerritoryId::new(BLUE_BEACH)));
    assert!(!pending.iter().any(|battle| battle.territory == TerritoryId::new(CHANNEL)));
}

#[test]
fn retreat_rejects_destination_not_used_as_attack_source() {
    let mut rng = TestCombatRng::new();
    rng.constant(MISS);
    const LAND_A: u16 = 0;
    const LAND_B: u16 = 1;
    const LAND_C: u16 = 2;
    let game_config = EngineGameConfig::from_parts(
        "retreat-attack-source",
        alliances_axis_allies(),
        powers_red_blue(),
        vec![UNIT_INFANTRY.unit.clone()],
        vec![Territory::land(2, RED), Territory::land(2, BLUE), Territory::land(2, BLUE)],
        vec![],
        vec![(LAND_A, LAND_B), (LAND_B, LAND_C)],
        vec![(LAND_A, wire_stack_new(RED, INFANTRY, 3)), (LAND_B, wire_stack_new(BLUE, INFANTRY, 1))],
        Vec::<(u16, u16)>::new(),
    )
    .expect("ruleset");
    let catalogs = &game_config.catalogs;
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            catalogs,
            &ruleset,
            &combat_move(vec![wire_move_new([LAND_A, LAND_B], wire_stack_new(RED, INFANTRY, 3))]),
            &mut rng,
        )
        .unwrap();
    state.play_wire(catalogs, &ruleset, &resolve_combat(TerritoryId::new(LAND_B)), &mut rng).unwrap();
    assert_eq!(state.phase, TurnPhase::CombatAttackerDecision);

    let err = state.play_wire(catalogs, &ruleset, &retreat(TerritoryId::new(LAND_C)), &mut rng).unwrap_err();
    assert_eq!(err, NextPhaseError::Combat(CombatError::InvalidRetreat(TerritoryId::new(LAND_C))));
}

#[test]
fn retreat_allows_destination_matching_combat_move_origin() {
    let mut rng = TestCombatRng::new();
    rng.constant(MISS);
    let game_config = EngineGameConfig::from_parts(
        "retreat-turn-history",
        alliances_axis_allies(),
        powers_red_blue(),
        vec![UNIT_INFANTRY.unit.clone()],
        vec![Territory::land(2, RED), Territory::land(2, BLUE)],
        vec![],
        vec![(HOME_A, HOME_B)],
        vec![(HOME_A, wire_stack_new(RED, INFANTRY, 3)), (HOME_B, wire_stack_new(BLUE, INFANTRY, 1))],
        Vec::<(u16, u16)>::new(),
    )
    .expect("retreat-turn-history ruleset");
    let catalogs = &game_config.catalogs;
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            catalogs,
            &ruleset,
            &combat_move(vec![wire_move_new([HOME_A, HOME_B], wire_stack_new(RED, INFANTRY, 3))]),
            &mut rng,
        )
        .unwrap();
    state.play_wire(catalogs, &ruleset, &resolve_combat(TerritoryId::new(HOME_B)), &mut rng).unwrap();
    assert_eq!(state.phase, TurnPhase::CombatAttackerDecision);

    state.play_wire(catalogs, &ruleset, &retreat(TerritoryId::new(HOME_A)), &mut rng).unwrap();

    assert!(state.active_battle.is_none());
    assert_eq!(state.phase, TurnPhase::NoncombatMove);
    let red_in_a: u16 =
        state.board.stacks_in(TerritoryId::new(HOME_A)).iter().filter(|s| s.power.id == axis_engine::domain::catalog::PowerId::new(RED)).map(|s| s.count).sum();
    assert!(red_in_a > 0);
}

#[test]
fn retreat_rejects_air_only_attack_source() {
    let mut rng = TestCombatRng::new();
    rng.constant(MISS);
    const LAND_A: u16 = 0;
    const LAND_B: u16 = 1;
    const LAND_C: u16 = 2;
    const FIGHTER: u16 = 1;
    let game_config = EngineGameConfig::from_parts(
        "retreat-air-source",
        alliances_axis_allies(),
        powers_red_blue(),
        vec![UNIT_INFANTRY.unit.clone(), UNIT_FIGHTER.unit.clone()],
        vec![Territory::land(2, RED), Territory::land(2, BLUE), Territory::land(2, RED)],
        vec![],
        vec![(LAND_A, LAND_B), (LAND_C, LAND_B)],
        vec![
            (LAND_A, wire_stack_new(RED, INFANTRY, 3)),
            (LAND_C, wire_stack_aircraft(RED, FIGHTER, 1, 4)),
            (LAND_B, wire_stack_new(BLUE, INFANTRY, 1)),
        ],
        Vec::<(u16, u16)>::new(),
    )
    .expect("ruleset");
    let catalogs = &game_config.catalogs;
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(catalogs, &ruleset);
    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            catalogs,
            &ruleset,
            &combat_move(vec![
                wire_move_new([LAND_A, LAND_B], wire_stack_new(RED, INFANTRY, 3)),
                wire_move_new([LAND_C, LAND_B], wire_stack_aircraft(RED, FIGHTER, 1, 4)),
            ]),
            &mut rng,
        )
        .unwrap();
    assert!(
        !state.turn_history.valid_retreat_destination(TerritoryId::new(LAND_B), TerritoryId::new(LAND_C)),
        "air origin must not be a retreat destination"
    );
    assert!(state.turn_history.valid_retreat_destination(TerritoryId::new(LAND_B), TerritoryId::new(LAND_A)));

    state.play_wire(catalogs, &ruleset, &resolve_combat(TerritoryId::new(LAND_B)), &mut rng).unwrap();
    assert_eq!(state.phase, TurnPhase::CombatAttackerDecision);

    let err = state.play_wire(catalogs, &ruleset, &retreat(TerritoryId::new(LAND_C)), &mut rng).unwrap_err();
    assert_eq!(err, NextPhaseError::Combat(CombatError::InvalidRetreat(TerritoryId::new(LAND_C))));
}

/// Play one regular combat round of all-misses through to press/retreat (no first-strike units).
fn resolve_sea_to_attacker_decision<'a>(
    state: &mut GameState<'a>,
    catalogs: &'a Catalogs,
    ruleset: &Ruleset<'a>,
    battle: TerritoryId,
    rng: &mut TestCombatRng,
) {
    rng.constant(MISS);
    state.play_wire(catalogs, ruleset, &resolve_combat(battle), rng).unwrap();
    assert_eq!(state.phase, TurnPhase::CombatAttackerDecision);
}

#[test]
fn sea_retreat_rejects_origin_that_was_hostile_at_turn_start() {
    let mut rng = TestCombatRng::new();
    const SEA_A: u16 = 0;
    const SEA_B: u16 = 1;
    const DESTROYER: u16 = 0;
    let game_config = EngineGameConfig::from_parts(
        "sea-retreat-hostile-origin",
        alliances_axis_allies(),
        powers_red_blue(),
        vec![UNIT_DESTROYER.unit.clone()],
        vec![Territory::sea(), Territory::sea()],
        vec![],
        vec![(SEA_A, SEA_B)],
        vec![
            (SEA_A, wire_stack_new(RED, DESTROYER, 1)),
            (SEA_A, wire_stack_new(BLUE, DESTROYER, 1)),
            (SEA_B, wire_stack_new(BLUE, DESTROYER, 1)),
        ],
        Vec::<(u16, u16)>::new(),
    )
    .expect("ruleset");
    let catalogs = &game_config.catalogs;
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(catalogs, &ruleset);
    assert!(!state.turn_history.sea_was_friendly_at_turn_start(TerritoryId::new(SEA_A)));
    assert!(!state.turn_history.sea_was_friendly_at_turn_start(TerritoryId::new(SEA_B)));

    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            catalogs,
            &ruleset,
            &combat_move(vec![wire_move_new([SEA_A, SEA_B], wire_stack_new(RED, DESTROYER, 1))]),
            &mut rng,
        )
        .unwrap();
    assert!(state.turn_history.valid_retreat_destination(TerritoryId::new(SEA_B), TerritoryId::new(SEA_A)));

    resolve_sea_to_attacker_decision(&mut state, catalogs, &ruleset, TerritoryId::new(SEA_B), &mut rng);

    assert!(
        !legal_retreat_destinations(&state, &ruleset.board).contains(&Some(TerritoryId::new(SEA_A))),
        "hostile-at-start origin must not appear in legal retreat destinations"
    );
    let err = state.play_wire(catalogs, &ruleset, &retreat(TerritoryId::new(SEA_A)), &mut rng).unwrap_err();
    assert_eq!(err, NextPhaseError::Combat(CombatError::InvalidRetreat(TerritoryId::new(SEA_A))));
}

#[test]
fn sea_retreat_rejects_zone_cleared_earlier_this_turn_if_hostile_at_start() {
    let mut rng = TestCombatRng::new();
    const SEA_A: u16 = 0;
    const SEA_B: u16 = 1;
    const SEA_C: u16 = 2;
    const DESTROYER: u16 = 0;
    let game_config = EngineGameConfig::from_parts(
        "sea-retreat-cleared-earlier",
        alliances_axis_allies(),
        powers_red_blue(),
        vec![UNIT_DESTROYER.unit.clone()],
        vec![Territory::sea(), Territory::sea(), Territory::sea()],
        vec![],
        vec![(SEA_A, SEA_B), (SEA_B, SEA_C)],
        vec![
            (SEA_A, wire_stack_new(RED, DESTROYER, 2)),
            (SEA_B, wire_stack_new(RED, DESTROYER, 1)),
            (SEA_B, wire_stack_new(BLUE, DESTROYER, 1)),
            (SEA_C, wire_stack_new(BLUE, DESTROYER, 1)),
        ],
        Vec::<(u16, u16)>::new(),
    )
    .expect("ruleset");
    let catalogs = &game_config.catalogs;
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(catalogs, &ruleset);
    assert!(!state.turn_history.sea_was_friendly_at_turn_start(TerritoryId::new(SEA_B)));

    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            catalogs,
            &ruleset,
            &combat_move(vec![
                wire_move_new([SEA_A, SEA_B], wire_stack_new(RED, DESTROYER, 2)),
                wire_move_new([SEA_B, SEA_C], wire_stack_new(RED, DESTROYER, 1)),
            ]),
            &mut rng,
        )
        .unwrap();
    assert!(state.turn_history.valid_retreat_destination(TerritoryId::new(SEA_C), TerritoryId::new(SEA_B)));

    // Win Sea B first: 2 attackers + 1 defender all hit → blue wiped, one red remains; no press/retreat.
    rng.constant(HIT);
    state.play_wire(catalogs, &ruleset, &resolve_combat(TerritoryId::new(SEA_B)), &mut rng).unwrap();
    while state.active_battle.is_some() {
        match state.phase {
            TurnPhase::CombatDefenderCasualties => {
                let hits = state.active_battle.as_ref().unwrap().attacker_hits.total();
                let available: u16 = state.board.stacks_in(TerritoryId::new(SEA_B)).iter().filter(|s| s.power.id == PowerId::new(BLUE)).map(|s| s.count).sum();
                state.play_wire(catalogs, &ruleset, &select_defender_casualty(BLUE, DESTROYER, hits.min(available)), &mut rng).unwrap();
            }
            TurnPhase::CombatAttackerCasualties => {
                let hits = state.active_battle.as_ref().unwrap().defender_hits.total();
                let available: u16 = state.board.stacks_in(TerritoryId::new(SEA_B)).iter().filter(|s| s.power.id == PowerId::new(RED)).map(|s| s.count).sum();
                state.play_wire(catalogs, &ruleset, &select_attacker_casualty(RED, DESTROYER, hits.min(available)), &mut rng).unwrap();
            }
            other => panic!("unexpected phase while clearing Sea B: {other:?}"),
        }
    }
    assert!(
        state.is_territory_friendly(TerritoryDef::expect_from_wire(catalogs, &(TerritoryId::new(SEA_B))), state.current_power()),
        "Sea B is empty/friendly on the live board after the first battle"
    );

    resolve_sea_to_attacker_decision(&mut state, catalogs, &ruleset, TerritoryId::new(SEA_C), &mut rng);

    assert!(!legal_retreat_destinations(&state, &ruleset.board).contains(&Some(TerritoryId::new(SEA_B))));
    let err = state.play_wire(catalogs, &ruleset, &retreat(TerritoryId::new(SEA_B)), &mut rng).unwrap_err();
    assert_eq!(err, NextPhaseError::Combat(CombatError::InvalidRetreat(TerritoryId::new(SEA_B))));
}

#[test]
fn sea_retreat_allows_empty_friendly_route_established_from_hostile_start() {
    let mut rng = TestCombatRng::new();
    const SEA_HOSTILE: u16 = 0;
    const SEA_ROUTE: u16 = 1;
    const DESTROYER: u16 = 0;
    let game_config = EngineGameConfig::from_parts(
        "sea-retreat-establish-route",
        alliances_axis_allies(),
        powers_red_blue(),
        vec![UNIT_DESTROYER.unit.clone()],
        vec![Territory::sea(), Territory::sea()],
        vec![],
        vec![(SEA_HOSTILE, SEA_ROUTE)],
        vec![
            (SEA_HOSTILE, wire_stack_new(RED, DESTROYER, 1)),
            (SEA_HOSTILE, wire_stack_new(BLUE, DESTROYER, 1)),
        ],
        Vec::<(u16, u16)>::new(),
    )
    .expect("ruleset");
    let catalogs = &game_config.catalogs;
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(catalogs, &ruleset);
    assert!(!state.turn_history.sea_was_friendly_at_turn_start(TerritoryId::new(SEA_HOSTILE)));
    assert!(state.turn_history.sea_was_friendly_at_turn_start(TerritoryId::new(SEA_ROUTE)));

    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            catalogs,
            &ruleset,
            &combat_move(vec![wire_move_new([SEA_HOSTILE, SEA_ROUTE, SEA_HOSTILE], wire_stack_new(RED, DESTROYER, 1))]),
            &mut rng,
        )
        .unwrap();
    assert!(state.turn_history.valid_retreat_destination(TerritoryId::new(SEA_HOSTILE), TerritoryId::new(SEA_ROUTE)));

    resolve_sea_to_attacker_decision(&mut state, catalogs, &ruleset, TerritoryId::new(SEA_HOSTILE), &mut rng);

    assert!(legal_retreat_destinations(&state, &ruleset.board).contains(&Some(TerritoryId::new(SEA_ROUTE))));
    state.play_wire(catalogs, &ruleset, &retreat(TerritoryId::new(SEA_ROUTE)), &mut rng).unwrap();
    assert!(state.active_battle.is_none());
    let red_in_route: u16 = state.board.stacks_in(TerritoryId::new(SEA_ROUTE)).iter().filter(|s| s.power.id == PowerId::new(RED)).map(|s| s.count).sum();
    assert_eq!(red_in_route, 1);
}

#[test]
fn sea_retreat_allows_origin_with_only_enemy_passive_at_turn_start() {
    let mut rng = TestCombatRng::new();
    const SEA_A: u16 = 0;
    const SEA_B: u16 = 1;
    const DESTROYER: u16 = 0;
    const SUBMARINE: u16 = 1;
    let game_config = EngineGameConfig::from_parts(
        "sea-retreat-passive-origin",
        alliances_axis_allies(),
        powers_red_blue(),
        vec![UNIT_DESTROYER.unit.clone(), UNIT_SUBMARINE.unit.clone()],
        vec![Territory::sea(), Territory::sea()],
        vec![],
        vec![(SEA_A, SEA_B)],
        vec![
            (SEA_A, wire_stack_new(RED, DESTROYER, 1)),
            (SEA_A, wire_stack_new(BLUE, SUBMARINE, 1)),
            (SEA_B, wire_stack_new(BLUE, DESTROYER, 1)),
        ],
        Vec::<(u16, u16)>::new(),
    )
    .expect("ruleset");
    let catalogs = &game_config.catalogs;
    let ruleset = game_config.ruleset();
    let mut state = GameState::from_game_config(catalogs, &ruleset);
    assert!(
        state.turn_history.sea_was_friendly_at_turn_start(TerritoryId::new(SEA_A)),
        "enemy submarine alone does not make the sea hostile"
    );

    state.phase = TurnPhase::CombatMove;
    state
        .play_wire(
            catalogs,
            &ruleset,
            &combat_move(vec![wire_move_new([SEA_A, SEA_B], wire_stack_new(RED, DESTROYER, 1))]),
            &mut rng,
        )
        .unwrap();

    resolve_sea_to_attacker_decision(&mut state, catalogs, &ruleset, TerritoryId::new(SEA_B), &mut rng);

    assert!(legal_retreat_destinations(&state, &ruleset.board).contains(&Some(TerritoryId::new(SEA_A))));
    state.play_wire(catalogs, &ruleset, &retreat(TerritoryId::new(SEA_A)), &mut rng).unwrap();
    assert!(state.active_battle.is_none());
}
