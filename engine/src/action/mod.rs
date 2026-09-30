pub mod combat;
pub mod error;
pub mod mobilization;
pub mod movement;
pub mod purchase;
mod transition;

use crate::domain::catalog::{PowerId, TerritoryDef};
use crate::domain::combat::BattleKind;
use crate::domain::phase::{SbrRaidStep, TurnPhase};
use crate::domain::stack::{LayeredUnitStacks, PlacedUnitStacks, UnitMoves};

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
    /// Defending power commits fighters as SBR interceptors (keyed by raided territory).
    CommitInterceptors(PlacedUnitStacks<'a>),
    ResolveCombat {
        territory: TerritoryDef<'a>,
        kind: BattleKind,
    },
    SelectBombardment(Vec<BombardSelection<'a>>),
    SelectBombardCasualties(LayeredUnitStacks<'a>),
    SelectAaaCasualties(LayeredUnitStacks<'a>),
    SelectAttackerSubmerge(LayeredUnitStacks<'a>),
    SelectDefenderSubmerge(LayeredUnitStacks<'a>),
    SelectDefenderFirstStrikeCasualties(LayeredUnitStacks<'a>),
    SelectAttackerFirstStrikeCasualties(LayeredUnitStacks<'a>),
    SelectDefenderCasualties(LayeredUnitStacks<'a>),
    SelectAttackerCasualties(LayeredUnitStacks<'a>),
    AttackerCombatDecision {
        order: AttackOrder<'a>,
    },
    SelectStrategicBombingDefenderCasualties(LayeredUnitStacks<'a>),
    SelectStrategicBombingAttackerCasualties(LayeredUnitStacks<'a>),
    SelectStrategicBombingAaaCasualties(LayeredUnitStacks<'a>),
    StrandedAircraftLanding(UnitMoves<'a>),
    NoncombatMove(UnitMoves<'a>),
    Mobilization(MobilizationAction<'a>),
}

impl<'a> PhaseAction<'a> {
    /// Whether this action is legal for the current turn phase (ignores contextual payloads such as
    /// [`TurnPhase::CommitInterceptors`]` power`).
    pub fn valid_for(&self, phase: TurnPhase) -> bool {
        match (self, phase) {
            (Self::Purchase(_), TurnPhase::Purchase)
            | (Self::CombatMove(_), TurnPhase::CombatMove)
            | (Self::CommitInterceptors(_), TurnPhase::CommitInterceptors { .. })
            | (Self::ResolveCombat { .. }, TurnPhase::CombatSelectBattle)
            | (Self::SelectBombardment(_), TurnPhase::CombatSelectBombardment)
            | (Self::SelectBombardCasualties(_), TurnPhase::CombatBombardCasualties)
            | (Self::SelectAaaCasualties(_), TurnPhase::CombatAaaCasualties)
            | (Self::SelectAttackerSubmerge(_), TurnPhase::CombatAttackerSubmerge)
            | (Self::SelectDefenderSubmerge(_), TurnPhase::CombatDefenderSubmerge)
            | (Self::SelectDefenderFirstStrikeCasualties(_), TurnPhase::CombatDefenderFirstStrikeCasualties)
            | (Self::SelectAttackerFirstStrikeCasualties(_), TurnPhase::CombatAttackerFirstStrikeCasualties)
            | (Self::SelectDefenderCasualties(_), TurnPhase::CombatDefenderCasualties)
            | (Self::SelectAttackerCasualties(_), TurnPhase::CombatAttackerCasualties)
            | (Self::AttackerCombatDecision { .. }, TurnPhase::CombatAttackerDecision)
            | (
                Self::SelectStrategicBombingDefenderCasualties(_),
                TurnPhase::StrategicBombing {
                    step: SbrRaidStep::DefenderCasualties,
                },
            )
            | (
                Self::SelectStrategicBombingAttackerCasualties(_),
                TurnPhase::StrategicBombing {
                    step: SbrRaidStep::AttackerCasualties,
                },
            )
            | (
                Self::SelectStrategicBombingAaaCasualties(_),
                TurnPhase::StrategicBombing {
                    step: SbrRaidStep::FacilityAaaCasualties,
                },
            )
            | (Self::StrandedAircraftLanding(_), TurnPhase::StrandedAircraftLanding)
            | (Self::NoncombatMove(_), TurnPhase::NoncombatMove)
            | (Self::Mobilization(_), TurnPhase::Mobilization) => true,
            _ => false,
        }
    }

    /// Representative phase for [`NextPhaseError::WrongPhase`] `got` (display only).
    pub(crate) fn wrong_phase_got(&self) -> TurnPhase {
        match self {
            Self::Purchase(_) => TurnPhase::Purchase,
            Self::CombatMove(_) => TurnPhase::CombatMove,
            // Wire CommitInterceptors carries no power; placeholder is display-only.
            Self::CommitInterceptors(_) => TurnPhase::CommitInterceptors { power: PowerId::new(0) },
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
            Self::SelectStrategicBombingDefenderCasualties(_) => TurnPhase::StrategicBombing {
                step: SbrRaidStep::DefenderCasualties,
            },
            Self::SelectStrategicBombingAttackerCasualties(_) => TurnPhase::StrategicBombing {
                step: SbrRaidStep::AttackerCasualties,
            },
            Self::SelectStrategicBombingAaaCasualties(_) => TurnPhase::StrategicBombing {
                step: SbrRaidStep::FacilityAaaCasualties,
            },
            Self::StrandedAircraftLanding(_) => TurnPhase::StrandedAircraftLanding,
            Self::NoncombatMove(_) => TurnPhase::NoncombatMove,
            Self::Mobilization(_) => TurnPhase::Mobilization,
        }
    }
}
