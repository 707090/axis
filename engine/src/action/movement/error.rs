use std::fmt;

use crate::domain::catalog::{CatalogStrings, TerritoryId, UnitId};
use crate::domain::stack::BoardLayer;

/// How a [`MovementError`] relates to tentative / graded destination UI.
///
/// `Legal` is not a grade — a successful plan is `Ok`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ErrorGrade {
    /// Resolvable by extending or editing this move’s path.
    NeedsContinuation,
    /// Resolvable by adding or changing a companion move in the draft batch.
    NeedsCompanion,
    /// Not a highlightable / queueable destination.
    Invalid,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MovementError {
    DomainMismatch {
        unit: UnitId,
        territory: TerritoryId,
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
    /// `UnitMove.destination_layer` is not allowed for this phase / move kind.
    InvalidDestinationLayer {
        layer: BoardLayer,
    },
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
    /// From this tip, no legal landing is reachable with remaining fuel (impossible — not a continuation).
    NoAircraftLandingReachable {
        unit: UnitId,
        destination: TerritoryId,
        remaining: u16,
    },
    /// Current tip is not a landing, but a legal landing is still in fuel range (continue the path).
    NeedsContinuationAircraftLanding {
        unit: UnitId,
        destination: TerritoryId,
        remaining: u16,
    },
    InvalidAirLandingDestination(TerritoryId),
    AirNotLanded {
        unit: UnitId,
        territory: TerritoryId,
    },
    /// Mid-path / incomplete finalization — destination is only valid if the move continues.
    NeedsContinuation(TerritoryId),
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
    /// Combat move load/unload requires a hostile or neutral unload in the path.
    NeedsHostileUnload,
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
    /// An unload step must be the final [`MoveAction`] in the path (no travel/load after unload).
    UnloadNotLast,
    AntiAircraftCombatMove {
        unit: UnitId,
    },
    ImpassableTerritory(TerritoryId),
    /// Bombard-capable arrivals into a sea exceed the amphibious unload cap from that sea.
    NeedsCompanionTransportUnloadForBombard {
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
    /// Amphibious unload from a disengaged sea with ignored enemy subs needs an attacking warship (1942 2e p.13).
    NeedsCompanionLoneTransportDisengagingSub {
        sea: TerritoryId,
    },
    /// SBR escort ends at a dest with no strategic bomber in this batch — needs a bomber companion.
    NeedsCompanionEscortWithoutBomber {
        destination: TerritoryId,
    },
}

impl MovementError {
    pub fn error_grade(&self) -> ErrorGrade {
        match self {
            Self::NeedsContinuation(_) | Self::NeedsHostileUnload | Self::NeedsContinuationAircraftLanding { .. } => ErrorGrade::NeedsContinuation,
            Self::NeedsCompanionLoneTransportDisengagingSub { .. }
            | Self::NeedsCompanionTransportUnloadForBombard { .. }
            | Self::NeedsCompanionEscortWithoutBomber { .. } => ErrorGrade::NeedsCompanion,
            _ => ErrorGrade::Invalid,
        }
    }

    pub fn format_with_strings(&self, strings: &CatalogStrings) -> String {
        match self {
            Self::DomainMismatch { unit, territory } => format!(
                "unit `{}` cannot occupy territory `{}` due to domain mismatch",
                strings.unit_name(*unit),
                strings.territory_name(*territory)
            ),
            Self::InvalidPath => "invalid movement path".to_string(),
            Self::NotAdjacent { from, to } => format!(
                "territories `{}` and `{}` are not adjacent",
                strings.territory_name(*from),
                strings.territory_name(*to)
            ),
            Self::CanalClosed { canal, from, to, blocker } => format!(
                "cannot transit `{canal}` from `{}` to `{}`: `{}` is not friendly-controlled",
                strings.territory_name(*from),
                strings.territory_name(*to),
                strings.territory_name(*blocker)
            ),
            Self::PassedHostileTerritory(territory) => format!("movement path passes through hostile territory `{}`", strings.territory_name(*territory)),
            Self::InvalidMovementDestination(territory) => format!("territory `{}` is not a valid movement destination", strings.territory_name(*territory)),
            Self::InvalidDestinationLayer { layer } => format!("board layer `{layer}` is not a valid movement destination layer"),
            Self::ExceedsMovement { unit, hops, movement_limit } => format!(
                "unit `{}` path has {hops} hops but movement limit is {movement_limit}",
                strings.unit_name(*unit)
            ),
            Self::InsufficientFuel { unit, need, have } => format!("unit `{}` path requires {need} fuel but only {have} remaining", strings.unit_name(*unit)),
            Self::MissingFuelAbility(unit) => format!("unit `{}` does not have a fuel ability", strings.unit_name(*unit)),
            Self::NonGenericStack => "only generic stacks can move in this phase".to_string(),
            Self::AlreadyMoved { territory, unit } => format!(
                "unit `{}` in `{}` has already moved this turn",
                strings.unit_name(*unit),
                strings.territory_name(*territory)
            ),
            Self::StackOvercommitted { origin, unit, need, have } => format!(
                "unit `{}` at `{}` overcommitted: need {need}, have {have}",
                strings.unit_name(*unit),
                strings.territory_name(*origin)
            ),
            Self::NotBombingTarget(territory) => format!("territory `{}` is not a valid strategic bombing target", strings.territory_name(*territory)),
            Self::IneligibleForStructureAirspace(unit) => {
                format!("unit `{}` cannot enter structure airspace", strings.unit_name(*unit))
            }
            Self::NoAircraftLandingReachable { unit, destination, remaining } => format!(
                "unit `{}` at `{}` has {remaining} fuel remaining but no legal landing zone in range",
                strings.unit_name(*unit),
                strings.territory_name(*destination)
            ),
            Self::NeedsContinuationAircraftLanding { unit, destination, remaining } => format!(
                "unit `{}` at `{}` has {remaining} fuel remaining and must continue to a legal landing zone",
                strings.unit_name(*unit),
                strings.territory_name(*destination)
            ),
            Self::InvalidAirLandingDestination(territory) => {
                format!("territory `{}` is not a valid air landing destination", strings.territory_name(*territory))
            }
            Self::AirNotLanded { unit, territory } => format!(
                "unit `{}` at `{}` is not on a valid landing (ally land held since turn start, or a carrier)",
                strings.unit_name(*unit),
                strings.territory_name(*territory)
            ),
            Self::NeedsContinuation(territory) => format!(
                "move ending at `{}` is incomplete and needs further path steps",
                strings.territory_name(*territory)
            ),
            Self::NotStrandedOwner { unit } => format!("unit `{}` is not owned by the power landing stranded aircraft", strings.unit_name(*unit)),
            Self::NoStrandedAircraft => "no stranded defending aircraft require a landing action".to_string(),
            Self::NoMoveLoading { unit } => format!("unit `{}` cannot load or unload during movement", strings.unit_name(*unit)),
            Self::NonCarrierUnit { unit } => format!("unit `{}` is not a cargo carrier", strings.unit_name(*unit)),
            Self::NeedsHostileUnload => "combat move load/unload requires a hostile or neutral unload in the path".to_string(),
            Self::LoadInNonFriendlySea { territory } => {
                format!("cannot load in non-friendly sea zone `{}`", strings.territory_name(*territory))
            }
            Self::UnloadToNonHostileInCombat { territory } => {
                format!("cannot unload to non-hostile land `{}` during combat move", strings.territory_name(*territory))
            }
            Self::UnloadToNonFriendlyInNoncombat { territory } => {
                format!(
                    "noncombat offload must be into a friendly territory; `{}` is not friendly",
                    strings.territory_name(*territory)
                )
            }
            Self::InvalidCargoComposition => "cargo does not match carrier profile".to_string(),
            Self::UnitAlreadyMoved { unit } => format!("unit `{}` has already moved and cannot load", strings.unit_name(*unit)),
            Self::EmptyCargo => "carrier has no cargo to unload".to_string(),
            Self::CargoNotPresent { territory, unit } => format!(
                "unit `{}` not present in territory `{}`",
                strings.unit_name(*unit),
                strings.territory_name(*territory)
            ),
            Self::LandNotAdjacent { at, land } => format!("land `{}` is not adjacent to `{}`", strings.territory_name(*land), strings.territory_name(*at)),
            Self::NotLandTerritory { territory } => format!("territory `{}` is not land", strings.territory_name(*territory)),
            Self::ForeignCargo => "cargo must belong to the active power".to_string(),
            Self::ForeignCarrier => "carrier must belong to the active power or a friendly power".to_string(),
            Self::ForeignStack { unit } => format!("unit `{}` does not belong to the active power", strings.unit_name(*unit)),
            Self::NotCarrierOwner => "cannot travel a transport belonging to another power".to_string(),
            Self::AllyCarrierSameTurnLoadUnload => "land units on a friendly transport must load and offload on separate turns".to_string(),
            Self::InvalidLoadPhase => "load/unload not allowed in this phase".to_string(),
            Self::InsufficientUnits { territory, unit, need, have } => format!(
                "insufficient units in `{}`: need {need} of `{}`, have {have}",
                strings.territory_name(*territory),
                strings.unit_name(*unit)
            ),
            Self::MultipleUnloadSteps => "movement path has more than one unload step".to_string(),
            Self::UnloadNotLast => "unload must be the last step in the movement path".to_string(),
            Self::AntiAircraftCombatMove { unit } => {
                format!("unit `{}` cannot move during combat move", strings.unit_name(*unit))
            }
            Self::ImpassableTerritory(territory) => format!("territory `{}` is impassable", strings.territory_name(*territory)),
            Self::NeedsCompanionTransportUnloadForBombard { sea, arriving, cap } => format!(
                "cannot combat-move {arriving} bombard-capable ships into `{}`: unload cap is {cap}",
                strings.territory_name(*sea)
            ),
            Self::DisengageNoEnemies { territory } => format!(
                "cannot disengage `{}`: no enemy units present after combat move",
                strings.territory_name(*territory)
            ),
            Self::DisengageNotEligible { territory } => format!(
                "cannot disengage `{}`: enemy units include non-Passive forces",
                strings.territory_name(*territory)
            ),
            Self::DisengageNoAttackers { territory } => format!(
                "cannot disengage `{}`: no attacking units present after combat move",
                strings.territory_name(*territory)
            ),
            Self::NeedsCompanionLoneTransportDisengagingSub { sea } => format!(
                "cannot amphibious-assault from `{}`: ignored enemy submarines require a warship of the attacking power",
                strings.territory_name(*sea)
            ),
            Self::NeedsCompanionEscortWithoutBomber { destination } => format!(
                "strategic bombing escort at `{}` needs a bomber of the attacking power on the same target",
                strings.territory_name(*destination)
            ),
        }
    }
}

impl fmt::Display for MovementError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DomainMismatch { unit, territory } => write!(f, "unit `{unit}` cannot occupy territory `{territory}` due to domain mismatch"),
            Self::InvalidPath => write!(f, "invalid movement path"),
            Self::NotAdjacent { from, to } => {
                write!(f, "territories `{from}` and `{to}` are not adjacent")
            }
            Self::CanalClosed { canal, from, to, blocker } => {
                write!(f, "cannot transit `{canal}` from `{from}` to `{to}`: `{blocker}` is not friendly-controlled")
            }
            Self::PassedHostileTerritory(territory) => write!(f, "movement path passes through hostile territory `{territory}`"),
            Self::InvalidMovementDestination(territory) => write!(f, "territory `{territory}` is not a valid movement destination"),
            Self::InvalidDestinationLayer { layer } => write!(f, "board layer `{layer}` is not a valid movement destination layer"),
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
            Self::NoAircraftLandingReachable { unit, destination, remaining } => write!(
                f,
                "unit `{unit}` at `{destination}` has {remaining} fuel remaining but no legal landing zone in range"
            ),
            Self::NeedsContinuationAircraftLanding { unit, destination, remaining } => write!(
                f,
                "unit `{unit}` at `{destination}` has {remaining} fuel remaining and must continue to a legal landing zone"
            ),
            Self::InvalidAirLandingDestination(territory) => write!(f, "territory `{territory}` is not a valid air landing destination"),
            Self::AirNotLanded { unit, territory } => {
                write!(
                    f,
                    "unit `{unit}` at `{territory}` is not on a valid landing (ally land held since turn start, or a carrier)"
                )
            }
            Self::NeedsContinuation(territory) => write!(f, "move ending at `{territory}` is incomplete and needs further path steps"),
            Self::NotStrandedOwner { unit } => write!(f, "unit `{unit}` is not owned by the power landing stranded aircraft"),
            Self::NoStrandedAircraft => write!(f, "no stranded defending aircraft require a landing action"),
            Self::NoMoveLoading { unit } => write!(f, "unit `{unit}` cannot load or unload during movement"),
            Self::NonCarrierUnit { unit } => write!(f, "unit `{unit}` is not a cargo carrier"),
            Self::NeedsHostileUnload => write!(f, "combat move load/unload requires a hostile or neutral unload in the path"),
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
            Self::UnloadNotLast => write!(f, "unload must be the last step in the movement path"),
            Self::AntiAircraftCombatMove { unit } => write!(f, "unit `{unit}` cannot move during combat move"),
            Self::ImpassableTerritory(territory) => write!(f, "territory `{territory}` is impassable"),
            Self::NeedsCompanionTransportUnloadForBombard { sea, arriving, cap } => {
                write!(f, "cannot combat-move {arriving} bombard-capable ships into `{sea}`: unload cap is {cap}")
            }
            Self::DisengageNoEnemies { territory } => write!(f, "cannot disengage `{territory}`: no enemy units present after combat move"),
            Self::DisengageNotEligible { territory } => write!(f, "cannot disengage `{territory}`: enemy units include non-Passive forces"),
            Self::DisengageNoAttackers { territory } => write!(f, "cannot disengage `{territory}`: no attacking units present after combat move"),
            Self::NeedsCompanionLoneTransportDisengagingSub { sea } => write!(
                f,
                "cannot amphibious-assault from `{sea}`: ignored enemy submarines require a warship of the attacking power"
            ),
            Self::NeedsCompanionEscortWithoutBomber { destination } => write!(
                f,
                "strategic bombing escort at `{destination}` needs a bomber of the attacking power on the same target"
            ),
        }
    }
}

impl std::error::Error for MovementError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_grade_classifies_obligation_variants() {
        assert_eq!(
            MovementError::NeedsCompanionLoneTransportDisengagingSub { sea: TerritoryId::new(1) }.error_grade(),
            ErrorGrade::NeedsCompanion
        );
        assert_eq!(
            MovementError::NeedsCompanionEscortWithoutBomber {
                destination: TerritoryId::new(2)
            }
            .error_grade(),
            ErrorGrade::NeedsCompanion
        );
        assert_eq!(
            MovementError::NeedsCompanionTransportUnloadForBombard {
                sea: TerritoryId::new(1),
                arriving: 2,
                cap: 1
            }
            .error_grade(),
            ErrorGrade::NeedsCompanion
        );
        assert_eq!(MovementError::NeedsHostileUnload.error_grade(), ErrorGrade::NeedsContinuation);
        assert_eq!(
            MovementError::NeedsContinuation(TerritoryId::new(3)).error_grade(),
            ErrorGrade::NeedsContinuation
        );
        assert_eq!(
            MovementError::NeedsContinuationAircraftLanding {
                unit: UnitId::new(0),
                destination: TerritoryId::new(1),
                remaining: 1
            }
            .error_grade(),
            ErrorGrade::NeedsContinuation
        );
        assert_eq!(
            MovementError::NoAircraftLandingReachable {
                unit: UnitId::new(0),
                destination: TerritoryId::new(1),
                remaining: 0
            }
            .error_grade(),
            ErrorGrade::Invalid
        );
        assert_eq!(
            MovementError::InvalidAirLandingDestination(TerritoryId::new(0)).error_grade(),
            ErrorGrade::Invalid
        );
        assert_eq!(MovementError::InvalidPath.error_grade(), ErrorGrade::Invalid);
        assert_eq!(
            MovementError::InvalidMovementDestination(TerritoryId::new(0)).error_grade(),
            ErrorGrade::Invalid
        );
    }
}
