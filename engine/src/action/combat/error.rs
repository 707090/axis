use std::fmt;

use crate::action::BattleKind;
use crate::domain::catalog::{Catalogs, TerritoryId, territory_name};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CombatError {
    BadCasualties,
    /// A transport was chosen as a casualty while other warships could still absorb hits.
    TransportBeforeWarship,
    NoActiveBattle,
    /// No defending power present when starting or authorizing a battle.
    NoDefenderActor,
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
    /// Active SBR battle has no bombable structure (invariant / bad state).
    InvalidBombingTarget(TerritoryId),
}

impl CombatError {
    pub fn format_with_catalogs(&self, catalogs: &Catalogs) -> String {
        match self {
            Self::BadCasualties => "invalid casualty selection".to_string(),
            Self::TransportBeforeWarship => "transports must be taken as casualties after all other warships".to_string(),
            Self::NoActiveBattle => "no active battle".to_string(),
            Self::NoDefenderActor => "no defending power present for battle".to_string(),
            Self::InvalidSubmerge => "invalid submerge selection".to_string(),
            Self::InvalidRetreat(territory) => {
                format!("invalid retreat destination `{}`", territory_name(catalogs, *territory))
            }
            Self::NotContested(territory) => {
                format!("territory `{}` is not a pending battle", territory_name(catalogs, *territory))
            }
            Self::AmphibiousMustResolveFirst { territory, kind } => format!(
                "cannot resolve {kind:?} battle in `{}` while amphibious assaults remain. Any sea combats that are a part of an amphibious assault are resolved as part of the land battle, not separately.",
                territory_name(catalogs, *territory)
            ),
            Self::SbrMustResolveFirst { territory, kind } => format!(
                "cannot resolve {kind:?} battle in `{}` while strategic bombing raids remain",
                territory_name(catalogs, *territory)
            ),
            Self::InvalidBombingTarget(territory) => {
                format!("territory `{}` has no valid bombing target", territory_name(catalogs, *territory))
            }
        }
    }
}

impl fmt::Display for CombatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadCasualties => write!(f, "invalid casualty selection"),
            Self::TransportBeforeWarship => write!(f, "transports must be taken as casualties after all other warships"),
            Self::NoActiveBattle => write!(f, "no active battle"),
            Self::NoDefenderActor => write!(f, "no defending power present for battle"),
            Self::InvalidSubmerge => write!(f, "invalid submerge selection"),
            Self::InvalidRetreat(territory) => write!(f, "invalid retreat destination `{territory}`"),
            Self::NotContested(territory) => write!(f, "territory `{territory}` is not a pending battle"),
            Self::AmphibiousMustResolveFirst { territory, kind } => {
                write!(f, "cannot resolve {kind:?} battle in `{territory}` while amphibious assaults remain")
            }
            Self::SbrMustResolveFirst { territory, kind } => {
                write!(f, "cannot resolve {kind:?} battle in `{territory}` while strategic bombing raids remain")
            }
            Self::InvalidBombingTarget(territory) => write!(f, "territory `{territory}` has no valid bombing target"),
        }
    }
}

impl std::error::Error for CombatError {}
