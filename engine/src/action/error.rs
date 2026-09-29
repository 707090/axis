use std::fmt;

use crate::domain::api::convert::ConvertError;
use crate::domain::catalog::AllianceId;

use super::mobilization::MobilizationError;
use super::movement::MovementError;
use super::purchase::PurchaseError;
use crate::domain::combat::CombatError;
use crate::domain::phase::TurnPhase;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum NextPhaseError {
    WrongPhase {
        expected: TurnPhase,
        got: TurnPhase,
    },
    MovementError(MovementError),
    Mobilization(MobilizationError),
    Purchase(PurchaseError),
    Combat(CombatError),
    Convert(ConvertError),
    /// Malformed or invalid wire payload at runtime (e.g. SBR target validation).
    InvalidWire(String),
    GameOver {
        victor: AllianceId,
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
            Self::WrongPhase { expected, got } => format!("wrong phase action: expected {expected:?}, got {got:?}"),
            Self::MovementError(err) => err.format_with_strings(pack),
            Self::Mobilization(err) => err.format_with_strings(pack),
            Self::Purchase(err) => err.format_with_strings(pack),
            Self::Combat(err) => err.format_with_strings(pack),
            Self::Convert(err) => err.format_with_strings(pack),
            Self::InvalidWire(message) => format!("invalid wire action: {message}"),
            Self::GameOver { victor } => {
                let name = crate::domain::catalog::alliance_name(pack, *victor);
                format!("game is over: {name} won")
            }
        }
    }
}

impl fmt::Display for NextPhaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WrongPhase { expected, got } => {
                write!(f, "wrong phase action: expected {expected:?}, got {got:?}")
            }
            Self::MovementError(err) => err.fmt(f),
            Self::Mobilization(err) => err.fmt(f),
            Self::Purchase(err) => err.fmt(f),
            Self::Combat(err) => err.fmt(f),
            Self::Convert(err) => err.fmt(f),
            Self::InvalidWire(message) => write!(f, "invalid wire action: {message}"),
            Self::GameOver { victor } => write!(f, "game is over: alliance {victor} won"),
        }
    }
}

impl std::error::Error for NextPhaseError {}
