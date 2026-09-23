pub mod combat;
pub mod error;
pub mod mobilization;
pub mod movement;
pub mod purchase;
mod transition;

use crate::domain::catalog::TerritoryDef;
use crate::domain::combat::BattleKind;
use crate::domain::phase::TurnPhase;
use crate::domain::stack::UnitMoves;

use movement::{BombardSelection, CombatMoveOrders};

pub use combat::{AttackOrder, legal_retreat_destinations};
pub use error::NextPhaseError;
pub use mobilization::{MobilizationAction, MobilizationError, MobilizationPlacements};
pub use movement::MovementError;
pub use purchase::PurchaseAction;
pub use purchase::PurchaseError;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PhaseAction<'a> {
    Purchase(PurchaseAction<'a>),
    CombatMove(CombatMoveOrders<'a>),
    ResolveCombat { territory: TerritoryDef<'a>, kind: BattleKind },
    SelectBombardment(Vec<BombardSelection<'a>>),
    SelectBombardCasualties(crate::domain::stack::LayeredUnitStacks<'a>),
    SelectAaaCasualties(crate::domain::stack::LayeredUnitStacks<'a>),
    SelectAttackerSubmerge(crate::domain::stack::LayeredUnitStacks<'a>),
    SelectDefenderSubmerge(crate::domain::stack::LayeredUnitStacks<'a>),
    SelectDefenderFirstStrikeCasualties(crate::domain::stack::LayeredUnitStacks<'a>),
    SelectAttackerFirstStrikeCasualties(crate::domain::stack::LayeredUnitStacks<'a>),
    SelectDefenderCasualties(crate::domain::stack::LayeredUnitStacks<'a>),
    SelectAttackerCasualties(crate::domain::stack::LayeredUnitStacks<'a>),
    AttackerCombatDecision { order: AttackOrder<'a> },
    StrandedAircraftLanding(UnitMoves<'a>),
    NoncombatMove(UnitMoves<'a>),
    Mobilization(MobilizationAction<'a>),
}

impl<'a> PhaseAction<'a> {
    pub fn phase(&self) -> TurnPhase {
        match self {
            Self::Purchase(_) => TurnPhase::Purchase,
            Self::CombatMove(_) => TurnPhase::CombatMove,
            Self::ResolveCombat { .. } => TurnPhase::CombatSelectBattle,
            Self::SelectBombardment(_) => TurnPhase::CombatSelectBombardment,
            Self::SelectBombardCasualties(_) => TurnPhase::CombatBombardCasualties,
            Self::SelectAaaCasualties(_) => TurnPhase::CombatAaaCasualties,
            Self::SelectAttackerSubmerge(_) => TurnPhase::CombatAttackerSubmerge,
            Self::SelectDefenderSubmerge(_) => TurnPhase::CombatDefenderSubmerge,
            Self::SelectDefenderFirstStrikeCasualties(_) => TurnPhase::CombatDefenderFirstStrikeCasualties,
            Self::SelectAttackerFirstStrikeCasualties(_) => TurnPhase::CombatAttackerFirstStrikeCasualties,
            Self::SelectDefenderCasualties(_) => TurnPhase::CombatDefenderCasualties,
            Self::SelectAttackerCasualties(_) => TurnPhase::CombatAttackerCasualties,
            Self::AttackerCombatDecision { .. } => TurnPhase::CombatAttackerDecision,
            Self::StrandedAircraftLanding(_) => TurnPhase::StrandedAircraftLanding,
            Self::NoncombatMove(_) => TurnPhase::NoncombatMove,
            Self::Mobilization(_) => TurnPhase::Mobilization,
        }
    }
}
