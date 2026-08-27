//! Convert between generated OpenAPI models and engine types.
//!
//! [`PhaseAction`] conversions map OpenAPI ↔ wire DTOs. [`GameState`] encoding
//! maps live borrowed state + ruleset → OpenAPI (no intermediate snapshot DTO).

use std::collections::BTreeMap;

use crate::action::{BattleKind, PendingBattle, TurnPhase};
use crate::combat::{ActiveBattle, CombatHits};
use crate::dto::stack::{
    AircraftStackIds, CarrierStackIds, GenericStackIds, PlacedUnitStacksIds, UnitMoveIds,
    UnitMovementIds, UnitStackIds, UnitStacksIds,
};
use crate::dto::turn::{AttackOrderIds, MobilizationActionIds, PhaseActionIds, PurchaseActionIds};
use crate::ids::{PowerId, TerritoryId, UnitId};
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

fn territory_id(value: openapi_gen::TerritoryId) -> TerritoryId {
    TerritoryId::new(value)
}

fn unit_id(value: openapi_gen::UnitId) -> UnitId {
    UnitId::new(value)
}

fn power_id(value: openapi_gen::PowerId) -> PowerId {
    PowerId::new(value)
}

fn generic_stack_ids(stack: &openapi_gen::GenericStack) -> GenericStackIds {
    GenericStackIds {
        power: power_id(stack.power),
        unit: unit_id(stack.unit),
        count: stack.count,
        moved: stack.moved.unwrap_or(false),
    }
}

fn unit_stack_ids(stack: &openapi_gen::UnitStack) -> Result<UnitStackIds, ConvertError> {
    Ok(match stack {
        openapi_gen::UnitStack::UnitStackGeneric(stack) => UnitStackIds::Generic(GenericStackIds {
            power: power_id(stack.power),
            unit: unit_id(stack.unit),
            count: stack.count,
            moved: stack.moved.unwrap_or(false),
        }),
        openapi_gen::UnitStack::UnitStackCarrier(stack) => UnitStackIds::Carrier(CarrierStackIds {
            power: power_id(stack.power),
            unit: unit_id(stack.unit),
            cargo: unit_stacks_ids(&stack.cargo)?,
            moved: stack.moved.unwrap_or(false),
        }),
        openapi_gen::UnitStack::UnitStackAircraft(stack) => {
            UnitStackIds::Aircraft(AircraftStackIds {
                stack: generic_stack_ids(&stack.stack),
                fuel: stack.fuel,
            })
        }
    })
}

fn unit_stacks_ids(stacks: &openapi_gen::UnitStacks) -> Result<UnitStacksIds, ConvertError> {
    let mut out = Vec::with_capacity(stacks.len());
    for stack in stacks {
        out.push(unit_stack_ids(stack)?);
    }
    Ok(UnitStacksIds::from_vec(out))
}

fn unit_move_ids(mv: &openapi_gen::UnitMove) -> UnitMoveIds {
    UnitMoveIds {
        path: mv.path.iter().copied().map(territory_id).collect(),
        unit: unit_id(mv.unit),
        count: mv.count,
    }
}

fn unit_movement_ids(movement: &openapi_gen::UnitMovement) -> UnitMovementIds {
    UnitMovementIds {
        moves: movement.moves.iter().map(unit_move_ids).collect(),
    }
}

fn attack_order_ids(order: &openapi_gen::AttackOrder) -> AttackOrderIds {
    match order {
        openapi_gen::AttackOrder::AttackOrderPress(_) => AttackOrderIds::Press,
        openapi_gen::AttackOrder::AttackOrderRetreat(retreat) => AttackOrderIds::Retreat {
            territory: territory_id(retreat.territory),
        },
    }
}

fn purchase_action_ids(
    action: &openapi_gen::PhaseActionPurchase,
) -> Result<PurchaseActionIds, ConvertError> {
    Ok(PurchaseActionIds {
        orders: unit_stacks_ids(&action.orders)?,
    })
}

fn mobilization_action_ids(
    action: &openapi_gen::PhaseActionMobilization,
) -> Result<MobilizationActionIds, ConvertError> {
    let mut placements = PlacedUnitStacksIds::new();
    for (key, stacks) in &action.placements.additional_properties {
        let territory = key.parse::<u16>().map_err(|_| {
            ConvertError::new(format!(
                "invalid territory id key `{key}` in mobilization placements"
            ))
        })?;
        placements.insert(territory_id(territory), unit_stacks_ids(stacks)?);
    }
    Ok(MobilizationActionIds { placements })
}

fn combat_move_ids(action: &openapi_gen::PhaseActionCombatMove) -> UnitMovementIds {
    unit_movement_ids(&openapi_gen::UnitMovement {
        moves: action.moves.clone(),
    })
}

fn noncombat_move_ids(action: &openapi_gen::PhaseActionNoncombatMove) -> UnitMovementIds {
    unit_movement_ids(&openapi_gen::UnitMovement {
        moves: action.moves.clone(),
    })
}

impl TryFrom<&openapi_gen::PhaseAction> for PhaseActionIds {
    type Error = ConvertError;

    fn try_from(action: &openapi_gen::PhaseAction) -> Result<Self, Self::Error> {
        Ok(match action {
            openapi_gen::PhaseAction::PhaseActionPurchase(action) => {
                Self::Purchase(purchase_action_ids(action)?)
            }
            openapi_gen::PhaseAction::PhaseActionCombatMove(action) => {
                Self::CombatMove(combat_move_ids(action))
            }
            openapi_gen::PhaseAction::PhaseActionResolveCombat(action) => Self::ResolveCombat {
                territory: territory_id(action.resolve_combat),
            },
            openapi_gen::PhaseAction::PhaseActionSelectAaaCasualties(action) => {
                Self::SelectAaaCasualties {
                    stacks: unit_stacks_ids(&action.select_aaa_casualties)?,
                }
            }
            openapi_gen::PhaseAction::PhaseActionSelectAttackerSubmerge(action) => {
                Self::SelectAttackerSubmerge {
                    stacks: unit_stacks_ids(&action.select_attacker_submerge)?,
                }
            }
            openapi_gen::PhaseAction::PhaseActionSelectDefenderSubmerge(action) => {
                Self::SelectDefenderSubmerge {
                    stacks: unit_stacks_ids(&action.select_defender_submerge)?,
                }
            }
            openapi_gen::PhaseAction::PhaseActionSelectDefenderFirstStrikeCasualties(action) => {
                Self::SelectDefenderFirstStrikeCasualties {
                    stacks: unit_stacks_ids(&action.select_defender_first_strike_casualties)?,
                }
            }
            openapi_gen::PhaseAction::PhaseActionSelectAttackerFirstStrikeCasualties(action) => {
                Self::SelectAttackerFirstStrikeCasualties {
                    stacks: unit_stacks_ids(&action.select_attacker_first_strike_casualties)?,
                }
            }
            openapi_gen::PhaseAction::PhaseActionSelectDefenderCasualties(action) => {
                Self::SelectDefenderCasualties {
                    stacks: unit_stacks_ids(&action.select_defender_casualties)?,
                }
            }
            openapi_gen::PhaseAction::PhaseActionAttackerCombatDecision(action) => {
                Self::AttackerCombatDecision {
                    casualties: unit_stacks_ids(&action.casualties)?,
                    order: attack_order_ids(&action.order),
                }
            }
            openapi_gen::PhaseAction::PhaseActionNoncombatMove(action) => {
                Self::NoncombatMove(noncombat_move_ids(action))
            }
            openapi_gen::PhaseAction::PhaseActionMobilization(action) => {
                Self::Mobilization(mobilization_action_ids(action)?)
            }
        })
    }
}

pub fn phase_action_to_engine(
    action: &openapi_gen::PhaseAction,
) -> Result<PhaseActionIds, ConvertError> {
    PhaseActionIds::try_from(action)
}

fn unit_move_openapi(mv: &UnitMoveIds) -> openapi_gen::UnitMove {
    openapi_gen::UnitMove {
        path: mv.path.iter().map(|t| t.get()).collect(),
        unit: mv.unit.get(),
        count: mv.count,
    }
}

fn unit_movement_openapi(movement: &UnitMovementIds) -> openapi_gen::UnitMovement {
    openapi_gen::UnitMovement {
        moves: movement.moves.iter().map(unit_move_openapi).collect(),
    }
}

fn attack_order_openapi(order: &AttackOrderIds) -> openapi_gen::AttackOrder {
    match order {
        AttackOrderIds::Press => {
            openapi_gen::AttackOrder::AttackOrderPress(openapi_gen::AttackOrderPress {})
        }
        AttackOrderIds::Retreat { territory } => {
            openapi_gen::AttackOrder::AttackOrderRetreat(openapi_gen::AttackOrderRetreat {
                territory: territory.get(),
            })
        }
    }
}

fn purchase_action_openapi(action: &PurchaseActionIds) -> openapi_gen::PhaseActionPurchase {
    openapi_gen::PhaseActionPurchase {
        orders: Box::new(unit_stacks_openapi(&action.orders)),
    }
}

fn mobilization_action_openapi(
    action: &MobilizationActionIds,
) -> openapi_gen::PhaseActionMobilization {
    let mut additional_properties = BTreeMap::new();
    for (territory, stacks) in &action.placements {
        additional_properties.insert(
            territory.get().to_string(),
            Box::new(unit_stacks_openapi(stacks)),
        );
    }
    openapi_gen::PhaseActionMobilization {
        placements: openapi_gen::MobilizationActionPlacements {
            additional_properties,
        },
    }
}

impl From<&PhaseActionIds> for openapi_gen::PhaseAction {
    fn from(action: &PhaseActionIds) -> Self {
        match action {
            PhaseActionIds::Purchase(action) => {
                Self::PhaseActionPurchase(purchase_action_openapi(action))
            }
            PhaseActionIds::CombatMove(movement) => {
                let openapi = unit_movement_openapi(movement);
                Self::PhaseActionCombatMove(openapi_gen::PhaseActionCombatMove {
                    moves: openapi.moves,
                })
            }
            PhaseActionIds::ResolveCombat { territory } => {
                Self::PhaseActionResolveCombat(openapi_gen::PhaseActionResolveCombat {
                    resolve_combat: territory.get(),
                })
            }
            PhaseActionIds::SelectAaaCasualties { stacks } => {
                Self::PhaseActionSelectAaaCasualties(openapi_gen::PhaseActionSelectAaaCasualties {
                    select_aaa_casualties: Box::new(unit_stacks_openapi(stacks)),
                })
            }
            PhaseActionIds::SelectAttackerSubmerge { stacks } => {
                Self::PhaseActionSelectAttackerSubmerge(
                    openapi_gen::PhaseActionSelectAttackerSubmerge {
                        select_attacker_submerge: Box::new(unit_stacks_openapi(stacks)),
                    },
                )
            }
            PhaseActionIds::SelectDefenderSubmerge { stacks } => {
                Self::PhaseActionSelectDefenderSubmerge(
                    openapi_gen::PhaseActionSelectDefenderSubmerge {
                        select_defender_submerge: Box::new(unit_stacks_openapi(stacks)),
                    },
                )
            }
            PhaseActionIds::SelectDefenderFirstStrikeCasualties { stacks } => {
                Self::PhaseActionSelectDefenderFirstStrikeCasualties(
                    openapi_gen::PhaseActionSelectDefenderFirstStrikeCasualties {
                        select_defender_first_strike_casualties: Box::new(unit_stacks_openapi(
                            stacks,
                        )),
                    },
                )
            }
            PhaseActionIds::SelectAttackerFirstStrikeCasualties { stacks } => {
                Self::PhaseActionSelectAttackerFirstStrikeCasualties(
                    openapi_gen::PhaseActionSelectAttackerFirstStrikeCasualties {
                        select_attacker_first_strike_casualties: Box::new(unit_stacks_openapi(
                            stacks,
                        )),
                    },
                )
            }
            PhaseActionIds::SelectDefenderCasualties { stacks } => {
                Self::PhaseActionSelectDefenderCasualties(
                    openapi_gen::PhaseActionSelectDefenderCasualties {
                        select_defender_casualties: Box::new(unit_stacks_openapi(stacks)),
                    },
                )
            }
            PhaseActionIds::AttackerCombatDecision { casualties, order } => {
                Self::PhaseActionAttackerCombatDecision(
                    openapi_gen::PhaseActionAttackerCombatDecision {
                        casualties: Box::new(unit_stacks_openapi(casualties)),
                        order: attack_order_openapi(order),
                    },
                )
            }
            PhaseActionIds::NoncombatMove(movement) => {
                let openapi = unit_movement_openapi(movement);
                Self::PhaseActionNoncombatMove(openapi_gen::PhaseActionNoncombatMove {
                    moves: openapi.moves,
                })
            }
            PhaseActionIds::Mobilization(action) => {
                Self::PhaseActionMobilization(mobilization_action_openapi(action))
            }
        }
    }
}

pub fn phase_action_from_engine(action: &PhaseActionIds) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::from(action)
}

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

fn generic_stack_openapi(stack: &GenericStackIds) -> openapi_gen::GenericStack {
    openapi_gen::GenericStack {
        power: stack.power.get(),
        unit: stack.unit.get(),
        count: stack.count,
        moved: Some(stack.moved),
    }
}

fn unit_stack_openapi(stack: &UnitStackIds) -> openapi_gen::UnitStack {
    match stack {
        UnitStackIds::Generic(stack) => {
            openapi_gen::UnitStack::UnitStackGeneric(openapi_gen::UnitStackGeneric {
                power: stack.power.get(),
                unit: stack.unit.get(),
                count: stack.count,
                moved: Some(stack.moved),
            })
        }
        UnitStackIds::Carrier(stack) => {
            openapi_gen::UnitStack::UnitStackCarrier(Box::new(openapi_gen::UnitStackCarrier {
                power: stack.power.get(),
                unit: stack.unit.get(),
                cargo: Box::new(unit_stacks_openapi(&stack.cargo)),
                moved: Some(stack.moved),
            }))
        }
        UnitStackIds::Aircraft(stack) => {
            openapi_gen::UnitStack::UnitStackAircraft(openapi_gen::UnitStackAircraft {
                stack: generic_stack_openapi(&stack.stack),
                fuel: stack.fuel,
            })
        }
    }
}

fn unit_stacks_openapi(stacks: &UnitStacksIds) -> openapi_gen::UnitStacks {
    stacks
        .iter()
        .map(|stack| Box::new(unit_stack_openapi(stack)))
        .collect()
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
            .map_err(|_| ConvertError("history_len exceeds u64".into()))?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dto::turn::AttackOrderIds;

    #[test]
    fn purchase_converts_explicitly() {
        let engine =
            PhaseActionIds::Purchase(PurchaseActionIds::new(UnitStacksIds::from_vec(vec![
                UnitStackIds::new(0u16, 0u16, 2),
                UnitStackIds::new(0u16, 3u16, 1),
            ])));
        let openapi = openapi_gen::PhaseAction::from(&engine);
        let back = PhaseActionIds::try_from(&openapi).unwrap();
        assert_eq!(back, engine);
    }

    #[test]
    fn retreat_decision_converts_explicitly() {
        let openapi = openapi_gen::PhaseAction::PhaseActionAttackerCombatDecision(
            openapi_gen::PhaseActionAttackerCombatDecision {
                casualties: Box::new(Vec::new()),
                order: openapi_gen::AttackOrder::AttackOrderRetreat(
                    openapi_gen::AttackOrderRetreat { territory: 4 },
                ),
            },
        );
        let engine = PhaseActionIds::try_from(&openapi).unwrap();
        assert_eq!(
            engine,
            PhaseActionIds::AttackerCombatDecision {
                casualties: UnitStacksIds::new(),
                order: AttackOrderIds::Retreat {
                    territory: TerritoryId::new(4),
                },
            }
        );
    }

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
}
