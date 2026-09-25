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
    /// Stranded-landing moves may only relocate the acting power's stranded aircraft.
    NotStrandedOwner {
        unit: UnitId,
    },
    /// Stranded-landing action submitted when no defending aircraft need the one-space landing.
    NoStrandedAircraft,
    NoMoveLoading {
        unit: UnitId,
    },
    NonCarrierUnit {
        unit: UnitId,
    },
    HostileUnloadRequired,
    LoadInNonFriendlySea {
        territory: TerritoryId,
    },
    UnloadToNonHostileInCombat {
        territory: TerritoryId,
    },
    UnloadToNonFriendlyInNoncombat {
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
    /// Load/unload only on own or same-alliance carriers.
    ForeignCarrier,
    /// Moving stack must belong to the active power (unless an ally-carrier guest exception applies).
    ForeignStack {
        unit: UnitId,
    },
    /// Travel steps require the carrier to belong to the active power (ally guest use is load/unload only).
    NotCarrierOwner,
    /// Guest land units board an ally transport on one turn and offload on a later turn (not both).
    AllyCarrierSameTurnLoadUnload,
    InvalidLoadPhase,
    InsufficientUnits {
        territory: TerritoryId,
        unit: UnitId,
        need: u16,
        have: u16,
    },
    MultipleUnloadSteps,
    AntiAircraftCombatMove {
        unit: UnitId,
    },
    ImpassableTerritory(TerritoryId),
    BombardArrivalOverCap {
        sea: TerritoryId,
        arriving: u16,
        cap: u16,
    },
    /// Disengage listed a territory with no enemy units present after Combat Move.
    DisengageNoEnemies {
        territory: TerritoryId,
    },
    /// Disengage listed a territory that still has non-Passive enemy units.
    DisengageNotEligible {
        territory: TerritoryId,
    },
    /// Disengage listed a territory with no attacking units of the active power present.
    DisengageNoAttackers {
        territory: TerritoryId,
    },
    /// Amphibious unload from a disengaged sea that still has ignored enemy submarines requires
    /// a warship of the attacking power in that sea (1942 2e p.13).
    AmphibiousIgnoredSubsNeedWarship {
        sea: TerritoryId,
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
            Self::NotStrandedOwner { unit } => format!("unit `{}` is not owned by the power landing stranded aircraft", unit_name(catalogs, *unit)),
            Self::NoStrandedAircraft => "no stranded defending aircraft require a landing action".to_string(),
            Self::NoMoveLoading { unit } => format!("unit `{}` cannot load or unload during movement", unit_name(catalogs, *unit)),
            Self::NonCarrierUnit { unit } => format!("unit `{}` is not a cargo carrier", unit_name(catalogs, *unit)),
            Self::HostileUnloadRequired => "combat move load/unload requires a hostile or neutral unload in the path".to_string(),
            Self::LoadInNonFriendlySea { territory } => {
                format!("cannot load in non-friendly sea zone `{}`", territory_name(catalogs, *territory))
            }
            Self::UnloadToNonHostileInCombat { territory } => {
                format!(
                    "cannot unload to non-hostile land `{}` during combat move",
                    territory_name(catalogs, *territory)
                )
            }
            Self::UnloadToNonFriendlyInNoncombat { territory } => {
                format!(
                    "noncombat offload must be into a friendly territory; `{}` is not friendly",
                    territory_name(catalogs, *territory)
                )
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
            Self::ForeignCarrier => "carrier must belong to the active power or a friendly power".to_string(),
            Self::ForeignStack { unit } => format!("unit `{}` does not belong to the active power", unit_name(catalogs, *unit)),
            Self::NotCarrierOwner => "cannot travel a transport belonging to another power".to_string(),
            Self::AllyCarrierSameTurnLoadUnload => "land units on a friendly transport must load and offload on separate turns".to_string(),
            Self::InvalidLoadPhase => "load/unload not allowed in this phase".to_string(),
            Self::InsufficientUnits { territory, unit, need, have } => format!(
                "insufficient units in `{}`: need {need} of `{}`, have {have}",
                territory_name(catalogs, *territory),
                unit_name(catalogs, *unit)
            ),
            Self::MultipleUnloadSteps => "movement path has more than one unload step".to_string(),
            Self::AntiAircraftCombatMove { unit } => {
                format!("unit `{}` cannot move during combat move", unit_name(catalogs, *unit))
            }
            Self::ImpassableTerritory(territory) => format!("territory `{}` is impassable", territory_name(catalogs, *territory)),
            Self::BombardArrivalOverCap { sea, arriving, cap } => format!(
                "cannot combat-move {arriving} bombard-capable ships into `{}`: unload cap is {cap}",
                territory_name(catalogs, *sea)
            ),
            Self::DisengageNoEnemies { territory } => format!(
                "cannot disengage `{}`: no enemy units present after combat move",
                territory_name(catalogs, *territory)
            ),
            Self::DisengageNotEligible { territory } => format!(
                "cannot disengage `{}`: enemy units include non-Passive forces",
                territory_name(catalogs, *territory)
            ),
            Self::DisengageNoAttackers { territory } => format!(
                "cannot disengage `{}`: no attacking units present after combat move",
                territory_name(catalogs, *territory)
            ),
            Self::AmphibiousIgnoredSubsNeedWarship { sea } => format!(
                "cannot amphibious-assault from `{}`: ignored enemy submarines require a warship of the attacking power",
                territory_name(catalogs, *sea)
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
            Self::NotStrandedOwner { unit } => write!(f, "unit `{unit}` is not owned by the power landing stranded aircraft"),
            Self::NoStrandedAircraft => write!(f, "no stranded defending aircraft require a landing action"),
            Self::NoMoveLoading { unit } => write!(f, "unit `{unit}` cannot load or unload during movement"),
            Self::NonCarrierUnit { unit } => write!(f, "unit `{unit}` is not a cargo carrier"),
            Self::HostileUnloadRequired => write!(f, "combat move load/unload requires a hostile or neutral unload in the path"),
            Self::LoadInNonFriendlySea { territory } => write!(f, "cannot load in non-friendly sea zone `{territory}`"),
            Self::UnloadToNonHostileInCombat { territory } => write!(f, "cannot unload to non-hostile land `{territory}` during combat move"),
            Self::UnloadToNonFriendlyInNoncombat { territory } => {
                write!(f, "noncombat offload must be into a friendly territory; `{territory}` is not friendly")
            }
            Self::InvalidCargoComposition => write!(f, "cargo does not match carrier profile"),
            Self::UnitAlreadyMoved { unit } => write!(f, "unit `{unit}` has already moved and cannot load"),
            Self::EmptyCargo => write!(f, "carrier has no cargo to unload"),
            Self::CargoNotPresent { territory, unit } => write!(f, "unit `{unit}` not present in territory `{territory}`"),
            Self::LandNotAdjacent { at, land } => write!(f, "land `{land}` is not adjacent to `{at}`"),
            Self::NotLandTerritory { territory } => write!(f, "territory `{territory}` is not land"),
            Self::ForeignCargo => write!(f, "cargo must belong to the active power"),
            Self::ForeignCarrier => write!(f, "carrier must belong to the active power or a friendly power"),
            Self::ForeignStack { unit } => write!(f, "unit `{unit}` does not belong to the active power"),
            Self::NotCarrierOwner => write!(f, "cannot travel a transport belonging to another power"),
            Self::AllyCarrierSameTurnLoadUnload => {
                write!(f, "land units on a friendly transport must load and offload on separate turns")
            }
            Self::InvalidLoadPhase => write!(f, "load/unload not allowed in this phase"),
            Self::InsufficientUnits { territory, unit, need, have } => write!(f, "insufficient units in `{territory}`: need {need} of `{unit}`, have {have}"),
            Self::MultipleUnloadSteps => write!(f, "movement path has more than one unload step"),
            Self::AntiAircraftCombatMove { unit } => write!(f, "unit `{unit}` cannot move during combat move"),
            Self::ImpassableTerritory(territory) => write!(f, "territory `{territory}` is impassable"),
            Self::BombardArrivalOverCap { sea, arriving, cap } => {
                write!(f, "cannot combat-move {arriving} bombard-capable ships into `{sea}`: unload cap is {cap}")
            }
            Self::DisengageNoEnemies { territory } => write!(f, "cannot disengage `{territory}`: no enemy units present after combat move"),
            Self::DisengageNotEligible { territory } => write!(f, "cannot disengage `{territory}`: enemy units include non-Passive forces"),
            Self::DisengageNoAttackers { territory } => write!(f, "cannot disengage `{territory}`: no attacking units present after combat move"),
            Self::AmphibiousIgnoredSubsNeedWarship { sea } => write!(
                f,
                "cannot amphibious-assault from `{sea}`: ignored enemy submarines require a warship of the attacking power"
            ),
        }
    }
}

impl std::error::Error for MovementError {}
