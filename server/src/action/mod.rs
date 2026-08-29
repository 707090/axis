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

use crate::domain::catalog::TerritoryDef;
use crate::domain::stack::{UnitMoves, UnitStacks};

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
}
