pub mod combat;
pub mod error;
pub mod mobilization;
pub mod movement;
pub mod purchase;
pub mod research;
mod transition;

use crate::domain::catalog::TerritoryId;
use crate::domain::combat::BattleKind;
use crate::domain::phase::{CombatStep, TurnPhase};
use crate::domain::stack::{LayeredUnitStacks, UnitMoves};

use movement::{BombardSelection, CombatMoveOrders};

pub use combat::{AttackOrder, legal_retreat_destinations};
pub use error::NextPhaseError;
pub use mobilization::{MobilizationAction, MobilizationError, MobilizationPlacements};
pub use movement::{MovementError, NeedsCompanion, NeedsContinuation};
pub use purchase::PurchaseAction;
pub use purchase::PurchaseError;
pub use research::ResearchError;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PhaseAction {
    ResearchBuy {
        dice_count: u16,
    },
    ResearchSelectChart {
        chart: u16,
    },
    Purchase(PurchaseAction),
    CombatMove(CombatMoveOrders),
    ResolveCombat {
        territory: TerritoryId,
        kind: BattleKind,
    },
    /// Fire or decline the active Rockets battle (`target: None` declines).
    SelectRocketTarget {
        target: Option<TerritoryId>,
    },
    SelectBombardment(Vec<BombardSelection>),
    /// Stack selection for any stack-shaped combat pause (casualties, bombard/AAA, SBR).
    /// Semantics come from [`TurnPhase`], not from this action. Submerge uses [`Self::Move`].
    SelectStacks(LayeredUnitStacks),
    AttackerCombatDecision {
        order: AttackOrder,
    },
    /// Relocation for Noncombat Move, Stranded Aircraft Landing, Submerge, or Commit Interceptors.
    /// Semantics come from [`TurnPhase`], not from this action. Combat Move stays [`Self::CombatMove`].
    Move(UnitMoves),
    Mobilization(MobilizationAction),
    /// Resign the acting seat's alliance and end the game. Legal in any non-GameOver phase.
    Resign,
}

impl PhaseAction {
    /// Whether this action is legal for the current turn phase (ignores contextual payloads such as
    /// [`TurnPhase::CommitInterceptors`]` power`).
    pub fn valid_for(&self, phase: TurnPhase) -> bool {
        use crate::domain::phase::ResearchStep;
        match (self, phase) {
            (Self::ResearchBuy { .. }, TurnPhase::Research { step: ResearchStep::BuyDice })
            | (
                Self::ResearchSelectChart { .. },
                TurnPhase::Research {
                    step: ResearchStep::SelectChart,
                },
            )
            | (Self::Purchase(_), TurnPhase::Purchase)
            | (Self::CombatMove(_), TurnPhase::CombatMove)
            | (Self::ResolveCombat { .. }, TurnPhase::CombatSelectBattle)
            | (Self::SelectRocketTarget { .. }, TurnPhase::SelectRocketTarget)
            | (
                Self::SelectBombardment(_),
                TurnPhase::Combat {
                    step: CombatStep::SelectBombardment,
                },
            )
            | (
                Self::SelectStacks(_),
                TurnPhase::Combat {
                    step: CombatStep::BombardCasualties | CombatStep::AaaCasualties | CombatStep::Casualties { .. },
                },
            )
            | (Self::SelectStacks(_), TurnPhase::StrategicBombing { .. })
            | (
                Self::AttackerCombatDecision { .. },
                TurnPhase::Combat {
                    step: CombatStep::AttackerDecision,
                },
            )
            | (
                Self::Move(_),
                TurnPhase::StrandedAircraftLanding { .. }
                | TurnPhase::NoncombatMove
                | TurnPhase::CommitInterceptors { .. }
                | TurnPhase::Combat {
                    step: CombatStep::Submerge { .. },
                },
            )
            | (Self::Mobilization(_), TurnPhase::Mobilization)
            | (Self::Resign, _) => true,
            _ => false,
        }
    }
}
