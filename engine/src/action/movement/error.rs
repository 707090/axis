use std::fmt;

use crate::domain::api::openapi_gen::{
    NeedsCompanion as ApiNeedsCompanion, NeedsCompanionEscortWithoutBomber, NeedsCompanionLoneTransportDisengagingSub, NeedsCompanionTransportUnloadForBombard,
    NeedsContinuation as ApiNeedsContinuation, NeedsContinuationAircraftLanding, NeedsContinuationIncomplete,
};
use crate::domain::catalog::{CatalogStrings, TerritoryId, UnitId};
use crate::domain::stack::BoardLayer;

/// Path-local obligations: resolvable by extending or editing this move’s path.
///
/// Same tuple-variant-wrapping-a-named-struct wire shape as `CombatStep`/`TurnPhase`.
#[derive(Clone, Debug, Eq, PartialEq, o2o::o2o)]
#[from_owned(ApiNeedsContinuation)]
#[owned_into(ApiNeedsContinuation)]
pub enum NeedsContinuation {
    /// Mid-path / incomplete finalization — destination is only valid if the move continues.
    #[pattern(ApiNeedsContinuation::NeedsContinuationIncomplete(NeedsContinuationIncomplete { territory: t }))]
    #[into(ApiNeedsContinuation::NeedsContinuationIncomplete(NeedsContinuationIncomplete { territory: f0.get() }))]
    Incomplete(#[from(TerritoryId::new(t))] TerritoryId),
    /// Current tip is not a landing, but a legal landing is still in fuel range.
    #[pattern(ApiNeedsContinuation::NeedsContinuationAircraftLanding(NeedsContinuationAircraftLanding { unit, destination, remaining }))]
    #[into(ApiNeedsContinuation::NeedsContinuationAircraftLanding(NeedsContinuationAircraftLanding {
        unit: unit.get(),
        destination: destination.get(),
        remaining,
    }))]
    AircraftLanding {
        #[from(UnitId::new(unit))]
        unit: UnitId,
        #[from(TerritoryId::new(destination))]
        destination: TerritoryId,
        remaining: u16,
    },
    /// Combat move load/unload requires a hostile or neutral unload in the path.
    #[pattern(ApiNeedsContinuation::NeedsContinuationHostileUnload(_))]
    #[into(ApiNeedsContinuation::NeedsContinuationHostileUnload(crate::domain::api::openapi_gen::NeedsContinuationHostileUnload {}))]
    HostileUnload,
}

/// Batch-local obligations: resolvable by adding or changing a companion move in the draft.
///
/// Same tuple-variant-wrapping-a-named-struct wire shape as `CombatStep`/`TurnPhase`.
#[derive(Clone, Debug, Eq, PartialEq, o2o::o2o)]
#[from_owned(ApiNeedsCompanion)]
#[owned_into(ApiNeedsCompanion)]
pub enum NeedsCompanion {
    /// Bombard-capable arrivals into a sea exceed the amphibious unload cap from that sea.
    #[pattern(ApiNeedsCompanion::NeedsCompanionTransportUnloadForBombard(NeedsCompanionTransportUnloadForBombard { sea, arriving, cap }))]
    #[into(ApiNeedsCompanion::NeedsCompanionTransportUnloadForBombard(NeedsCompanionTransportUnloadForBombard {
        sea: sea.get(),
        arriving,
        cap,
    }))]
    TransportUnloadForBombard {
        #[from(TerritoryId::new(sea))]
        sea: TerritoryId,
        arriving: u16,
        cap: u16,
    },
    /// Amphibious unload from a disengaged sea with ignored enemy subs needs an attacking warship (1942 2e p.13).
    #[pattern(ApiNeedsCompanion::NeedsCompanionLoneTransportDisengagingSub(NeedsCompanionLoneTransportDisengagingSub { sea }))]
    #[into(ApiNeedsCompanion::NeedsCompanionLoneTransportDisengagingSub(NeedsCompanionLoneTransportDisengagingSub { sea: sea.get() }))]
    LoneTransportDisengagingSub {
        #[from(TerritoryId::new(sea))]
        sea: TerritoryId,
    },
    /// SBR escort ends at a dest with no strategic bomber in this batch — needs a bomber companion.
    #[pattern(ApiNeedsCompanion::NeedsCompanionEscortWithoutBomber(NeedsCompanionEscortWithoutBomber { destination }))]
    #[into(ApiNeedsCompanion::NeedsCompanionEscortWithoutBomber(NeedsCompanionEscortWithoutBomber { destination: destination.get() }))]
    EscortWithoutBomber {
        #[from(TerritoryId::new(destination))]
        destination: TerritoryId,
    },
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
    ExceedsFuel {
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
    InvalidAirLandingDestination(TerritoryId),
    AirNotLanded {
        unit: UnitId,
        territory: TerritoryId,
    },
    NeedsContinuation(NeedsContinuation),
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
    NoCombatMovement {
        unit: UnitId,
    },
    ImpassableTerritory(TerritoryId),
    NeedsCompanion(NeedsCompanion),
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
}

impl MovementError {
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
            Self::ExceedsFuel { unit, need, have } => format!("unit `{}` path requires {need} fuel but only {have} remaining", strings.unit_name(*unit)),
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
            Self::InvalidAirLandingDestination(territory) => {
                format!("territory `{}` is not a valid air landing destination", strings.territory_name(*territory))
            }
            Self::AirNotLanded { unit, territory } => format!(
                "unit `{}` at `{}` is not on a valid landing (ally land held since turn start, or a carrier)",
                strings.unit_name(*unit),
                strings.territory_name(*territory)
            ),
            Self::NeedsContinuation(reason) => match reason {
                NeedsContinuation::Incomplete(territory) => format!(
                    "move ending at `{}` is incomplete and needs further path steps",
                    strings.territory_name(*territory)
                ),
                NeedsContinuation::AircraftLanding { unit, destination, remaining } => format!(
                    "unit `{}` at `{}` has {remaining} fuel remaining and must continue to a legal landing zone",
                    strings.unit_name(*unit),
                    strings.territory_name(*destination)
                ),
                NeedsContinuation::HostileUnload => "combat move load/unload requires a hostile or neutral unload in the path".to_string(),
            },
            Self::NotStrandedOwner { unit } => format!("unit `{}` is not owned by the power landing stranded aircraft", strings.unit_name(*unit)),
            Self::NoStrandedAircraft => "no stranded defending aircraft require a landing action".to_string(),
            Self::NoMoveLoading { unit } => format!("unit `{}` cannot load or unload during movement", strings.unit_name(*unit)),
            Self::NonCarrierUnit { unit } => format!("unit `{}` is not a cargo carrier", strings.unit_name(*unit)),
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
            Self::NoCombatMovement { unit } => {
                format!("unit `{}` cannot move during combat move", strings.unit_name(*unit))
            }
            Self::ImpassableTerritory(territory) => format!("territory `{}` is impassable", strings.territory_name(*territory)),
            Self::NeedsCompanion(reason) => match reason {
                NeedsCompanion::TransportUnloadForBombard { sea, arriving, cap } => format!(
                    "cannot combat-move {arriving} bombard-capable ships into `{}`: unload cap is {cap}",
                    strings.territory_name(*sea)
                ),
                NeedsCompanion::LoneTransportDisengagingSub { sea } => format!(
                    "cannot amphibious-assault from `{}`: ignored enemy submarines require a warship of the attacking power",
                    strings.territory_name(*sea)
                ),
                NeedsCompanion::EscortWithoutBomber { destination } => format!(
                    "strategic bombing escort at `{}` needs a bomber of the attacking power on the same target",
                    strings.territory_name(*destination)
                ),
            },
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
            Self::ExceedsFuel { unit, need, have } => write!(f, "unit `{unit}` path requires {need} fuel but only {have} remaining"),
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
            Self::InvalidAirLandingDestination(territory) => write!(f, "territory `{territory}` is not a valid air landing destination"),
            Self::AirNotLanded { unit, territory } => {
                write!(
                    f,
                    "unit `{unit}` at `{territory}` is not on a valid landing (ally land held since turn start, or a carrier)"
                )
            }
            Self::NeedsContinuation(reason) => match reason {
                NeedsContinuation::Incomplete(territory) => write!(f, "move ending at `{territory}` is incomplete and needs further path steps"),
                NeedsContinuation::AircraftLanding { unit, destination, remaining } => write!(
                    f,
                    "unit `{unit}` at `{destination}` has {remaining} fuel remaining and must continue to a legal landing zone"
                ),
                NeedsContinuation::HostileUnload => write!(f, "combat move load/unload requires a hostile or neutral unload in the path"),
            },
            Self::NotStrandedOwner { unit } => write!(f, "unit `{unit}` is not owned by the power landing stranded aircraft"),
            Self::NoStrandedAircraft => write!(f, "no stranded defending aircraft require a landing action"),
            Self::NoMoveLoading { unit } => write!(f, "unit `{unit}` cannot load or unload during movement"),
            Self::NonCarrierUnit { unit } => write!(f, "unit `{unit}` is not a cargo carrier"),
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
            Self::NoCombatMovement { unit } => write!(f, "unit `{unit}` cannot move during combat move"),
            Self::ImpassableTerritory(territory) => write!(f, "territory `{territory}` is impassable"),
            Self::NeedsCompanion(reason) => match reason {
                NeedsCompanion::TransportUnloadForBombard { sea, arriving, cap } => {
                    write!(f, "cannot combat-move {arriving} bombard-capable ships into `{sea}`: unload cap is {cap}")
                }
                NeedsCompanion::LoneTransportDisengagingSub { sea } => write!(
                    f,
                    "cannot amphibious-assault from `{sea}`: ignored enemy submarines require a warship of the attacking power"
                ),
                NeedsCompanion::EscortWithoutBomber { destination } => write!(
                    f,
                    "strategic bombing escort at `{destination}` needs a bomber of the attacking power on the same target"
                ),
            },
            Self::DisengageNoEnemies { territory } => write!(f, "cannot disengage `{territory}`: no enemy units present after combat move"),
            Self::DisengageNotEligible { territory } => write!(f, "cannot disengage `{territory}`: enemy units include non-Passive forces"),
            Self::DisengageNoAttackers { territory } => write!(f, "cannot disengage `{territory}`: no attacking units present after combat move"),
        }
    }
}

impl std::error::Error for MovementError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needs_continuation_wire_round_trips_through_every_variant() {
        let cases = [
            NeedsContinuation::Incomplete(TerritoryId::new(5)),
            NeedsContinuation::AircraftLanding {
                unit: UnitId::new(1),
                destination: TerritoryId::new(2),
                remaining: 3,
            },
            NeedsContinuation::HostileUnload,
        ];
        for case in cases {
            let wire: ApiNeedsContinuation = case.clone().into();
            let json = serde_json::to_string(&wire).unwrap();
            let back: ApiNeedsContinuation = serde_json::from_str(&json).unwrap();
            let round_tripped: NeedsContinuation = back.into();
            assert_eq!(round_tripped, case, "round trip through {json}");
        }
    }

    #[test]
    fn needs_companion_wire_round_trips_through_every_variant() {
        let cases = [
            NeedsCompanion::TransportUnloadForBombard {
                sea: TerritoryId::new(1),
                arriving: 4,
                cap: 2,
            },
            NeedsCompanion::LoneTransportDisengagingSub { sea: TerritoryId::new(3) },
            NeedsCompanion::EscortWithoutBomber {
                destination: TerritoryId::new(4),
            },
        ];
        for case in cases {
            let wire: ApiNeedsCompanion = case.clone().into();
            let json = serde_json::to_string(&wire).unwrap();
            let back: ApiNeedsCompanion = serde_json::from_str(&json).unwrap();
            let round_tripped: NeedsCompanion = back.into();
            assert_eq!(round_tripped, case, "round trip through {json}");
        }
    }

    #[test]
    fn nested_grades_are_structural() {
        assert!(matches!(
            MovementError::NeedsCompanion(NeedsCompanion::LoneTransportDisengagingSub { sea: TerritoryId::new(1) }),
            MovementError::NeedsCompanion(_)
        ));
        assert!(matches!(
            MovementError::NeedsCompanion(NeedsCompanion::EscortWithoutBomber {
                destination: TerritoryId::new(2)
            }),
            MovementError::NeedsCompanion(_)
        ));
        assert!(matches!(
            MovementError::NeedsCompanion(NeedsCompanion::TransportUnloadForBombard {
                sea: TerritoryId::new(1),
                arriving: 2,
                cap: 1
            }),
            MovementError::NeedsCompanion(_)
        ));
        assert!(matches!(
            MovementError::NeedsContinuation(NeedsContinuation::HostileUnload),
            MovementError::NeedsContinuation(_)
        ));
        assert!(matches!(
            MovementError::NeedsContinuation(NeedsContinuation::Incomplete(TerritoryId::new(3))),
            MovementError::NeedsContinuation(_)
        ));
        assert!(matches!(
            MovementError::NeedsContinuation(NeedsContinuation::AircraftLanding {
                unit: UnitId::new(0),
                destination: TerritoryId::new(1),
                remaining: 1
            }),
            MovementError::NeedsContinuation(_)
        ));
        assert!(!matches!(
            MovementError::NoAircraftLandingReachable {
                unit: UnitId::new(0),
                destination: TerritoryId::new(1),
                remaining: 0
            },
            MovementError::NeedsContinuation(_) | MovementError::NeedsCompanion(_)
        ));
        assert!(!matches!(
            MovementError::InvalidPath,
            MovementError::NeedsContinuation(_) | MovementError::NeedsCompanion(_)
        ));
    }
}
