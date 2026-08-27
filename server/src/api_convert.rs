//! Convert between generated OpenAPI models and engine wire DTOs.
//!
//! [`PhaseAction`] conversions are explicit field mappings. [`GameState`] still
//! uses a JSON round-trip until that type is converged the same way.

use crate::dto::stack::{
    AircraftStackIds, CarrierStackIds, GenericStackIds, UnitMoveIds, UnitMovementIds, UnitStackIds,
    UnitStacksIds,
};
use crate::dto::turn::{
    AttackOrderIds, MobilizationActionIds, PhaseActionIds, PurchaseActionIds,
};
use crate::ids::{PowerId, TerritoryId, UnitId};
use crate::openapi_gen;
use crate::{GameStateIds, Session};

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

fn round_trip<T, U>(value: &T, context: &str) -> Result<U, ConvertError>
where
    T: serde::Serialize,
    U: serde::de::DeserializeOwned,
{
    let json = serde_json::to_value(value).map_err(|err| {
        ConvertError(format!("serialize {context} for OpenAPI conversion: {err}"))
    })?;
    serde_json::from_value(json).map_err(|err| {
        ConvertError(format!("deserialize {context} for OpenAPI conversion: {err}"))
    })
}

fn territory_id(value: openapi_gen::TerritoryId) -> TerritoryId {
    TerritoryId::new(value)
}

fn unit_id(value: openapi_gen::UnitId) -> UnitId {
    UnitId::new(value)
}

fn power_id(value: openapi_gen::PowerId) -> PowerId {
    PowerId::new(value)
}

fn unit_count_pair(pair: &[u16]) -> Result<(UnitId, u16), ConvertError> {
    match pair {
        [unit, count] => Ok((unit_id(*unit), *count)),
        other => Err(ConvertError::new(format!(
            "UnitCountPair must have length 2, got {}",
            other.len()
        ))),
    }
}

fn unit_territory_count_triple(
    triple: &[u16],
) -> Result<(UnitId, TerritoryId, u16), ConvertError> {
    match triple {
        [unit, territory, count] => Ok((unit_id(*unit), territory_id(*territory), *count)),
        other => Err(ConvertError::new(format!(
            "UnitTerritoryCountTriple must have length 3, got {}",
            other.len()
        ))),
    }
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
    let mut orders = Vec::with_capacity(action.orders.len());
    for pair in &action.orders {
        orders.push(unit_count_pair(pair)?);
    }
    Ok(PurchaseActionIds { orders })
}

fn mobilization_action_ids(
    action: &openapi_gen::PhaseActionMobilization,
) -> Result<MobilizationActionIds, ConvertError> {
    let mut placements = Vec::with_capacity(action.placements.len());
    for triple in &action.placements {
        placements.push(unit_territory_count_triple(triple)?);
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

pub fn game_state_to_openapi(
    state: &GameStateIds,
) -> Result<openapi_gen::GameState, ConvertError> {
    round_trip(state, "GameState")
}

pub fn game_response(
    id: uuid::Uuid,
    session: &Session<'_>,
) -> Result<openapi_gen::GameResponse, ConvertError> {
    let state = GameStateIds::from_state(session.ruleset, &session.state);
    Ok(openapi_gen::GameResponse {
        id,
        state: game_state_to_openapi(&state)?,
        history_len: i64::try_from(session.history.len()).map_err(|_| {
            ConvertError("history_len exceeds i64".into())
        })?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dto::turn::AttackOrderIds;

    #[test]
    fn purchase_converts_explicitly() {
        let openapi = openapi_gen::PhaseAction::PhaseActionPurchase(openapi_gen::PhaseActionPurchase {
            orders: vec![vec![0, 2], vec![3, 1]],
        });
        let engine = PhaseActionIds::try_from(&openapi).unwrap();
        assert_eq!(
            engine,
            PhaseActionIds::Purchase(PurchaseActionIds::new(vec![
                (UnitId::new(0), 2),
                (UnitId::new(3), 1),
            ]))
        );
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
}
