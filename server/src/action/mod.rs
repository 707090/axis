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
use crate::openapi_gen;
use crate::ruleset::Ruleset;
use crate::stack::{UnitMoves, UnitStacks};
use crate::territory::Territory;

use error::resolve_catalog_err;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PhaseAction<'a> {
    Purchase(PurchaseAction<'a>),
    CombatMove(UnitMoves<'a>),
    ResolveCombat(&'a Territory),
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

    /// Resolve an OpenAPI wire action into catalog borrows from `ruleset`.
    ///
    /// This is the trust boundary for action payloads: unknown ids become
    /// [`NextPhaseError::UnknownPower`] / [`UnknownUnit`](NextPhaseError::UnknownUnit) /
    /// [`UnknownTerritory`](NextPhaseError::UnknownTerritory). After a successful resolve,
    /// engine code may treat the returned refs as belonging to `ruleset`.
    pub fn resolve(
        ruleset: &'a Ruleset,
        action: &openapi_gen::PhaseAction,
    ) -> Result<Self, NextPhaseError> {
        Ok(match action {
            openapi_gen::PhaseAction::PhaseActionPurchase(action) => {
                let orders = api_convert::unit_stacks_from_openapi(&action.orders);
                Self::Purchase(PurchaseAction::resolve(ruleset, &orders)?)
            }
            openapi_gen::PhaseAction::PhaseActionCombatMove(action) => {
                let movement = api_convert::combat_move_from_openapi(action)
                    .map_err(|err| NextPhaseError::InvalidWire(err.to_string()))?;
                Self::CombatMove(UnitMoves::resolve(ruleset, &movement)?)
            }
            openapi_gen::PhaseAction::PhaseActionResolveCombat(action) => Self::ResolveCombat(
                ruleset
                    .territory(TerritoryId::new(action.resolve_combat))
                    .map_err(resolve_catalog_err)?,
            ),
            openapi_gen::PhaseAction::PhaseActionSelectAaaCasualties(action) => {
                let stacks = api_convert::unit_stacks_from_openapi(&action.select_aaa_casualties);
                Self::SelectAaaCasualties(
                    ruleset
                        .resolve_stacks(&stacks)
                        .map_err(resolve_catalog_err)?,
                )
            }
            openapi_gen::PhaseAction::PhaseActionSelectAttackerSubmerge(action) => {
                let stacks =
                    api_convert::unit_stacks_from_openapi(&action.select_attacker_submerge);
                Self::SelectAttackerSubmerge(
                    ruleset
                        .resolve_stacks(&stacks)
                        .map_err(resolve_catalog_err)?,
                )
            }
            openapi_gen::PhaseAction::PhaseActionSelectDefenderSubmerge(action) => {
                let stacks =
                    api_convert::unit_stacks_from_openapi(&action.select_defender_submerge);
                Self::SelectDefenderSubmerge(
                    ruleset
                        .resolve_stacks(&stacks)
                        .map_err(resolve_catalog_err)?,
                )
            }
            openapi_gen::PhaseAction::PhaseActionSelectDefenderFirstStrikeCasualties(action) => {
                let stacks = api_convert::unit_stacks_from_openapi(
                    &action.select_defender_first_strike_casualties,
                );
                Self::SelectDefenderFirstStrikeCasualties(
                    ruleset
                        .resolve_stacks(&stacks)
                        .map_err(resolve_catalog_err)?,
                )
            }
            openapi_gen::PhaseAction::PhaseActionSelectAttackerFirstStrikeCasualties(action) => {
                let stacks = api_convert::unit_stacks_from_openapi(
                    &action.select_attacker_first_strike_casualties,
                );
                Self::SelectAttackerFirstStrikeCasualties(
                    ruleset
                        .resolve_stacks(&stacks)
                        .map_err(resolve_catalog_err)?,
                )
            }
            openapi_gen::PhaseAction::PhaseActionSelectDefenderCasualties(action) => {
                let stacks =
                    api_convert::unit_stacks_from_openapi(&action.select_defender_casualties);
                Self::SelectDefenderCasualties(
                    ruleset
                        .resolve_stacks(&stacks)
                        .map_err(resolve_catalog_err)?,
                )
            }
            openapi_gen::PhaseAction::PhaseActionAttackerCombatDecision(action) => {
                let casualties = api_convert::unit_stacks_from_openapi(&action.casualties);
                Self::AttackerCombatDecision {
                    casualties: ruleset
                        .resolve_stacks(&casualties)
                        .map_err(resolve_catalog_err)?,
                    order: AttackOrder::resolve(ruleset, &action.order)?,
                }
            }
            openapi_gen::PhaseAction::PhaseActionNoncombatMove(action) => {
                let movement = api_convert::noncombat_move_from_openapi(action)
                    .map_err(|err| NextPhaseError::InvalidWire(err.to_string()))?;
                Self::NoncombatMove(UnitMoves::resolve(ruleset, &movement)?)
            }
            openapi_gen::PhaseAction::PhaseActionMobilization(action) => {
                let placements = api_convert::placed_stacks_from_openapi(&action.placements)
                    .map_err(|err| NextPhaseError::InvalidWire(err.to_string()))?;
                Self::Mobilization(MobilizationAction::resolve(ruleset, &placements)?)
            }
        })
    }
}
