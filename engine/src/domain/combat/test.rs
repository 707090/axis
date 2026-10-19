use crate::domain::api::convert::test::{press, resolve_combat, select_attacker_casualties, select_defender_casualties};
use crate::domain::api::convert::test::{unit_stacks_single, wire_stack_new};
use crate::domain::catalog::{PowerId, TerritoryId, UnitId};
use crate::domain::phase::{CombatStep, TurnPhase};
use crate::domain::rules::Rules;
use crate::domain::stack::BattleSide;
use crate::domain::state::GameState;
use crate::random::GameRng;

pub fn resolve_regular_battle_to_noncombat(
    state: &mut GameState,
    rules: &Rules,
    territory: TerritoryId,
    red_unit: impl Into<UnitId>,
    blue_unit: impl Into<UnitId>,
    rng: &mut dyn GameRng,
) {
    let red_unit = red_unit.into();
    let blue_unit = blue_unit.into();
    const BLUE: PowerId = PowerId(1);
    const RED: PowerId = PowerId(0);

    if state.phase != TurnPhase::CombatSelectBattle {
        return;
    }
    state.play_wire(&rules, &resolve_combat(territory), rng).unwrap();
    while state.active_battle.is_some() {
        match state.phase {
            TurnPhase::Combat {
                step: CombatStep::Casualties {
                    battleside: BattleSide::Defender,
                    firststrike: false,
                },
            } => {
                let hits = state.active_battle.as_ref().unwrap().attacker_hits.total();
                let blue_left = state.board.stacks_in(territory).iter().filter(|s| s.power == BLUE).map(|s| s.count).sum::<u16>();
                state
                    .play_wire(
                        &rules,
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
                let red_left = state.board.stacks_in(territory).iter().filter(|s| s.power == RED).map(|s| s.count).sum::<u16>();
                state
                    .play_wire(
                        &rules,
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
                state.play_wire(&rules, &press(), rng).unwrap();
            }
            other => panic!("unexpected battle phase {other:?}"),
        }
    }
    assert_eq!(state.phase, TurnPhase::NoncombatMove);
}
