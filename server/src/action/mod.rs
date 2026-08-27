pub mod attacker_combat_decision;
pub mod casualties;
pub mod combat_move;
pub mod error;
pub mod mobilization;
pub mod movement;
pub mod noncombat_move;
pub mod phase;
pub mod purchase;
pub mod resolve_combat;
pub mod submerge;

pub use attacker_combat_decision::AttackOrder;
pub use error::NextPhaseError;
pub use mobilization::MobilizationAction;
pub use phase::{check_battle_order, BattleKind, PendingBattle, TurnPhase};
pub use purchase::PurchaseAction;

use crate::ruleset::Ruleset;
use crate::stack::{UnitMovement, UnitStacks};
use crate::territory::Territory;
use crate::dto::turn::PhaseActionIds;

use error::resolve_catalog_err;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PhaseAction<'a> {
    Purchase(PurchaseAction<'a>),
    CombatMove(UnitMovement<'a>),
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
    NoncombatMove(UnitMovement<'a>),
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

    /// Resolve wire/history ids into catalog borrows from `ruleset`.
    ///
    /// This is the trust boundary for action payloads: unknown ids become
    /// [`NextPhaseError::UnknownPower`] / [`UnknownUnit`](NextPhaseError::UnknownUnit) /
    /// [`UnknownTerritory`](NextPhaseError::UnknownTerritory). After a successful resolve,
    /// engine code may treat the returned refs as belonging to `ruleset`.
    pub fn resolve(
        ruleset: &'a Ruleset,
        ids: &PhaseActionIds,
    ) -> Result<Self, NextPhaseError> {
        Ok(match ids {
            PhaseActionIds::Purchase(action) => {
                Self::Purchase(PurchaseAction::resolve(ruleset, action)?)
            }
            PhaseActionIds::CombatMove(movement) => {
                Self::CombatMove(UnitMovement::resolve(ruleset, movement)?)
            }
            PhaseActionIds::ResolveCombat { territory } => Self::ResolveCombat(
                ruleset
                    .territory(*territory)
                    .map_err(resolve_catalog_err)?,
            ),
            PhaseActionIds::SelectAaaCasualties { stacks } => Self::SelectAaaCasualties(
                ruleset
                    .resolve_stacks(stacks)
                    .map_err(resolve_catalog_err)?,
            ),
            PhaseActionIds::SelectAttackerSubmerge { stacks } => Self::SelectAttackerSubmerge(
                ruleset
                    .resolve_stacks(stacks)
                    .map_err(resolve_catalog_err)?,
            ),
            PhaseActionIds::SelectDefenderSubmerge { stacks } => Self::SelectDefenderSubmerge(
                ruleset
                    .resolve_stacks(stacks)
                    .map_err(resolve_catalog_err)?,
            ),
            PhaseActionIds::SelectDefenderFirstStrikeCasualties { stacks } => {
                Self::SelectDefenderFirstStrikeCasualties(
                    ruleset
                        .resolve_stacks(stacks)
                        .map_err(resolve_catalog_err)?,
                )
            }
            PhaseActionIds::SelectAttackerFirstStrikeCasualties { stacks } => {
                Self::SelectAttackerFirstStrikeCasualties(
                    ruleset
                        .resolve_stacks(stacks)
                        .map_err(resolve_catalog_err)?,
                )
            }
            PhaseActionIds::SelectDefenderCasualties { stacks } => Self::SelectDefenderCasualties(
                ruleset
                    .resolve_stacks(stacks)
                    .map_err(resolve_catalog_err)?,
            ),
            PhaseActionIds::AttackerCombatDecision { casualties, order } => {
                Self::AttackerCombatDecision {
                    casualties: ruleset
                        .resolve_stacks(casualties)
                        .map_err(resolve_catalog_err)?,
                    order: AttackOrder::resolve(ruleset, order)?,
                }
            }
            PhaseActionIds::NoncombatMove(movement) => {
                Self::NoncombatMove(UnitMovement::resolve(ruleset, movement)?)
            }
            PhaseActionIds::Mobilization(action) => {
                Self::Mobilization(MobilizationAction::resolve(ruleset, action)?)
            }
        })
    }
}
