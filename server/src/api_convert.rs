//! Convert live engine types to generated OpenAPI models.
//!
//! Encoding maps borrowed [`GameState`] + ruleset → OpenAPI (no intermediate snapshot DTO).

use std::collections::BTreeMap;

use crate::action::{BattleKind, PendingBattle, TurnPhase};
use crate::combat::{ActiveBattle, CombatHits};
use crate::openapi_gen;
use crate::ruleset::Ruleset;
use crate::stack::{
    AircraftStack, CarrierStack, GenericStack, PlacedUnitStacks, UnitStack, UnitStacks,
};
use crate::state::GameState;
use crate::unit::HitConstraint;
use crate::Session;

#[derive(Debug)]
pub struct ConvertError(String);

impl ConvertError {
    fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl std::fmt::Display for ConvertError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ConvertError {}

fn turn_phase_openapi(phase: TurnPhase) -> openapi_gen::TurnPhase {
    match phase {
        TurnPhase::Purchase => openapi_gen::TurnPhase::Purchase,
        TurnPhase::CombatMove => openapi_gen::TurnPhase::CombatMove,
        TurnPhase::CombatSelectBattle => openapi_gen::TurnPhase::CombatSelectBattle,
        TurnPhase::CombatAaaCasualties => openapi_gen::TurnPhase::CombatAaaCasualties,
        TurnPhase::CombatAttackerSubmerge => openapi_gen::TurnPhase::CombatAttackerSubmerge,
        TurnPhase::CombatDefenderSubmerge => openapi_gen::TurnPhase::CombatDefenderSubmerge,
        TurnPhase::CombatDefenderFirstStrikeCasualties => {
            openapi_gen::TurnPhase::CombatDefenderFirstStrikeCasualties
        }
        TurnPhase::CombatAttackerFirstStrikeCasualties => {
            openapi_gen::TurnPhase::CombatAttackerFirstStrikeCasualties
        }
        TurnPhase::CombatDefenderCasualties => openapi_gen::TurnPhase::CombatDefenderCasualties,
        TurnPhase::CombatAttackerDecision => openapi_gen::TurnPhase::CombatAttackerDecision,
        TurnPhase::NoncombatMove => openapi_gen::TurnPhase::NoncombatMove,
        TurnPhase::Mobilization => openapi_gen::TurnPhase::Mobilization,
    }
}

fn battle_kind_openapi(kind: BattleKind) -> openapi_gen::BattleKind {
    match kind {
        BattleKind::Amphibious => openapi_gen::BattleKind::Amphibious,
        BattleKind::StrategicBombing => openapi_gen::BattleKind::StrategicBombing,
        BattleKind::Regular => openapi_gen::BattleKind::Regular,
    }
}

fn hit_constraint_key(constraint: HitConstraint) -> String {
    match constraint {
        HitConstraint::Any => openapi_gen::HitConstraint::Any.as_str().to_string(),
        HitConstraint::Air => openapi_gen::HitConstraint::Air.as_str().to_string(),
        HitConstraint::Sea => openapi_gen::HitConstraint::Sea.as_str().to_string(),
        HitConstraint::NonSubmersible => openapi_gen::HitConstraint::NonSubmersible
            .as_str()
            .to_string(),
    }
}

fn combat_hits_openapi(hits: &CombatHits) -> openapi_gen::CombatHits {
    let mut additional_properties = BTreeMap::new();
    for (constraint, count) in &hits.by_constraint {
        additional_properties.insert(hit_constraint_key(*constraint), *count);
    }
    openapi_gen::CombatHits {
        by_constraint: openapi_gen::CombatHitsByConstraint {
            additional_properties,
        },
    }
}

fn borrowed_generic_stack_openapi(
    ruleset: &Ruleset,
    stack: &GenericStack<'_>,
) -> openapi_gen::GenericStack {
    openapi_gen::GenericStack {
        power: ruleset.power_id(stack.power).get(),
        unit: ruleset.unit_id(stack.unit).get(),
        count: stack.count,
        moved: Some(stack.moved),
    }
}

fn borrowed_unit_stack_openapi(
    ruleset: &Ruleset,
    stack: &UnitStack<'_>,
) -> openapi_gen::UnitStack {
    match stack {
        UnitStack::Generic(stack) => {
            openapi_gen::UnitStack::UnitStackGeneric(openapi_gen::UnitStackGeneric {
                power: ruleset.power_id(stack.power).get(),
                unit: ruleset.unit_id(stack.unit).get(),
                count: stack.count,
                moved: Some(stack.moved),
            })
        }
        UnitStack::Carrier(CarrierStack {
            power,
            unit,
            cargo,
            moved,
        }) => openapi_gen::UnitStack::UnitStackCarrier(Box::new(openapi_gen::UnitStackCarrier {
            power: ruleset.power_id(power).get(),
            unit: ruleset.unit_id(unit).get(),
            cargo: Box::new(borrowed_unit_stacks_openapi(ruleset, cargo)),
            moved: Some(*moved),
        })),
        UnitStack::Aircraft(AircraftStack { stack, fuel }) => {
            openapi_gen::UnitStack::UnitStackAircraft(openapi_gen::UnitStackAircraft {
                stack: borrowed_generic_stack_openapi(ruleset, stack),
                fuel: *fuel,
            })
        }
    }
}

fn borrowed_unit_stacks_openapi(
    ruleset: &Ruleset,
    stacks: &UnitStacks<'_>,
) -> openapi_gen::UnitStacks {
    stacks
        .iter()
        .map(|stack| Box::new(borrowed_unit_stack_openapi(ruleset, stack)))
        .collect()
}

fn placed_stacks_openapi(
    ruleset: &Ruleset,
    stacks: &PlacedUnitStacks<'_>,
) -> openapi_gen::GameStateStacks {
    let mut additional_properties = BTreeMap::new();
    for (territory, unit_stacks) in stacks.iter() {
        additional_properties.insert(
            territory.get().to_string(),
            Box::new(borrowed_unit_stacks_openapi(ruleset, unit_stacks)),
        );
    }
    openapi_gen::GameStateStacks {
        additional_properties,
    }
}

fn pending_battle_openapi(battle: &PendingBattle) -> openapi_gen::PendingBattle {
    openapi_gen::PendingBattle {
        territory: battle.territory.get(),
        kind: battle_kind_openapi(battle.kind),
    }
}

fn active_battle_openapi(
    ruleset: &Ruleset,
    battle: &ActiveBattle<'_>,
) -> openapi_gen::ActiveBattle {
    openapi_gen::ActiveBattle {
        territory: battle.territory.get(),
        round: battle.round,
        attacker_hits: combat_hits_openapi(&battle.attacker_hits),
        defender_hits: combat_hits_openapi(&battle.defender_hits),
        submerged: Box::new(borrowed_unit_stacks_openapi(ruleset, &battle.submerged)),
    }
}

pub fn game_state_to_openapi(
    ruleset: &Ruleset,
    state: &GameState<'_>,
) -> Result<openapi_gen::GameState, ConvertError> {
    Ok(openapi_gen::GameState {
        control: state
            .control
            .iter()
            .map(|owner| owner.map(|power| ruleset.power_id(power).get()))
            .collect(),
        stacks: placed_stacks_openapi(ruleset, &state.stacks),
        ipc: state.ipc.clone(),
        current_power: ruleset.power_id(state.current_power).get(),
        phase: turn_phase_openapi(state.phase),
        pending_purchases: Box::new(borrowed_unit_stacks_openapi(
            ruleset,
            &state.pending_purchases,
        )),
        rng_seed: state.rng_seed,
        active_battle: state
            .active_battle
            .as_ref()
            .map(|battle| active_battle_openapi(ruleset, battle)),
        pending_battles: state
            .pending_battles()
            .iter()
            .map(pending_battle_openapi)
            .collect(),
    })
}

pub fn game_response(
    id: uuid::Uuid,
    session: &Session<'_>,
) -> Result<openapi_gen::GameResponse, ConvertError> {
    Ok(openapi_gen::GameResponse {
        id,
        state: game_state_to_openapi(session.ruleset, &session.state)?,
        history_len: u64::try_from(session.history.len())
            .map_err(|_| ConvertError::new("history_len exceeds u64"))?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dto::stack::{UnitStackIds, UnitStacksIds};

    #[test]
    fn game_state_converts_control_and_stacks_explicitly() {
        let ruleset = Ruleset::example_tiny();
        let mut state = GameState::from_ruleset_with_seed(&ruleset, 42);
        state.control = vec![
            Some(&ruleset.powers[0]),
            None,
            Some(&ruleset.powers[1]),
        ];
        state.phase = TurnPhase::CombatMove;

        let openapi = game_state_to_openapi(&ruleset, &state).unwrap();
        assert_eq!(openapi.control, vec![Some(0), None, Some(1)]);
        assert_eq!(openapi.current_power, 0);
        assert_eq!(openapi.rng_seed, 42u64);
        assert_eq!(openapi.phase, openapi_gen::TurnPhase::CombatMove);
        assert!(openapi.active_battle.is_none());
        assert!(!openapi.stacks.additional_properties.is_empty());
    }

    #[test]
    fn pending_purchases_encode() {
        let ruleset = Ruleset::example_tiny();
        let mut state = GameState::from_ruleset_with_seed(&ruleset, 1);
        state.pending_purchases = ruleset
            .resolve_stacks(&UnitStacksIds::single(UnitStackIds::new(0u16, 0u16, 2)))
            .unwrap();
        let openapi = game_state_to_openapi(&ruleset, &state).unwrap();
        assert_eq!(openapi.pending_purchases.len(), 1);
    }
}
