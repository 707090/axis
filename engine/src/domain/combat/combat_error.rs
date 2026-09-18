use std::fmt;

use crate::domain::catalog::{Catalogs, TerritoryId, territory_name};
use crate::domain::combat::BattleKind;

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
    MustResolveFirst {
        territory: TerritoryId,
        kind: BattleKind,
        required: BattleKind,
    },
    /// Active SBR battle has no bombable structure (invariant / bad state).
    InvalidBombingTarget(TerritoryId),
    InvalidBombardmentSelection,
    BombardOverCap {
        sea: TerritoryId,
        land: TerritoryId,
        selected: u16,
        cap: u16,
    },
    BombardBelowMinArrived {
        sea: TerritoryId,
        land: TerritoryId,
        selected: u16,
        min: u16,
    },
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
            Self::MustResolveFirst { territory, kind, required } => {
                let place = territory_name(catalogs, *territory);
                match required {
                    BattleKind::Amphibious => format!(
                        "cannot resolve {kind:?} battle in `{place}` while {required} remain. Any sea combats that are a part of an amphibious assault are resolved as part of the land battle, not separately."
                    ),
                    _ => format!("cannot resolve {kind:?} battle in `{place}` while {required} remain"),
                }
            }
            Self::InvalidBombingTarget(territory) => {
                format!("territory `{}` has no valid bombing target", territory_name(catalogs, *territory))
            }
            Self::InvalidBombardmentSelection => "invalid shore bombardment selection".to_string(),
            Self::BombardOverCap { sea, land, selected, cap } => format!(
                "cannot bombard `{}` from `{}` with {selected} ships: unload cap is {cap}",
                territory_name(catalogs, *land),
                territory_name(catalogs, *sea)
            ),
            Self::BombardBelowMinArrived { sea, land, selected, min } => format!(
                "bombardment of `{}` from `{}` must include at least {min} arrived ships, got {selected}",
                territory_name(catalogs, *land),
                territory_name(catalogs, *sea)
            ),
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
            Self::MustResolveFirst { territory, kind, required } => {
                write!(f, "cannot resolve {kind:?} battle in `{territory}` while {required} remain")
            }
            Self::InvalidBombingTarget(territory) => write!(f, "territory `{territory}` has no valid bombing target"),
            Self::InvalidBombardmentSelection => write!(f, "invalid shore bombardment selection"),
            Self::BombardOverCap { sea, land, selected, cap } => {
                write!(f, "cannot bombard `{land}` from `{sea}` with {selected} ships: unload cap is {cap}")
            }
            Self::BombardBelowMinArrived { sea, land, selected, min } => {
                write!(
                    f,
                    "bombardment of `{land}` from `{sea}` must include at least {min} arrived ships, got {selected}"
                )
            }
        }
    }
}

impl std::error::Error for CombatError {}
