pub mod air_carrier;
pub mod air_landing;
pub mod attacker_combat_decision;
pub mod casualties;
pub mod combat_move;
pub mod error;
pub mod load;
pub mod mobilization;
pub mod movement;
pub mod passability;
pub mod phase;
pub mod purchase;
pub mod resolve_combat;
pub mod strategic_bombing;
pub mod submerge;

pub use attacker_combat_decision::AttackOrder;
pub use combat_move::CombatMoveOrders;
pub use error::{LoadError, MobilizationError, MovementError, NextPhaseError, PurchaseError};
pub use mobilization::MobilizationAction;
pub use phase::{BattleKind, PendingBattle, TurnPhase, check_battle_order};
pub use purchase::PurchaseAction;

use crate::domain::catalog::TerritoryDef;
use crate::domain::stack::UnitMoves;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PhaseAction<'a> {
    Purchase(PurchaseAction<'a>),
    CombatMove(CombatMoveOrders<'a>),
    ResolveCombat {
        territory: TerritoryDef<'a>,
        kind: BattleKind,
    },
    SelectAaaCasualties(crate::domain::stack::UnitStacks<'a>),
    SelectAttackerSubmerge(crate::domain::stack::UnitStacks<'a>),
    SelectDefenderSubmerge(crate::domain::stack::UnitStacks<'a>),
    SelectDefenderFirstStrikeCasualties(crate::domain::stack::UnitStacks<'a>),
    SelectAttackerFirstStrikeCasualties(crate::domain::stack::UnitStacks<'a>),
    SelectDefenderCasualties(crate::domain::stack::UnitStacks<'a>),
    AttackerCombatDecision {
        casualties: crate::domain::stack::UnitStacks<'a>,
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
            Self::ResolveCombat { .. } => TurnPhase::CombatSelectBattle,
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
