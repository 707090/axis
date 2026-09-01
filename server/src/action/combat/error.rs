use std::fmt;

use crate::action::BattleKind;
use crate::domain::catalog::TerritoryId;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CombatError {
    BadCasualties,
    /// A transport was chosen as a casualty while other warships could still absorb hits.
    TransportBeforeWarship,
    NoActiveBattle,
    InvalidSubmerge,
    InvalidRetreat(TerritoryId),
    NotContested(TerritoryId),
    AmphibiousMustResolveFirst {
        territory: TerritoryId,
        kind: BattleKind,
    },
    SbrMustResolveFirst {
        territory: TerritoryId,
        kind: BattleKind,
    },
}

impl fmt::Display for CombatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadCasualties => write!(f, "invalid casualty selection"),
            Self::TransportBeforeWarship => write!(f, "transports must be taken as casualties after all other warships"),
            Self::NoActiveBattle => write!(f, "no active battle"),
            Self::InvalidSubmerge => write!(f, "invalid submerge selection"),
            Self::InvalidRetreat(territory) => write!(f, "invalid retreat destination `{territory}`"),
            Self::NotContested(territory) => write!(f, "territory `{territory}` is not a pending battle"),
            Self::AmphibiousMustResolveFirst { territory, kind } => {
                write!(f, "cannot resolve {kind:?} battle in `{territory}` while amphibious assaults remain")
            }
            Self::SbrMustResolveFirst { territory, kind } => {
                write!(f, "cannot resolve {kind:?} battle in `{territory}` while strategic bombing raids remain")
            }
        }
    }
}

impl std::error::Error for CombatError {}
