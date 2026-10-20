use std::fmt;

use crate::domain::api::openapi_gen::{
    CombatError as ApiCombatError, CombatErrorBadCasualties, CombatErrorBombardBelowMinArrived, CombatErrorBombardOverCap,
    CombatErrorInvalidBombardmentSelection, CombatErrorInvalidBombingTarget, CombatErrorInvalidRetreat, CombatErrorInvalidRocketTarget,
    CombatErrorInvalidSubmerge, CombatErrorInvalidUnitMovement, CombatErrorLandSeaUnitsRequireRetreatDestination, CombatErrorMustResolveFirst,
    CombatErrorNoActiveBattle, CombatErrorNoDefenderActor, CombatErrorNoUnitsToRetreat, CombatErrorNonActingPowerUnits, CombatErrorNotContested,
    CombatErrorTransportBeforeWarship,
};
use crate::domain::catalog::{CatalogStrings, TerritoryId};
use crate::domain::combat::BattleKind;

#[derive(Clone, Debug, Eq, PartialEq, o2o::o2o)]
#[from_owned(ApiCombatError)]
#[owned_into(ApiCombatError)]
pub enum CombatError {
    #[pattern(ApiCombatError::CombatErrorBadCasualties(CombatErrorBadCasualties {}))]
    #[into(ApiCombatError::CombatErrorBadCasualties(CombatErrorBadCasualties {}))]
    BadCasualties,
    /// Stack transfer / take / place failed outside casualty assignment validation.
    #[pattern(ApiCombatError::CombatErrorInvalidUnitMovement(CombatErrorInvalidUnitMovement {}))]
    #[into(ApiCombatError::CombatErrorInvalidUnitMovement(CombatErrorInvalidUnitMovement {}))]
    InvalidUnitMovement,
    /// Action referenced units belonging to a power other than the acting seat.
    #[pattern(ApiCombatError::CombatErrorNonActingPowerUnits(CombatErrorNonActingPowerUnits {}))]
    #[into(ApiCombatError::CombatErrorNonActingPowerUnits(CombatErrorNonActingPowerUnits {}))]
    NonActingPowerUnits,
    /// A transport was chosen as a casualty while other warships could still absorb hits.
    #[pattern(ApiCombatError::CombatErrorTransportBeforeWarship(CombatErrorTransportBeforeWarship {}))]
    #[into(ApiCombatError::CombatErrorTransportBeforeWarship(CombatErrorTransportBeforeWarship {}))]
    TransportBeforeWarship,
    #[pattern(ApiCombatError::CombatErrorNoActiveBattle(CombatErrorNoActiveBattle {}))]
    #[into(ApiCombatError::CombatErrorNoActiveBattle(CombatErrorNoActiveBattle {}))]
    NoActiveBattle,
    /// No defending power present when starting or authorizing a battle.
    #[pattern(ApiCombatError::CombatErrorNoDefenderActor(CombatErrorNoDefenderActor {}))]
    #[into(ApiCombatError::CombatErrorNoDefenderActor(CombatErrorNoDefenderActor {}))]
    NoDefenderActor,
    #[pattern(ApiCombatError::CombatErrorInvalidSubmerge(CombatErrorInvalidSubmerge {}))]
    #[into(ApiCombatError::CombatErrorInvalidSubmerge(CombatErrorInvalidSubmerge {}))]
    InvalidSubmerge,
    /// Bad retreat destination (adjacency, attack-source, domain, …). Air-only retreat uses `territory: null`.
    #[pattern(ApiCombatError::CombatErrorInvalidRetreat(CombatErrorInvalidRetreat { territory }))]
    #[into(ApiCombatError::CombatErrorInvalidRetreat(CombatErrorInvalidRetreat { territory: f0.get() }))]
    InvalidRetreat(#[from(TerritoryId::new(territory))] TerritoryId),
    /// `territory: null` was sent while Default-layer land/sea attackers still need a destination.
    #[pattern(ApiCombatError::CombatErrorLandSeaUnitsRequireRetreatDestination(CombatErrorLandSeaUnitsRequireRetreatDestination {}))]
    #[into(ApiCombatError::CombatErrorLandSeaUnitsRequireRetreatDestination(CombatErrorLandSeaUnitsRequireRetreatDestination {}))]
    LandSeaUnitsRequireRetreatDestination,
    /// `None`: no air units to retreat in place. `Some`: no land/sea units to move to that destination.
    #[pattern(ApiCombatError::CombatErrorNoUnitsToRetreat(CombatErrorNoUnitsToRetreat { territory }))]
    #[into(ApiCombatError::CombatErrorNoUnitsToRetreat(CombatErrorNoUnitsToRetreat { territory: f0.map(|t| t.get()) }))]
    NoUnitsToRetreat(#[from(territory.map(TerritoryId::new))] Option<TerritoryId>),
    #[pattern(ApiCombatError::CombatErrorNotContested(CombatErrorNotContested { territory }))]
    #[into(ApiCombatError::CombatErrorNotContested(CombatErrorNotContested { territory: f0.get() }))]
    NotContested(#[from(TerritoryId::new(territory))] TerritoryId),
    #[pattern(ApiCombatError::CombatErrorMustResolveFirst(CombatErrorMustResolveFirst { territory, battle_kind, required }))]
    #[into(ApiCombatError::CombatErrorMustResolveFirst(CombatErrorMustResolveFirst {
        territory: territory.get(),
        battle_kind: kind.into(),
        required: required.into(),
    }))]
    MustResolveFirst {
        #[from(TerritoryId::new(territory))]
        territory: TerritoryId,
        #[from(battle_kind.into())]
        kind: BattleKind,
        #[from(required.into())]
        required: BattleKind,
    },
    /// Active SBR battle has no bombable structure (invariant / bad state).
    #[pattern(ApiCombatError::CombatErrorInvalidBombingTarget(CombatErrorInvalidBombingTarget { territory }))]
    #[into(ApiCombatError::CombatErrorInvalidBombingTarget(CombatErrorInvalidBombingTarget { territory: f0.get() }))]
    InvalidBombingTarget(#[from(TerritoryId::new(territory))] TerritoryId),
    /// Rocket target invalid (source, range, or neutral-blocked path).
    #[pattern(ApiCombatError::CombatErrorInvalidRocketTarget(CombatErrorInvalidRocketTarget { territory }))]
    #[into(ApiCombatError::CombatErrorInvalidRocketTarget(CombatErrorInvalidRocketTarget { territory: f0.get() }))]
    InvalidRocketTarget(#[from(TerritoryId::new(territory))] TerritoryId),
    #[pattern(ApiCombatError::CombatErrorInvalidBombardmentSelection(CombatErrorInvalidBombardmentSelection {}))]
    #[into(ApiCombatError::CombatErrorInvalidBombardmentSelection(CombatErrorInvalidBombardmentSelection {}))]
    InvalidBombardmentSelection,
    #[pattern(ApiCombatError::CombatErrorBombardOverCap(CombatErrorBombardOverCap { sea, land, selected, cap }))]
    #[into(ApiCombatError::CombatErrorBombardOverCap(CombatErrorBombardOverCap {
        sea: sea.get(),
        land: land.get(),
        selected,
        cap,
    }))]
    BombardOverCap {
        #[from(TerritoryId::new(sea))]
        sea: TerritoryId,
        #[from(TerritoryId::new(land))]
        land: TerritoryId,
        selected: u16,
        cap: u16,
    },
    #[pattern(ApiCombatError::CombatErrorBombardBelowMinArrived(CombatErrorBombardBelowMinArrived { sea, land, selected, min }))]
    #[into(ApiCombatError::CombatErrorBombardBelowMinArrived(CombatErrorBombardBelowMinArrived {
        sea: sea.get(),
        land: land.get(),
        selected,
        min,
    }))]
    BombardBelowMinArrived {
        #[from(TerritoryId::new(sea))]
        sea: TerritoryId,
        #[from(TerritoryId::new(land))]
        land: TerritoryId,
        selected: u16,
        min: u16,
    },
}

impl CombatError {
    pub fn format_with_strings(&self, strings: &CatalogStrings) -> String {
        match self {
            Self::BadCasualties => "invalid casualty selection".to_string(),
            Self::InvalidUnitMovement => "invalid unit movement".to_string(),
            Self::NonActingPowerUnits => "cannot move another power's units".to_string(),
            Self::TransportBeforeWarship => "transports must be taken as casualties after all other warships".to_string(),
            Self::NoActiveBattle => "no active battle".to_string(),
            Self::NoDefenderActor => "no defending power present for battle".to_string(),
            Self::InvalidSubmerge => "invalid submerge selection".to_string(),
            Self::InvalidRetreat(territory) => format!(
                "invalid retreat destination `{}` (air-only retreat uses territory null)",
                strings.territory_name(*territory)
            ),
            Self::LandSeaUnitsRequireRetreatDestination => {
                "land/sea attackers require a retreat destination (air-only retreat uses territory null)".to_string()
            }
            Self::NoUnitsToRetreat(None) => "no air units to retreat in place".to_string(),
            Self::NoUnitsToRetreat(Some(territory)) => format!("no land/sea units to retreat to `{}`", strings.territory_name(*territory)),
            Self::NotContested(territory) => {
                format!("territory `{}` is not a pending battle", strings.territory_name(*territory))
            }
            Self::MustResolveFirst { territory, kind, required } => {
                let place = strings.territory_name(*territory);
                match required {
                    BattleKind::Amphibious => format!(
                        "cannot resolve {kind:?} battle in `{place}` while {required} remain. Any sea combats that are a part of an amphibious assault are resolved as part of the land battle, not separately."
                    ),
                    _ => format!("cannot resolve {kind:?} battle in `{place}` while {required} remain"),
                }
            }
            Self::InvalidBombingTarget(territory) => {
                format!("territory `{}` has no valid bombing target", strings.territory_name(*territory))
            }
            Self::InvalidRocketTarget(territory) => {
                format!("territory `{}` is not a valid rocket target", strings.territory_name(*territory))
            }
            Self::InvalidBombardmentSelection => "invalid shore bombardment selection".to_string(),
            Self::BombardOverCap { sea, land, selected, cap } => format!(
                "cannot bombard `{}` from `{}` with {selected} ships: unload cap is {cap}",
                strings.territory_name(*land),
                strings.territory_name(*sea)
            ),
            Self::BombardBelowMinArrived { sea, land, selected, min } => format!(
                "bombardment of `{}` from `{}` must include at least {min} arrived ships, got {selected}",
                strings.territory_name(*land),
                strings.territory_name(*sea)
            ),
        }
    }
}

impl fmt::Display for CombatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadCasualties => write!(f, "invalid casualty selection"),
            Self::InvalidUnitMovement => write!(f, "invalid unit movement"),
            Self::NonActingPowerUnits => write!(f, "cannot move another power's units"),
            Self::TransportBeforeWarship => write!(f, "transports must be taken as casualties after all other warships"),
            Self::NoActiveBattle => write!(f, "no active battle"),
            Self::NoDefenderActor => write!(f, "no defending power present for battle"),
            Self::InvalidSubmerge => write!(f, "invalid submerge selection"),
            Self::InvalidRetreat(territory) => {
                write!(f, "invalid retreat destination `{territory}` (air-only retreat uses territory null)")
            }
            Self::LandSeaUnitsRequireRetreatDestination => {
                write!(f, "land/sea attackers require a retreat destination (air-only retreat uses territory null)")
            }
            Self::NoUnitsToRetreat(None) => write!(f, "no air units to retreat in place"),
            Self::NoUnitsToRetreat(Some(territory)) => write!(f, "no land/sea units to retreat to `{territory}`"),
            Self::NotContested(territory) => write!(f, "territory `{territory}` is not a pending battle"),
            Self::MustResolveFirst { territory, kind, required } => {
                write!(f, "cannot resolve {kind:?} battle in `{territory}` while {required} remain")
            }
            Self::InvalidBombingTarget(territory) => write!(f, "territory `{territory}` has no valid bombing target"),
            Self::InvalidRocketTarget(territory) => write!(f, "territory `{territory}` is not a valid rocket target"),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::openapi_gen::CombatError as ApiCombatError;
    use crate::domain::combat::BattleKind;

    #[test]
    fn combat_error_wire_round_trips_through_every_variant() {
        let cases = [
            CombatError::BadCasualties,
            CombatError::InvalidUnitMovement,
            CombatError::NonActingPowerUnits,
            CombatError::TransportBeforeWarship,
            CombatError::NoActiveBattle,
            CombatError::NoDefenderActor,
            CombatError::InvalidSubmerge,
            CombatError::InvalidRetreat(TerritoryId::new(1)),
            CombatError::LandSeaUnitsRequireRetreatDestination,
            CombatError::NoUnitsToRetreat(None),
            CombatError::NoUnitsToRetreat(Some(TerritoryId::new(1))),
            CombatError::NotContested(TerritoryId::new(1)),
            CombatError::MustResolveFirst {
                territory: TerritoryId::new(1),
                kind: BattleKind::Amphibious,
                required: BattleKind::Regular,
            },
            CombatError::InvalidBombingTarget(TerritoryId::new(1)),
            CombatError::InvalidRocketTarget(TerritoryId::new(1)),
            CombatError::InvalidBombardmentSelection,
            CombatError::BombardOverCap {
                sea: TerritoryId::new(1),
                land: TerritoryId::new(2),
                selected: 5,
                cap: 3,
            },
            CombatError::BombardBelowMinArrived {
                sea: TerritoryId::new(1),
                land: TerritoryId::new(2),
                selected: 1,
                min: 3,
            },
        ];
        for case in cases {
            let wire: ApiCombatError = case.clone().into();
            let json = serde_json::to_string(&wire).unwrap();
            let wire: ApiCombatError = serde_json::from_str(&json).unwrap();
            assert_eq!(CombatError::from(wire), case);
        }
    }
}
