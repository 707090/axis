use crate::domain::api::convert::test::{press, resolve_combat, select_attacker_casualties, select_defender_casualties};
use crate::domain::api::convert::test::{unit_stacks_single, wire_stack_new};
use crate::domain::api::openapi_gen::GameConfigOptionalRules;
use crate::domain::catalog::{Catalogs, PowerId, TerritoryId};
use crate::domain::phase::{CombatStep, TurnPhase};
use crate::domain::ruleset::Ruleset;
use crate::domain::stack::BattleSide;
use crate::domain::state::GameState;
use crate::random::CombatRng;

pub fn resolve_regular_battle_to_noncombat<'a>(
    state: &mut GameState<'a>,
    catalogs: &Catalogs<'a>,
    ruleset: &Ruleset<'a>,
    territory: TerritoryId,
    red_unit: u16,
    blue_unit: u16,
    rng: &mut dyn CombatRng,
) {
    const BLUE: u16 = 1;
    const RED: u16 = 0;

    if state.phase != TurnPhase::CombatSelectBattle {
        return;
    }
    state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &resolve_combat(territory), rng).unwrap();
    while state.active_battle.is_some() {
        match state.phase {
            TurnPhase::Combat {
                step: CombatStep::Casualties {
                    battleside: BattleSide::Defender,
                    firststrike: false,
                },
            } => {
                let hits = state.active_battle.as_ref().unwrap().attacker_hits.total();
                let blue_left = state.board.stacks_in(territory).iter().filter(|s| s.power.id == PowerId::new(BLUE)).map(|s| s.count).sum::<u16>();
                state
                    .play_wire(
                        &catalogs,
                        &ruleset,
                        &GameConfigOptionalRules::default(),
                        &select_defender_casualties(if hits > 0 && blue_left > 0 {
                            unit_stacks_single(wire_stack_new(BLUE, blue_unit, hits.min(blue_left)))
                        } else {
                            Vec::new()
                        }),
                        rng,
                    )
                    .unwrap();
            }
            TurnPhase::Combat {
                step: CombatStep::Casualties {
                    battleside: BattleSide::Attacker,
                    firststrike: false,
                },
            } => {
                let hits = state.active_battle.as_ref().unwrap().defender_hits.total();
                let red_left = state.board.stacks_in(territory).iter().filter(|s| s.power.id == PowerId::new(RED)).map(|s| s.count).sum::<u16>();
                state
                    .play_wire(
                        &catalogs,
                        &ruleset,
                        &GameConfigOptionalRules::default(),
                        &select_attacker_casualties(if hits > 0 && red_left > 0 {
                            unit_stacks_single(wire_stack_new(RED, red_unit, hits.min(red_left)))
                        } else {
                            Vec::new()
                        }),
                        rng,
                    )
                    .unwrap();
            }
            TurnPhase::Combat {
                step: CombatStep::AttackerDecision,
            } => {
                state.play_wire(&catalogs, &ruleset, &GameConfigOptionalRules::default(), &press(), rng).unwrap();
            }
            other => panic!("unexpected battle phase {other:?}"),
        }
    }
    assert_eq!(state.phase, TurnPhase::NoncombatMove);
}
