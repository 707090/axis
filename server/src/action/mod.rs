pub mod attacker_combat_decision;
pub mod casualties;
pub mod error;
pub mod mobilization;
pub mod movement;
pub mod phase;
pub mod purchase;
pub mod resolve_combat;
pub mod submerge;

pub use attacker_combat_decision::AttackOrder;
pub use error::{MovementError, NextPhaseError};
pub use mobilization::MobilizationAction;
pub use phase::{BattleKind, PendingBattle, TurnPhase, check_battle_order};
pub use purchase::PurchaseAction;

use crate::api_convert;
use crate::catalog::TerritoryId;
use crate::catalog::{Catalogs, TerritoryDef};
use crate::openapi_gen;
use crate::ruleset::Ruleset;
use crate::stack::{UnitMoves, UnitStacks};

use error::resolve_catalog_err;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PhaseAction<'a> {
    Purchase(PurchaseAction<'a>),
    CombatMove(UnitMoves<'a>),
    ResolveCombat(TerritoryDef<'a>),
    SelectAaaCasualties(UnitStacks<'a>),
    SelectAttackerSubmerge(UnitStacks<'a>),
    SelectDefenderSubmerge(UnitStacks<'a>),
    SelectDefenderFirstStrikeCasualties(UnitStacks<'a>),
    SelectAttackerFirstStrikeCasualties(UnitStacks<'a>),
    SelectDefenderCasualties(UnitStacks<'a>),
    AttackerCombatDecision {
        casualties: UnitStacks<'a>,
        order: AttackOrder<'a>,
    },
    NoncombatMove(UnitMoves<'a>),
    Mobilization(MobilizationAction<'a>),
}

impl<'a> PhaseAction<'a> {
    pub fn phase(&self) -> TurnPhase {
        match self {
            Self::Purchase(_) => TurnPhase::Purchase,
            Self::CombatMove(_) => TurnPhase::CombatMove,
            Self::ResolveCombat(_) => TurnPhase::CombatSelectBattle,
            Self::SelectAaaCasualties(_) => TurnPhase::CombatAaaCasualties,
            Self::SelectAttackerSubmerge(_) => TurnPhase::CombatAttackerSubmerge,
            Self::SelectDefenderSubmerge(_) => TurnPhase::CombatDefenderSubmerge,
            Self::SelectDefenderFirstStrikeCasualties(_) => {
                TurnPhase::CombatDefenderFirstStrikeCasualties
            }
            Self::SelectAttackerFirstStrikeCasualties(_) => {
                TurnPhase::CombatAttackerFirstStrikeCasualties
            }
            Self::SelectDefenderCasualties(_) => TurnPhase::CombatDefenderCasualties,
            Self::AttackerCombatDecision { .. } => TurnPhase::CombatAttackerDecision,
            Self::NoncombatMove(_) => TurnPhase::NoncombatMove,
            Self::Mobilization(_) => TurnPhase::Mobilization,
        }
    }

    /// Resolve an OpenAPI wire action into catalog borrows from `catalogs`.
    ///
    /// This is the trust boundary for action payloads: unknown ids become
    /// [`NextPhaseError::UnknownPower`] / [`UnknownUnit`](NextPhaseError::UnknownUnit) /
    /// [`UnknownTerritory`](NextPhaseError::UnknownTerritory). After a successful resolve,
    /// engine code may treat the returned refs as belonging to `catalogs`.
    pub fn resolve(
        catalogs: &'a Catalogs,
        _ruleset: &'a Ruleset,
        action: &openapi_gen::PhaseAction,
    ) -> Result<Self, NextPhaseError> {
        let _ = _ruleset;
        Ok(match action {
            openapi_gen::PhaseAction::PhaseActionPurchase(action) => {
                Self::Purchase(PurchaseAction::resolve(catalogs, &action.orders)?)
            }
            openapi_gen::PhaseAction::PhaseActionCombatMove(action) => {
                api_convert::validate_wire_moves(&action.moves)
                    .map_err(|err| NextPhaseError::InvalidWire(err.to_string()))?;
                Self::CombatMove(UnitMoves::resolve(catalogs, &action.moves)?)
            }
            openapi_gen::PhaseAction::PhaseActionResolveCombat(action) => Self::ResolveCombat(
                catalogs
                    .territory(TerritoryId::new(action.resolve_combat))
                    .map_err(resolve_catalog_err)?,
            ),
            openapi_gen::PhaseAction::PhaseActionSelectAaaCasualties(action) => {
                Self::SelectAaaCasualties(
                    catalogs
                        .resolve_stacks(&action.select_aaa_casualties)
                        .map_err(resolve_catalog_err)?,
                )
            }
            openapi_gen::PhaseAction::PhaseActionSelectAttackerSubmerge(action) => {
                Self::SelectAttackerSubmerge(
                    catalogs
                        .resolve_stacks(&action.select_attacker_submerge)
                        .map_err(resolve_catalog_err)?,
                )
            }
            openapi_gen::PhaseAction::PhaseActionSelectDefenderSubmerge(action) => {
                Self::SelectDefenderSubmerge(
                    catalogs
                        .resolve_stacks(&action.select_defender_submerge)
                        .map_err(resolve_catalog_err)?,
                )
            }
            openapi_gen::PhaseAction::PhaseActionSelectDefenderFirstStrikeCasualties(action) => {
                Self::SelectDefenderFirstStrikeCasualties(
                    catalogs
                        .resolve_stacks(&action.select_defender_first_strike_casualties)
                        .map_err(resolve_catalog_err)?,
                )
            }
            openapi_gen::PhaseAction::PhaseActionSelectAttackerFirstStrikeCasualties(action) => {
                Self::SelectAttackerFirstStrikeCasualties(
                    catalogs
                        .resolve_stacks(&action.select_attacker_first_strike_casualties)
                        .map_err(resolve_catalog_err)?,
                )
            }
            openapi_gen::PhaseAction::PhaseActionSelectDefenderCasualties(action) => {
                Self::SelectDefenderCasualties(
                    catalogs
                        .resolve_stacks(&action.select_defender_casualties)
                        .map_err(resolve_catalog_err)?,
                )
            }
            openapi_gen::PhaseAction::PhaseActionAttackerCombatDecision(action) => {
                Self::AttackerCombatDecision {
                    casualties: catalogs
                        .resolve_stacks(&action.casualties)
                        .map_err(resolve_catalog_err)?,
                    order: AttackOrder::resolve(catalogs, &action.order)?,
                }
            }
            openapi_gen::PhaseAction::PhaseActionNoncombatMove(action) => {
                api_convert::validate_wire_moves(&action.moves)
                    .map_err(|err| NextPhaseError::InvalidWire(err.to_string()))?;
                Self::NoncombatMove(UnitMoves::resolve(catalogs, &action.moves)?)
            }
            openapi_gen::PhaseAction::PhaseActionMobilization(action) => {
                let placements = api_convert::parse_mobilization_placements(&action.placements)
                    .map_err(|err| NextPhaseError::InvalidWire(err.to_string()))?;
                Self::Mobilization(MobilizationAction::resolve(catalogs, &placements)?)
            }
        })
    }
}
