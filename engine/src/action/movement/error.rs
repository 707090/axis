use std::fmt;

use crate::domain::api::openapi_gen::{Territory, Unit};
use crate::domain::catalog::{Catalogs, TerritoryId, UnitId, territory_name, unit_name};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MovementError {
    DomainMismatch {
        unit: Unit,
        territory: Territory,
    },
    InvalidPath,
    NotAdjacent {
        from: TerritoryId,
        to: TerritoryId,
    },
    CanalClosed {
        canal: String,
        from: TerritoryId,
        to: TerritoryId,
        blocker: TerritoryId,
    },
    PassedHostileTerritory(TerritoryId),
    InvalidMovementDestination(TerritoryId),
    ExceedsMovement {
        unit: UnitId,
        hops: u16,
        movement_limit: u16,
    },
    InsufficientFuel {
        unit: UnitId,
        need: u16,
        have: u16,
    },
    MissingFuelAbility(UnitId),
    NonGenericStack,
    AlreadyMoved {
        territory: TerritoryId,
        unit: UnitId,
    },
    StackOvercommitted {
        origin: TerritoryId,
        unit: UnitId,
        need: u16,
        have: u16,
    },
    NotBombingTarget(TerritoryId),
    IneligibleForStructureAirspace(UnitId),
    NoLandingReachable {
        unit: UnitId,
        destination: TerritoryId,
        remaining: u16,
    },
    InvalidAirLandingDestination(TerritoryId),
    AirNotLanded {
        unit: UnitId,
        territory: TerritoryId,
    },
    NoMoveLoading {
        unit: UnitId,
    },
    NonCarrierUnit {
        unit: UnitId,
    },
    HostileUnloadRequired,
    LoadFromNonFriendlyLand {
        territory: TerritoryId,
    },
    UnloadToFriendlyInCombat {
        territory: TerritoryId,
    },
    UnloadToHostileInNoncombat {
        territory: TerritoryId,
    },
    InvalidCargoComposition,
    UnitAlreadyMoved {
        unit: UnitId,
    },
    EmptyCargo,
    CargoNotPresent {
        territory: TerritoryId,
        unit: UnitId,
    },
    LandNotAdjacent {
        at: TerritoryId,
        land: TerritoryId,
    },
    NotLandTerritory {
        territory: TerritoryId,
    },
    ForeignCargo,
    InvalidLoadPhase,
    InsufficientUnits {
        territory: TerritoryId,
        unit: UnitId,
        need: u16,
        have: u16,
    },
    UnitCountOverflow,
    MultipleUnloadSteps,
    AntiAircraftCombatMove {
        unit: UnitId,
    },
    ImpassableTerritory(TerritoryId),
    BombardShipNotCapable {
        unit: UnitId,
    },
    BombardSeaZoneHostile(TerritoryId),
    BombardOverCommitted {
        sea: TerritoryId,
        land: TerritoryId,
        requested: u16,
        cap: u16,
    },
}

impl MovementError {
    pub fn format_with_catalogs(&self, catalogs: &Catalogs) -> String {
        match self {
            Self::DomainMismatch { unit, territory } => format!("unit `{}` cannot occupy territory `{}` due to domain mismatch", unit.name, territory.name()),
            Self::InvalidPath => "invalid movement path".to_string(),
            Self::NotAdjacent { from, to } => format!(
                "territories `{}` and `{}` are not adjacent",
                territory_name(catalogs, *from),
                territory_name(catalogs, *to)
            ),
            Self::CanalClosed { canal, from, to, blocker } => format!(
                "cannot transit `{canal}` from `{}` to `{}`: `{}` is not friendly-controlled",
                territory_name(catalogs, *from),
                territory_name(catalogs, *to),
                territory_name(catalogs, *blocker)
            ),
            Self::PassedHostileTerritory(territory) => format!("movement path passes through hostile territory `{}`", territory_name(catalogs, *territory)),
            Self::InvalidMovementDestination(territory) => format!("territory `{}` is not a valid movement destination", territory_name(catalogs, *territory)),
            Self::ExceedsMovement { unit, hops, movement_limit } => format!(
                "unit `{}` path has {hops} hops but movement limit is {movement_limit}",
                unit_name(catalogs, *unit)
            ),
            Self::InsufficientFuel { unit, need, have } => format!("unit `{}` path requires {need} fuel but only {have} remaining", unit_name(catalogs, *unit)),
            Self::MissingFuelAbility(unit) => format!("unit `{}` does not have a fuel ability", unit_name(catalogs, *unit)),
            Self::NonGenericStack => "only generic stacks can move in this phase".to_string(),
            Self::AlreadyMoved { territory, unit } => format!(
                "unit `{}` in `{}` has already moved this turn",
                unit_name(catalogs, *unit),
                territory_name(catalogs, *territory)
            ),
            Self::StackOvercommitted { origin, unit, need, have } => format!(
                "unit `{}` at `{}` overcommitted: need {need}, have {have}",
                unit_name(catalogs, *unit),
                territory_name(catalogs, *origin)
            ),
            Self::NotBombingTarget(territory) => format!("territory `{}` is not a valid strategic bombing target", territory_name(catalogs, *territory)),
            Self::IneligibleForStructureAirspace(unit) => {
                format!("unit `{}` cannot enter structure airspace", unit_name(catalogs, *unit))
            }
            Self::NoLandingReachable { unit, destination, remaining } => format!(
                "unit `{}` at `{}` has {remaining} fuel remaining but no legal landing zone in range",
                unit_name(catalogs, *unit),
                territory_name(catalogs, *destination)
            ),
            Self::InvalidAirLandingDestination(territory) => {
                format!("territory `{}` is not a valid air landing destination", territory_name(catalogs, *territory))
            }
            Self::AirNotLanded { unit, territory } => format!(
                "unit `{}` at `{}` is not on a valid landing (ally land held since turn start, or a carrier)",
                unit_name(catalogs, *unit),
                territory_name(catalogs, *territory)
            ),
            Self::NoMoveLoading { unit } => format!("unit `{}` cannot load or unload during movement", unit_name(catalogs, *unit)),
            Self::NonCarrierUnit { unit } => format!("unit `{}` is not a cargo carrier", unit_name(catalogs, *unit)),
            Self::HostileUnloadRequired => "combat move load/unload requires a hostile or neutral unload in the path".to_string(),
            Self::LoadFromNonFriendlyLand { territory } => {
                format!("cannot load from non-friendly land `{}`", territory_name(catalogs, *territory))
            }
            Self::UnloadToFriendlyInCombat { territory } => {
                format!("cannot unload to friendly land `{}` during combat move", territory_name(catalogs, *territory))
            }
            Self::UnloadToHostileInNoncombat { territory } => {
                format!("cannot unload to hostile land `{}` during noncombat move", territory_name(catalogs, *territory))
            }
            Self::InvalidCargoComposition => "cargo does not match carrier profile".to_string(),
            Self::UnitAlreadyMoved { unit } => format!("unit `{}` has already moved and cannot load", unit_name(catalogs, *unit)),
            Self::EmptyCargo => "carrier has no cargo to unload".to_string(),
            Self::CargoNotPresent { territory, unit } => format!(
                "unit `{}` not present in territory `{}`",
                unit_name(catalogs, *unit),
                territory_name(catalogs, *territory)
            ),
            Self::LandNotAdjacent { at, land } => format!(
                "land `{}` is not adjacent to `{}`",
                territory_name(catalogs, *land),
                territory_name(catalogs, *at)
            ),
            Self::NotLandTerritory { territory } => format!("territory `{}` is not land", territory_name(catalogs, *territory)),
            Self::ForeignCargo => "cargo must belong to the active power".to_string(),
            Self::InvalidLoadPhase => "load/unload not allowed in this phase".to_string(),
            Self::InsufficientUnits { territory, unit, need, have } => format!(
                "insufficient units in `{}`: need {need} of `{}`, have {have}",
                territory_name(catalogs, *territory),
                unit_name(catalogs, *unit)
            ),
            Self::UnitCountOverflow => "unit stack count overflow".to_string(),
            Self::MultipleUnloadSteps => "movement path has more than one unload step".to_string(),
            Self::AntiAircraftCombatMove { unit } => {
                format!("unit `{}` cannot move during combat move", unit_name(catalogs, *unit))
            }
            Self::ImpassableTerritory(territory) => format!("territory `{}` is impassable", territory_name(catalogs, *territory)),
            Self::BombardShipNotCapable { unit } => format!("unit `{}` cannot conduct shore bombardment", unit_name(catalogs, *unit)),
            Self::BombardSeaZoneHostile(sea) => format!(
                "sea zone `{}` is not clear of enemy warships; ships there cannot bombard",
                territory_name(catalogs, *sea)
            ),
            Self::BombardOverCommitted { sea, land, requested, cap } => format!(
                "shore bombardment from `{}` into `{}` commits {requested} ships but only {cap} land units unloaded there",
                territory_name(catalogs, *sea),
                territory_name(catalogs, *land)
            ),
        }
    }
}

impl fmt::Display for MovementError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DomainMismatch { unit, territory } => write!(
                f,
                "unit `{0}` cannot occupy territory `{1}` due to domain mismatch",
                unit.name,
                territory.name()
            ),
            Self::InvalidPath => write!(f, "invalid movement path"),
            Self::NotAdjacent { from, to } => {
                write!(f, "territories `{from}` and `{to}` are not adjacent")
            }
            Self::CanalClosed { canal, from, to, blocker } => {
                write!(f, "cannot transit `{canal}` from `{from}` to `{to}`: `{blocker}` is not friendly-controlled")
            }
            Self::PassedHostileTerritory(territory) => write!(f, "movement path passes through hostile territory `{territory}`"),
            Self::InvalidMovementDestination(territory) => write!(f, "territory `{territory}` is not a valid movement destination"),
            Self::ExceedsMovement { unit, hops, movement_limit } => write!(f, "unit `{unit}` path has {hops} hops but movement limit is {movement_limit}"),
            Self::InsufficientFuel { unit, need, have } => write!(f, "unit `{unit}` path requires {need} fuel but only {have} remaining"),
            Self::MissingFuelAbility(unit) => {
                write!(f, "unit `{unit}` does not have a fuel ability")
            }
            Self::NonGenericStack => {
                write!(f, "only generic stacks can move in this phase")
            }
            Self::AlreadyMoved { territory, unit } => {
                write!(f, "unit `{unit}` in `{territory}` has already moved this turn")
            }
            Self::StackOvercommitted { origin, unit, need, have } => write!(f, "unit `{unit}` at `{origin}` overcommitted: need {need}, have {have}"),
            Self::NotBombingTarget(territory) => write!(f, "territory `{territory}` is not a valid strategic bombing target"),
            Self::IneligibleForStructureAirspace(unit) => {
                write!(f, "unit `{unit}` cannot enter structure airspace")
            }
            Self::NoLandingReachable { unit, destination, remaining } => write!(
                f,
                "unit `{unit}` at `{destination}` has {remaining} fuel remaining but no legal landing zone in range"
            ),
            Self::InvalidAirLandingDestination(territory) => write!(f, "territory `{territory}` is not a valid air landing destination"),
            Self::AirNotLanded { unit, territory } => {
                write!(
                    f,
                    "unit `{unit}` at `{territory}` is not on a valid landing (ally land held since turn start, or a carrier)"
                )
            }
            Self::NoMoveLoading { unit } => write!(f, "unit `{unit}` cannot load or unload during movement"),
            Self::NonCarrierUnit { unit } => write!(f, "unit `{unit}` is not a cargo carrier"),
            Self::HostileUnloadRequired => write!(f, "combat move load/unload requires a hostile or neutral unload in the path"),
            Self::LoadFromNonFriendlyLand { territory } => write!(f, "cannot load from non-friendly land `{territory}`"),
            Self::UnloadToFriendlyInCombat { territory } => write!(f, "cannot unload to friendly land `{territory}` during combat move"),
            Self::UnloadToHostileInNoncombat { territory } => write!(f, "cannot unload to hostile land `{territory}` during noncombat move"),
            Self::InvalidCargoComposition => write!(f, "cargo does not match carrier profile"),
            Self::UnitAlreadyMoved { unit } => write!(f, "unit `{unit}` has already moved and cannot load"),
            Self::EmptyCargo => write!(f, "carrier has no cargo to unload"),
            Self::CargoNotPresent { territory, unit } => write!(f, "unit `{unit}` not present in territory `{territory}`"),
            Self::LandNotAdjacent { at, land } => write!(f, "land `{land}` is not adjacent to `{at}`"),
            Self::NotLandTerritory { territory } => write!(f, "territory `{territory}` is not land"),
            Self::ForeignCargo => write!(f, "cargo must belong to the active power"),
            Self::InvalidLoadPhase => write!(f, "load/unload not allowed in this phase"),
            Self::InsufficientUnits { territory, unit, need, have } => write!(f, "insufficient units in `{territory}`: need {need} of `{unit}`, have {have}"),
            Self::UnitCountOverflow => write!(f, "unit stack count overflow"),
            Self::MultipleUnloadSteps => write!(f, "movement path has more than one unload step"),
            Self::AntiAircraftCombatMove { unit } => write!(f, "unit `{unit}` cannot move during combat move"),
            Self::ImpassableTerritory(territory) => write!(f, "territory `{territory}` is impassable"),
            Self::BombardShipNotCapable { unit } => write!(f, "unit `{unit}` cannot conduct shore bombardment"),
            Self::BombardSeaZoneHostile(sea) => write!(f, "sea zone `{sea}` is not clear of enemy warships; ships there cannot bombard"),
            Self::BombardOverCommitted { sea, land, requested, cap } => {
                write!(
                    f,
                    "shore bombardment from `{sea}` into `{land}` commits {requested} ships but only {cap} land units unloaded there"
                )
            }
        }
    }
}

impl std::error::Error for MovementError {}
