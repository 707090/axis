use std::fmt;

use crate::domain::api::openapi_gen::{Territory, Unit};
use crate::domain::catalog::{PowerId, TerritoryId, UnitId};
use crate::domain::structure::StructureRepairReason;

use super::phase::BattleKind;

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
    NotAllyControlled(TerritoryId),
    HostileSurfaceWarships(TerritoryId),
    InvalidCombatDestination(TerritoryId),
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
    Load(LoadError),
    InsufficientUnits {
        territory: TerritoryId,
        unit: UnitId,
        need: u16,
        have: u16,
    },
}

impl MovementError {
    pub(crate) fn from_stack_placement(err: NextPhaseError) -> Self {
        match err {
            NextPhaseError::DomainMismatch { unit, territory } => {
                Self::DomainMismatch { unit, territory }
            }
            other => panic!("unexpected stack placement during movement: {other:?}"),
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
            Self::NotAllyControlled(territory) => {
                write!(f, "territory `{territory}` is not controlled by an ally")
            }
            Self::HostileSurfaceWarships(territory) => write!(
                f,
                "territory `{territory}` contains hostile surface warships"
            ),
            Self::InvalidCombatDestination(territory) => write!(
                f,
                "territory `{territory}` is not a valid combat move destination"
            ),
            Self::ExceedsMovement {
                unit,
                hops,
                movement_limit,
            } => write!(
                f,
                "unit `{unit}` path has {hops} hops but movement limit is {movement_limit}"
            ),
            Self::InsufficientFuel { unit, need, have } => write!(
                f,
                "unit `{unit}` path requires {need} fuel but only {have} remaining"
            ),
            Self::MissingFuelAbility(unit) => {
                write!(f, "unit `{unit}` does not have a fuel ability")
            }
            Self::NonGenericStack => {
                write!(f, "only generic stacks can move in this phase")
            }
            Self::AlreadyMoved { territory, unit } => {
                write!(
                    f,
                    "unit `{unit}` in `{territory}` has already moved this turn"
                )
            }
            Self::StackOvercommitted {
                origin,
                unit,
                need,
                have,
            } => write!(
                f,
                "unit `{unit}` at `{origin}` overcommitted: need {need}, have {have}"
            ),
            Self::NotBombingTarget(territory) => write!(
                f,
                "territory `{territory}` is not a valid strategic bombing target"
            ),
            Self::IneligibleForStructureAirspace(unit) => {
                write!(f, "unit `{unit}` cannot enter structure airspace")
            }
            Self::NoLandingReachable {
                unit,
                destination,
                remaining,
            } => write!(
                f,
                "unit `{unit}` at `{destination}` has {remaining} fuel remaining but no legal landing zone in range"
            ),
            Self::InvalidAirLandingDestination(territory) => write!(
                f,
                "territory `{territory}` is not a valid air landing destination"
            ),
            Self::AirNotLanded { unit, territory } => write!(
                f,
                "unit `{unit}` is still in sea zone `{territory}` and must land on a carrier or ally land"
            ),
            Self::Load(err) => err.fmt(f),
            Self::InsufficientUnits {
                territory,
                unit,
                need,
                have,
            } => write!(
                f,
                "insufficient units in `{territory}`: need {need} of `{unit}`, have {have}"
            ),
        }
    }
}

impl std::error::Error for MovementError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LoadError {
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
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoMoveLoading { unit } => {
                write!(f, "unit `{unit}` cannot load or unload during movement")
            }
            Self::NonCarrierUnit { unit } => {
                write!(f, "unit `{unit}` is not a cargo carrier")
            }
            Self::HostileUnloadRequired => write!(
                f,
                "combat move load/unload requires a hostile or neutral unload in the path"
            ),
            Self::LoadFromNonFriendlyLand { territory } => {
                write!(f, "cannot load from non-friendly land `{territory}`")
            }
            Self::UnloadToFriendlyInCombat { territory } => {
                write!(
                    f,
                    "cannot unload to friendly land `{territory}` during combat move"
                )
            }
            Self::UnloadToHostileInNoncombat { territory } => {
                write!(
                    f,
                    "cannot unload to hostile land `{territory}` during noncombat move"
                )
            }
            Self::InvalidCargoComposition => write!(f, "cargo does not match carrier profile"),
            Self::UnitAlreadyMoved { unit } => {
                write!(f, "unit `{unit}` has already moved and cannot load")
            }
            Self::EmptyCargo => write!(f, "carrier has no cargo to unload"),
            Self::CargoNotPresent { territory, unit } => {
                write!(f, "unit `{unit}` not present in territory `{territory}`")
            }
            Self::LandNotAdjacent { at, land } => {
                write!(f, "land `{land}` is not adjacent to `{at}`")
            }
            Self::NotLandTerritory { territory } => {
                write!(f, "territory `{territory}` is not land")
            }
            Self::ForeignCargo => write!(f, "cargo must belong to the active power"),
            Self::InvalidLoadPhase => write!(f, "load/unload not allowed in this phase"),
        }
    }
}

impl std::error::Error for LoadError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MobilizationError {
    NoMobilizeStructure(TerritoryId),
    ExceedsMobilizeCapacity {
        territory: TerritoryId,
        count: u16,
        cap: u16,
    },
    PurchaseMismatch,
    StructurePurchaseMismatch,
    InvalidStructurePlacement {
        territory: TerritoryId,
        reason: String,
    },
    UnownedPlacement(TerritoryId),
    DomainMismatch {
        unit: Unit,
        territory: Territory,
    },
    UnitCountOverflow,
}

impl MobilizationError {
    pub(crate) fn from_placement(err: NextPhaseError) -> Self {
        match err {
            NextPhaseError::DomainMismatch { unit, territory } => {
                Self::DomainMismatch { unit, territory }
            }
            NextPhaseError::UnownedPlacement(territory) => Self::UnownedPlacement(territory),
            other => panic!("unexpected placement error: {other:?}"),
        }
    }

    pub(crate) fn from_structure_placement(err: NextPhaseError) -> Self {
        match err {
            NextPhaseError::InvalidStructurePlacement { territory, reason } => {
                Self::InvalidStructurePlacement { territory, reason }
            }
            other => panic!("unexpected structure placement error: {other:?}"),
        }
    }
}

impl fmt::Display for MobilizationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoMobilizeStructure(territory) => write!(
                f,
                "territory `{territory}` has no industrial complex for mobilization"
            ),
            Self::ExceedsMobilizeCapacity {
                territory,
                count,
                cap,
            } => write!(
                f,
                "mobilization in `{territory}` places {count} units but cap is {cap}"
            ),
            Self::PurchaseMismatch => {
                write!(f, "placements do not match pending purchases")
            }
            Self::StructurePurchaseMismatch => write!(
                f,
                "structure placements do not match pending structure purchases"
            ),
            Self::InvalidStructurePlacement { territory, reason } => {
                write!(f, "invalid structure placement in `{territory}`: {reason}")
            }
            Self::UnownedPlacement(territory) => {
                write!(
                    f,
                    "cannot place on unowned or foreign territory `{territory}`"
                )
            }
            Self::DomainMismatch { unit, territory } => write!(
                f,
                "unit `{0}` cannot occupy territory `{1}` due to domain mismatch",
                unit.name,
                territory.name()
            ),
            Self::UnitCountOverflow => write!(f, "unit stack count overflow"),
        }
    }
}

impl std::error::Error for MobilizationError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PurchaseError {
    CostOverflow {
        unit: Unit,
        count: u16,
    },
    InsufficientIpc {
        need: u16,
        have: u16,
    },
    /// Stacks must belong to the active power.
    ForeignPlacement,
    /// Carrier stacks must have empty cargo.
    NonEmptyCargo,
    InvalidStructureRepair {
        territory: TerritoryId,
        structure: crate::domain::catalog::StructureId,
        reason: StructureRepairReason,
    },
    UnitCountOverflow,
}

impl PurchaseError {
    pub(crate) fn from_stack_cost(err: NextPhaseError) -> Self {
        match err {
            NextPhaseError::CostOverflow { unit, count } => Self::CostOverflow { unit, count },
            other => panic!("unexpected stack cost error: {other:?}"),
        }
    }
}

impl fmt::Display for PurchaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CostOverflow { unit, count } => write!(
                f,
                "cost overflow for unit `{0}`: {count}. Total cost for units is too high",
                unit.name
            ),
            Self::InsufficientIpc { need, have } => {
                write!(f, "insufficient IPC: need {need}, have {have}")
            }
            Self::ForeignPlacement => write!(f, "stacks must belong to the active power"),
            Self::NonEmptyCargo => write!(f, "carrier stacks must have empty cargo"),
            Self::InvalidStructureRepair {
                territory,
                structure,
                reason,
            } => write!(
                f,
                "invalid structure repair for `{structure}` in `{territory}`: {reason}"
            ),
            Self::UnitCountOverflow => write!(f, "unit stack count overflow"),
        }
    }
}

impl std::error::Error for PurchaseError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum NextPhaseError {
    WrongPhase {
        expected: super::phase::TurnPhase,
        got: super::phase::TurnPhase,
    },
    UnknownUnit(UnitId),
    CostOverflow {
        unit: Unit,
        count: u16,
    },
    UnknownTerritory(TerritoryId),
    DomainMismatch {
        unit: Unit,
        territory: Territory,
    },
    UnownedPlacement(TerritoryId),
    InvalidStructurePlacement {
        territory: TerritoryId,
        reason: String,
    },
    UnknownStructure(crate::domain::catalog::StructureId),
    InsufficientUnits {
        territory: TerritoryId,
        unit: UnitId,
        need: u16,
        have: u16,
    },
    MovementError(MovementError),
    LoadError(LoadError),
    Mobilization(MobilizationError),
    Purchase(PurchaseError),
    UnitCountOverflow,
    NotContested(TerritoryId),
    AmphibiousMustResolveFirst {
        territory: TerritoryId,
        kind: BattleKind,
    },
    SbrMustResolveFirst {
        territory: TerritoryId,
        kind: BattleKind,
    },
    UnknownPower(PowerId),
    NoActiveBattle,
    BadCasualties,
    /// A transport was chosen as a casualty while other warships could still absorb hits.
    TransportBeforeWarship,
    InvalidSubmerge,
    InvalidRetreat(TerritoryId),
    /// Malformed OpenAPI wire payload (e.g. non-numeric mobilization territory key).
    InvalidWire(String),
}

impl From<MovementError> for NextPhaseError {
    fn from(err: MovementError) -> Self {
        match err {
            MovementError::Load(e) => Self::LoadError(e),
            MovementError::InsufficientUnits {
                territory,
                unit,
                need,
                have,
            } => Self::InsufficientUnits {
                territory,
                unit,
                need,
                have,
            },
            other => Self::MovementError(other),
        }
    }
}

impl From<LoadError> for NextPhaseError {
    fn from(err: LoadError) -> Self {
        Self::LoadError(err)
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

impl fmt::Display for NextPhaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WrongPhase { expected, got } => {
                write!(f, "wrong phase action: expected {expected:?}, got {got:?}")
            }
            Self::UnknownUnit(id) => write!(f, "unknown unit type `{id}`"),
            Self::CostOverflow { unit, count } => {
                write!(
                    f,
                    "cost overflow for unit `{0}`: {count}. Total cost for units is too high",
                    unit.name
                )
            }
            Self::UnknownTerritory(id) => write!(f, "unknown territory `{id}`"),
            Self::DomainMismatch { unit, territory } => write!(
                f,
                "unit `{0}` cannot occupy territory `{1}` due to domain mismatch",
                unit.name,
                territory.name()
            ),
            Self::UnownedPlacement(id) => {
                write!(f, "cannot place on unowned or foreign territory `{id}`")
            }
            Self::InvalidStructurePlacement { territory, reason } => {
                write!(f, "invalid structure placement in `{territory}`: {reason}")
            }
            Self::UnknownStructure(id) => write!(f, "unknown structure `{id}`"),
            Self::InsufficientUnits {
                territory,
                unit,
                need,
                have,
            } => write!(
                f,
                "insufficient `{unit}` in `{territory}`: need {need}, have {have}"
            ),
            Self::MovementError(err) => err.fmt(f),
            Self::LoadError(err) => err.fmt(f),
            Self::Mobilization(err) => err.fmt(f),
            Self::Purchase(err) => err.fmt(f),
            Self::UnitCountOverflow => write!(f, "unit stack count overflow"),
            Self::NotContested(territory) => {
                write!(f, "territory `{territory}` is not a pending battle")
            }
            Self::AmphibiousMustResolveFirst { territory, kind } => write!(
                f,
                "cannot resolve {kind:?} battle in `{territory}` while amphibious assaults remain"
            ),
            Self::SbrMustResolveFirst { territory, kind } => write!(
                f,
                "cannot resolve {kind:?} battle in `{territory}` while strategic bombing raids remain"
            ),
            Self::UnknownPower(id) => write!(f, "unknown power `{id}`"),
            Self::NoActiveBattle => write!(f, "no active battle"),
            Self::BadCasualties => write!(f, "invalid casualty selection"),
            Self::TransportBeforeWarship => write!(
                f,
                "transports must be taken as casualties after all other warships"
            ),
            Self::InvalidSubmerge => write!(f, "invalid submerge selection"),
            Self::InvalidRetreat(territory) => {
                write!(f, "invalid retreat destination `{territory}`")
            }
            Self::InvalidWire(message) => write!(f, "invalid wire action: {message}"),
        }
    }
}

impl std::error::Error for NextPhaseError {}

pub(crate) fn resolve_catalog_err(err: crate::domain::ruleset::ValidateError) -> NextPhaseError {
    match err {
        crate::domain::ruleset::ValidateError::UnknownPower(id) => NextPhaseError::UnknownPower(id),
        crate::domain::ruleset::ValidateError::UnknownUnit(id) => NextPhaseError::UnknownUnit(id),
        crate::domain::ruleset::ValidateError::UnknownTerritory(id) => {
            NextPhaseError::UnknownTerritory(id)
        }
        crate::domain::ruleset::ValidateError::UnknownStructure(id) => {
            NextPhaseError::UnknownStructure(id)
        }
        crate::domain::ruleset::ValidateError::InvalidStructureRepairKey(key) => {
            NextPhaseError::InvalidWire(format!("invalid structure repair key `{key}`"))
        }
        other => unreachable!("unexpected catalog lookup error: {other}"),
    }
}
