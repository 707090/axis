pub mod air_carrier;
pub mod air_landing;
pub mod combat;
pub mod combat_move;
pub mod error;
pub mod load;
pub mod mobilization;
pub mod movement;
pub mod phase;
pub mod purchase;

use crate::domain::catalog::TerritoryDef;
use crate::domain::stack::UnitMoves;

pub use combat::{AttackOrder, CombatError, check_battle_order, resolvable_battles};
pub use combat_move::CombatMoveOrders;
pub use error::NextPhaseError;
pub use mobilization::{MobilizationAction, MobilizationError, MobilizationPlacements};
pub use movement::MovementError;
pub use phase::{BattleKind, PendingBattle, TurnPhase};
pub use purchase::PurchaseAction;
pub use purchase::PurchaseError;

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
            Self::SelectDefenderFirstStrikeCasualties(_) => TurnPhase::CombatDefenderFirstStrikeCasualties,
            Self::SelectAttackerFirstStrikeCasualties(_) => TurnPhase::CombatAttackerFirstStrikeCasualties,
            Self::SelectDefenderCasualties(_) => TurnPhase::CombatDefenderCasualties,
            Self::AttackerCombatDecision { .. } => TurnPhase::CombatAttackerDecision,
            Self::NoncombatMove(_) => TurnPhase::NoncombatMove,
            Self::Mobilization(_) => TurnPhase::Mobilization,
        }
    }
}
