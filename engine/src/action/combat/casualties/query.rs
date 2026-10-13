use crate::domain::active_battle::ActiveBattle;
use crate::domain::api::openapi_gen::{HitConstraint, UnitDomain};
use crate::domain::catalog::Catalogs;
use crate::domain::catalog::Resolve;
use crate::domain::combat::{BattleKind, BattleSide};
use crate::domain::phase::{CombatStep, SbrRaidStep, TurnPhase};
use crate::domain::stack::{BattleSidePred, BoardLayer, LayeredUnitStacks, UnitStack, UnitStackSlice, UnitStacks};
use crate::domain::state::GameState;

use super::RequiredCasualtySelection;
use super::hits::{hit_can_apply, lookup_firer};

pub fn eligible_casualties<'a>(catalogs: &Catalogs, stacks: &[UnitStack], side: BattleSidePred) -> UnitStacks {
    stacks.filter_units(catalogs, side).collect_stacks()
}

/// Phase-driven required casualty assignment for the UI / WASM query ABI.
pub fn required_casualty_selection(phase: TurnPhase, battle: &ActiveBattle) -> Option<RequiredCasualtySelection> {
    let (side, hits) = match phase {
        TurnPhase::Combat {
            step: CombatStep::BombardCasualties,
        }
        | TurnPhase::Combat {
            step: CombatStep::Casualties {
                battleside: BattleSide::Defender,
                ..
            },
        }
        | TurnPhase::StrategicBombing {
            step: SbrRaidStep::DefenderCasualties,
        } => (BattleSide::Defender, &battle.attacker_hits),
        TurnPhase::Combat {
            step: CombatStep::AaaCasualties,
        }
        | TurnPhase::Combat {
            step: CombatStep::Casualties {
                battleside: BattleSide::Attacker,
                ..
            },
        }
        | TurnPhase::StrategicBombing {
            step: SbrRaidStep::AttackerCasualties | SbrRaidStep::FacilityAaaCasualties,
        } => (BattleSide::Attacker, &battle.defender_hits),
        _ => return None,
    };
    Some(RequiredCasualtySelection { side, hits: hits.clone() })
}

/// Eligible stacks for the current required casualty selection (empty when none required).
///
/// Filters to units that can absorb at least one hit in the required bucket.
/// AAA casualty phases further restrict to air units (phase-enforced, not firer constraint).
/// Eligible stacks are keyed under their board layer (SBR → structure_airspace; land → default and beaches).
pub fn eligible_casualty_stacks<'a>(state: &'a GameState) -> LayeredUnitStacks {
    let Some(battle) = state.active_battle.as_ref() else {
        return LayeredUnitStacks::new();
    };
    let Some(required) = required_casualty_selection(state.phase, battle) else {
        return LayeredUnitStacks::new();
    };
    let Ok(battle_stacks) = state.active_battle_stacks_owned() else {
        return LayeredUnitStacks::new();
    };
    let attacker = state.current_power();
    let aaa_phase = matches!(
        state.phase,
        TurnPhase::Combat {
            step: CombatStep::AaaCasualties
        } | TurnPhase::StrategicBombing {
            step: SbrRaidStep::FacilityAaaCasualties
        }
    );

    let layers = if battle.kind == BattleKind::StrategicBombing {
        &[BoardLayer::StructureAirspace][..]
    } else {
        &[BoardLayer::Default, BoardLayer::Beaches][..]
    };

    let mut out = LayeredUnitStacks::new();
    for &layer in layers {
        let layer_stacks = state.board.stacks_in_layer(layer, battle.territory);
        let eligible = eligible_casualties(&state.catalogs, layer_stacks, required.side.relative_to(attacker.id));
        let flat = UnitStacks::from_vec(
            eligible
                .iter()
                .filter(|stack| {
                    if aaa_phase && stack.unit.resolve(&state.catalogs).domain != UnitDomain::Air {
                        return false;
                    }
                    required.hits.by_unit.keys().any(|&firer_id| {
                        let constraint = lookup_firer(&state.catalogs, &battle_stacks, firer_id).map(|u| u.hit_constraint).unwrap_or(HitConstraint::Any);
                        hit_can_apply(&state.catalogs, constraint, firer_id, stack.unit, &battle_stacks, attacker, required.side)
                    })
                })
                .cloned()
                .collect(),
        );
        if !flat.is_empty() {
            out.insert(layer, flat);
        }
    }
    out
}
