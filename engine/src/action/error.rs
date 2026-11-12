use std::fmt;

use super::mobilization::MobilizationError;
use super::movement::MovementError;
use super::purchase::PurchaseError;
use super::research::ResearchError;
use crate::domain::api::convert::ConvertError;
use crate::domain::api::openapi_gen::{
    NextPhaseError as ApiNextPhaseError, NextPhaseErrorCombat, NextPhaseErrorConvert, NextPhaseErrorGameOver, NextPhaseErrorInvalidWire,
    NextPhaseErrorMobilization, NextPhaseErrorMovement, NextPhaseErrorPurchase, NextPhaseErrorResearch, NextPhaseErrorWrongPhase,
};
use crate::domain::combat::CombatError;
use crate::domain::phase::{GameOverReason, TurnPhase};

#[derive(Clone, Debug, Eq, PartialEq, o2o::o2o)]
#[from_owned(ApiNextPhaseError)]
#[owned_into(ApiNextPhaseError)]
pub enum NextPhaseError {
    #[pattern(ApiNextPhaseError::NextPhaseErrorWrongPhase(NextPhaseErrorWrongPhase { expected }))]
    #[into(ApiNextPhaseError::NextPhaseErrorWrongPhase(NextPhaseErrorWrongPhase { expected: expected.into() }))]
    WrongPhase {
        #[from(expected.into())]
        expected: TurnPhase,
    },
    #[pattern(ApiNextPhaseError::NextPhaseErrorMovement(NextPhaseErrorMovement { error }))]
    #[into(ApiNextPhaseError::NextPhaseErrorMovement(NextPhaseErrorMovement { error: f0.into() }))]
    MovementError(#[from(error.into())] MovementError),
    #[pattern(ApiNextPhaseError::NextPhaseErrorMobilization(NextPhaseErrorMobilization { error }))]
    #[into(ApiNextPhaseError::NextPhaseErrorMobilization(NextPhaseErrorMobilization { error: f0.into() }))]
    Mobilization(#[from(error.into())] MobilizationError),
    #[pattern(ApiNextPhaseError::NextPhaseErrorPurchase(NextPhaseErrorPurchase { error }))]
    #[into(ApiNextPhaseError::NextPhaseErrorPurchase(NextPhaseErrorPurchase { error: f0.into() }))]
    Purchase(#[from(error.into())] PurchaseError),
    #[pattern(ApiNextPhaseError::NextPhaseErrorResearch(NextPhaseErrorResearch { error }))]
    #[into(ApiNextPhaseError::NextPhaseErrorResearch(NextPhaseErrorResearch { error: f0.into() }))]
    Research(#[from(error.into())] ResearchError),
    #[pattern(ApiNextPhaseError::NextPhaseErrorCombat(NextPhaseErrorCombat { error }))]
    #[into(ApiNextPhaseError::NextPhaseErrorCombat(NextPhaseErrorCombat { error: f0.into() }))]
    Combat(#[from(error.into())] CombatError),
    #[pattern(ApiNextPhaseError::NextPhaseErrorConvert(NextPhaseErrorConvert { error }))]
    #[into(ApiNextPhaseError::NextPhaseErrorConvert(NextPhaseErrorConvert { error: f0.into() }))]
    Convert(#[from(error.into())] ConvertError),
    /// Malformed or invalid wire payload at runtime (e.g. SBR target validation).
    #[pattern(ApiNextPhaseError::NextPhaseErrorInvalidWire(NextPhaseErrorInvalidWire { message }))]
    #[into(ApiNextPhaseError::NextPhaseErrorInvalidWire(NextPhaseErrorInvalidWire { message: f0 }))]
    InvalidWire(#[from(message)] String),
    #[pattern(ApiNextPhaseError::NextPhaseErrorGameOver(NextPhaseErrorGameOver { reason }))]
    #[into(ApiNextPhaseError::NextPhaseErrorGameOver(NextPhaseErrorGameOver { reason: reason.into() }))]
    GameOver {
        #[from(reason.into())]
        reason: GameOverReason,
    },
}

impl From<MovementError> for NextPhaseError {
    fn from(err: MovementError) -> Self {
        Self::MovementError(err)
    }
}

impl From<MobilizationError> for NextPhaseError {
    fn from(err: MobilizationError) -> Self {
        Self::Mobilization(err)
    }
}

impl From<PurchaseError> for NextPhaseError {
    fn from(err: PurchaseError) -> Self {
        Self::Purchase(err)
    }
}

impl From<ResearchError> for NextPhaseError {
    fn from(err: ResearchError) -> Self {
        Self::Research(err)
    }
}

impl From<CombatError> for NextPhaseError {
    fn from(err: CombatError) -> Self {
        Self::Combat(err)
    }
}

impl From<ConvertError> for NextPhaseError {
    fn from(err: ConvertError) -> Self {
        Self::Convert(err)
    }
}

impl NextPhaseError {
    pub fn format_with_strings(&self, strings: &crate::domain::catalog::GameConfigStrings, locale: &str) -> String {
        let Some(pack) = strings.locale(locale) else {
            return self.to_string();
        };
        match self {
            Self::WrongPhase { expected } => format!("wrong phase action: expected {expected:?}"),
            Self::MovementError(err) => err.format_with_strings(pack),
            Self::Mobilization(err) => err.format_with_strings(pack),
            Self::Purchase(err) => err.format_with_strings(pack),
            Self::Research(err) => err.format_with_strings(pack),
            Self::Combat(err) => err.format_with_strings(pack),
            Self::Convert(err) => err.format_with_strings(pack),
            Self::InvalidWire(message) => format!("invalid wire action: {message}"),
            Self::GameOver { reason } => match reason {
                GameOverReason::Victory { alliance } => {
                    let name = pack.alliance_name(*alliance);
                    format!("game is over: {name} won")
                }
                GameOverReason::Resignation { alliance } => {
                    let name = pack.alliance_name(*alliance);
                    format!("game is over: {name} resigned")
                }
            },
        }
    }
}

impl fmt::Display for NextPhaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WrongPhase { expected } => {
                write!(f, "wrong phase action: expected {expected:?}")
            }
            Self::MovementError(err) => err.fmt(f),
            Self::Mobilization(err) => err.fmt(f),
            Self::Purchase(err) => err.fmt(f),
            Self::Research(err) => err.fmt(f),
            Self::Combat(err) => err.fmt(f),
            Self::Convert(err) => err.fmt(f),
            Self::InvalidWire(message) => write!(f, "invalid wire action: {message}"),
            Self::GameOver { reason } => match reason {
                GameOverReason::Victory { alliance } => write!(f, "game is over: alliance {alliance} won"),
                GameOverReason::Resignation { alliance } => write!(f, "game is over: alliance {alliance} resigned"),
            },
        }
    }
}

impl std::error::Error for NextPhaseError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::movement::{NeedsCompanion, NeedsContinuation};
    use crate::domain::catalog::{AllianceId, TerritoryId, UnitId};
    use crate::domain::phase::TurnPhase;

    #[test]
    fn next_phase_error_wire_round_trips_through_every_variant() {
        let cases = [
            NextPhaseError::WrongPhase { expected: TurnPhase::Purchase },
            NextPhaseError::MovementError(MovementError::NotAdjacent {
                from: TerritoryId::new(1),
                to: TerritoryId::new(2),
            }),
            NextPhaseError::MovementError(MovementError::NeedsContinuation(NeedsContinuation::AircraftLanding {
                unit: UnitId::new(0),
                destination: TerritoryId::new(3),
                remaining: 2,
            })),
            NextPhaseError::MovementError(MovementError::NeedsCompanion(NeedsCompanion::EscortWithoutBomber {
                destination: TerritoryId::new(4),
            })),
            NextPhaseError::MovementError(MovementError::NeedsContinuation(NeedsContinuation::Incomplete(TerritoryId::new(5)))),
            NextPhaseError::Mobilization(MobilizationError::UnitCountOverflow),
            NextPhaseError::Purchase(PurchaseError::UnitCountOverflow),
            NextPhaseError::Research(ResearchError::InsufficientIpc { need: 5, have: 2 }),
            NextPhaseError::Combat(CombatError::NoUnitsToRetreat(None)),
            NextPhaseError::Combat(CombatError::NoUnitsToRetreat(Some(TerritoryId::new(9)))),
            NextPhaseError::Convert(ConvertError::EmptyMovementPath),
            NextPhaseError::InvalidWire("bad".to_string()),
            NextPhaseError::GameOver {
                reason: GameOverReason::Victory { alliance: AllianceId::new(0) },
            },
            NextPhaseError::GameOver {
                reason: GameOverReason::Resignation { alliance: AllianceId::new(1) },
            },
        ];
        for case in cases {
            let wire: ApiNextPhaseError = case.clone().into();
            let json = serde_json::to_string(&wire).unwrap();
            let wire: ApiNextPhaseError = serde_json::from_str(&json).unwrap();
            assert_eq!(NextPhaseError::from(wire), case);
        }
    }
}
