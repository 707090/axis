//! Play-action rules errors ↔ OpenAPI wire types.

use crate::action::error::NextPhaseError;
use crate::action::mobilization::MobilizationError;
use crate::action::movement::{MovementError, NeedsCompanion, NeedsContinuation};
use crate::action::purchase::PurchaseError;
use crate::action::research::ResearchError;
use crate::domain::api::convert::error::{ConvertError, TerritoryKeyContext};
use crate::domain::api::openapi_gen;
use crate::domain::catalog::{AllianceId, PowerId, StructureId, TerritoryId, UnitId};
use crate::domain::combat::CombatError;
use crate::domain::structure::StructureRepairReason;

use super::{
    battle_kind_from_openapi, battle_kind_to_openapi, board_layer_from_openapi, board_layer_to_openapi, turn_phase_from_openapi, turn_phase_to_openapi,
};

fn structure_repair_reason_to_openapi(reason: StructureRepairReason) -> openapi_gen::StructureRepairReason {
    match reason {
        StructureRepairReason::NoStructure => openapi_gen::StructureRepairReason::NoStructure,
        StructureRepairReason::StructureMismatch => openapi_gen::StructureRepairReason::StructureMismatch,
        StructureRepairReason::NoDamage => openapi_gen::StructureRepairReason::NoDamage,
        StructureRepairReason::OverRepair => openapi_gen::StructureRepairReason::OverRepair,
        StructureRepairReason::NotControlled => openapi_gen::StructureRepairReason::NotControlled,
    }
}

fn structure_repair_reason_from_openapi(reason: openapi_gen::StructureRepairReason) -> StructureRepairReason {
    match reason {
        openapi_gen::StructureRepairReason::NoStructure => StructureRepairReason::NoStructure,
        openapi_gen::StructureRepairReason::StructureMismatch => StructureRepairReason::StructureMismatch,
        openapi_gen::StructureRepairReason::NoDamage => StructureRepairReason::NoDamage,
        openapi_gen::StructureRepairReason::OverRepair => StructureRepairReason::OverRepair,
        openapi_gen::StructureRepairReason::NotControlled => StructureRepairReason::NotControlled,
    }
}

fn territory_key_context_to_openapi(ctx: TerritoryKeyContext) -> openapi_gen::TerritoryKeyContext {
    use TerritoryKeyContext::*;
    match ctx {
        UnitSetup => openapi_gen::TerritoryKeyContext::UnitSetup,
        StructureSetup => openapi_gen::TerritoryKeyContext::StructureSetup,
        UnitStackPlacements => openapi_gen::TerritoryKeyContext::UnitStackPlacements,
        StructureMobilizationPlacements => openapi_gen::TerritoryKeyContext::StructureMobilizationPlacements,
        TurnHistoryControl => openapi_gen::TerritoryKeyContext::TurnHistoryControl,
        TurnHistoryAttackSources => openapi_gen::TerritoryKeyContext::TurnHistoryAttackSources,
        GameStateControl => openapi_gen::TerritoryKeyContext::GameStateControl,
        GameStateBoardDefault => openapi_gen::TerritoryKeyContext::GameStateBoardDefault,
        GameStateBoardAirspace => openapi_gen::TerritoryKeyContext::GameStateBoardAirspace,
        GameStateBoardBeaches => openapi_gen::TerritoryKeyContext::GameStateBoardBeaches,
        GameStateBoardRetreated => openapi_gen::TerritoryKeyContext::GameStateBoardRetreated,
        GameStateStructures => openapi_gen::TerritoryKeyContext::GameStateStructures,
    }
}

fn territory_key_context_from_openapi(ctx: openapi_gen::TerritoryKeyContext) -> TerritoryKeyContext {
    use TerritoryKeyContext::*;
    use openapi_gen::TerritoryKeyContext as W;
    match ctx {
        W::UnitSetup => UnitSetup,
        W::StructureSetup => StructureSetup,
        W::UnitStackPlacements => UnitStackPlacements,
        W::StructureMobilizationPlacements => StructureMobilizationPlacements,
        W::TurnHistoryControl => TurnHistoryControl,
        W::TurnHistoryAttackSources => TurnHistoryAttackSources,
        W::GameStateControl => GameStateControl,
        W::GameStateBoardDefault => GameStateBoardDefault,
        W::GameStateBoardAirspace => GameStateBoardAirspace,
        W::GameStateBoardBeaches => GameStateBoardBeaches,
        W::GameStateBoardRetreated => GameStateBoardRetreated,
        W::GameStateStructures => GameStateStructures,
    }
}

fn needs_continuation_to_openapi(err: NeedsContinuation) -> openapi_gen::NeedsContinuation {
    match err {
        NeedsContinuation::Incomplete(territory) => {
            openapi_gen::NeedsContinuation::NeedsContinuationIncomplete(openapi_gen::NeedsContinuationIncomplete { territory: territory.get() })
        }
        NeedsContinuation::AircraftLanding { unit, destination, remaining } => {
            openapi_gen::NeedsContinuation::NeedsContinuationAircraftLanding(openapi_gen::NeedsContinuationAircraftLanding {
                unit: unit.get(),
                destination: destination.get(),
                remaining,
            })
        }
        NeedsContinuation::HostileUnload => openapi_gen::NeedsContinuation::NeedsContinuationHostileUnload(openapi_gen::NeedsContinuationHostileUnload {}),
    }
}

fn needs_continuation_from_openapi(err: openapi_gen::NeedsContinuation) -> NeedsContinuation {
    match err {
        openapi_gen::NeedsContinuation::NeedsContinuationIncomplete(inner) => NeedsContinuation::Incomplete(TerritoryId::from(inner.territory)),
        openapi_gen::NeedsContinuation::NeedsContinuationAircraftLanding(inner) => NeedsContinuation::AircraftLanding {
            unit: UnitId::from(inner.unit),
            destination: TerritoryId::from(inner.destination),
            remaining: inner.remaining,
        },
        openapi_gen::NeedsContinuation::NeedsContinuationHostileUnload(_) => NeedsContinuation::HostileUnload,
    }
}

fn needs_companion_to_openapi(err: NeedsCompanion) -> openapi_gen::NeedsCompanion {
    match err {
        NeedsCompanion::TransportUnloadForBombard { sea, arriving, cap } => {
            openapi_gen::NeedsCompanion::NeedsCompanionTransportUnloadForBombard(openapi_gen::NeedsCompanionTransportUnloadForBombard {
                sea: sea.get(),
                arriving,
                cap,
            })
        }
        NeedsCompanion::LoneTransportDisengagingSub { sea } => {
            openapi_gen::NeedsCompanion::NeedsCompanionLoneTransportDisengagingSub(openapi_gen::NeedsCompanionLoneTransportDisengagingSub { sea: sea.get() })
        }
        NeedsCompanion::EscortWithoutBomber { destination } => {
            openapi_gen::NeedsCompanion::NeedsCompanionEscortWithoutBomber(openapi_gen::NeedsCompanionEscortWithoutBomber {
                destination: destination.get(),
            })
        }
    }
}

fn needs_companion_from_openapi(err: openapi_gen::NeedsCompanion) -> NeedsCompanion {
    match err {
        openapi_gen::NeedsCompanion::NeedsCompanionTransportUnloadForBombard(inner) => NeedsCompanion::TransportUnloadForBombard {
            sea: TerritoryId::from(inner.sea),
            arriving: inner.arriving,
            cap: inner.cap,
        },
        openapi_gen::NeedsCompanion::NeedsCompanionLoneTransportDisengagingSub(inner) => NeedsCompanion::LoneTransportDisengagingSub {
            sea: TerritoryId::from(inner.sea),
        },
        openapi_gen::NeedsCompanion::NeedsCompanionEscortWithoutBomber(inner) => NeedsCompanion::EscortWithoutBomber {
            destination: TerritoryId::from(inner.destination),
        },
    }
}

pub(crate) fn movement_error_to_openapi(err: MovementError) -> openapi_gen::MovementError {
    match err {
        MovementError::DomainMismatch { unit, territory } => {
            openapi_gen::MovementError::MovementErrorDomainMismatch(openapi_gen::MovementErrorDomainMismatch {
                unit: unit.get(),
                territory: territory.get(),
            })
        }
        MovementError::InvalidPath => openapi_gen::MovementError::MovementErrorInvalidPath(openapi_gen::MovementErrorInvalidPath {}),
        MovementError::NotAdjacent { from, to } => openapi_gen::MovementError::MovementErrorNotAdjacent(openapi_gen::MovementErrorNotAdjacent {
            from: from.get(),
            to: to.get(),
        }),
        MovementError::CanalClosed { canal, from, to, blocker } => {
            openapi_gen::MovementError::MovementErrorCanalClosed(openapi_gen::MovementErrorCanalClosed {
                canal: canal,
                from: from.get(),
                to: to.get(),
                blocker: blocker.get(),
            })
        }
        MovementError::PassedHostileTerritory(territory) => {
            openapi_gen::MovementError::MovementErrorPassedHostileTerritory(openapi_gen::MovementErrorPassedHostileTerritory { territory: territory.get() })
        }
        MovementError::InvalidMovementDestination(territory) => {
            openapi_gen::MovementError::MovementErrorInvalidMovementDestination(openapi_gen::MovementErrorInvalidMovementDestination {
                territory: territory.get(),
            })
        }
        MovementError::InvalidDestinationLayer { layer } => {
            openapi_gen::MovementError::MovementErrorInvalidDestinationLayer(openapi_gen::MovementErrorInvalidDestinationLayer {
                layer: board_layer_to_openapi(layer),
            })
        }
        MovementError::ExceedsMovement { unit, hops, movement_limit } => {
            openapi_gen::MovementError::MovementErrorExceedsMovement(openapi_gen::MovementErrorExceedsMovement {
                unit: unit.get(),
                hops: hops,
                movement_limit: movement_limit,
            })
        }
        MovementError::ExceedsFuel { unit, need, have } => {
            openapi_gen::MovementError::MovementErrorInsufficientFuel(openapi_gen::MovementErrorInsufficientFuel {
                unit: unit.get(),
                need: need,
                have: have,
            })
        }
        MovementError::MissingFuelAbility(unit) => {
            openapi_gen::MovementError::MovementErrorMissingFuelAbility(openapi_gen::MovementErrorMissingFuelAbility { unit: unit.get() })
        }
        MovementError::NonGenericStack => openapi_gen::MovementError::MovementErrorNonGenericStack(openapi_gen::MovementErrorNonGenericStack {}),
        MovementError::AlreadyMoved { territory, unit } => openapi_gen::MovementError::MovementErrorAlreadyMoved(openapi_gen::MovementErrorAlreadyMoved {
            territory: territory.get(),
            unit: unit.get(),
        }),
        MovementError::StackOvercommitted { origin, unit, need, have } => {
            openapi_gen::MovementError::MovementErrorStackOvercommitted(openapi_gen::MovementErrorStackOvercommitted {
                origin: origin.get(),
                unit: unit.get(),
                need: need,
                have: have,
            })
        }
        MovementError::NotBombingTarget(territory) => {
            openapi_gen::MovementError::MovementErrorNotBombingTarget(openapi_gen::MovementErrorNotBombingTarget { territory: territory.get() })
        }
        MovementError::IneligibleForStructureAirspace(unit) => {
            openapi_gen::MovementError::MovementErrorIneligibleForStructureAirspace(openapi_gen::MovementErrorIneligibleForStructureAirspace {
                unit: unit.get(),
            })
        }
        MovementError::NoAircraftLandingReachable { unit, destination, remaining } => {
            openapi_gen::MovementError::MovementErrorNoAircraftLandingReachable(openapi_gen::MovementErrorNoAircraftLandingReachable {
                unit: unit.get(),
                destination: destination.get(),
                remaining: remaining,
            })
        }
        MovementError::InvalidAirLandingDestination(territory) => {
            openapi_gen::MovementError::MovementErrorInvalidAirLandingDestination(openapi_gen::MovementErrorInvalidAirLandingDestination {
                territory: territory.get(),
            })
        }
        MovementError::AirNotLanded { unit, territory } => openapi_gen::MovementError::MovementErrorAirNotLanded(openapi_gen::MovementErrorAirNotLanded {
            unit: unit.get(),
            territory: territory.get(),
        }),
        MovementError::NotStrandedOwner { unit } => {
            openapi_gen::MovementError::MovementErrorNotStrandedOwner(openapi_gen::MovementErrorNotStrandedOwner { unit: unit.get() })
        }
        MovementError::NoStrandedAircraft => openapi_gen::MovementError::MovementErrorNoStrandedAircraft(openapi_gen::MovementErrorNoStrandedAircraft {}),
        MovementError::NoMoveLoading { unit } => {
            openapi_gen::MovementError::MovementErrorNoMoveLoading(openapi_gen::MovementErrorNoMoveLoading { unit: unit.get() })
        }
        MovementError::NonCarrierUnit { unit } => {
            openapi_gen::MovementError::MovementErrorNonCarrierUnit(openapi_gen::MovementErrorNonCarrierUnit { unit: unit.get() })
        }
        MovementError::LoadInNonFriendlySea { territory } => {
            openapi_gen::MovementError::MovementErrorLoadInNonFriendlySea(openapi_gen::MovementErrorLoadInNonFriendlySea { territory: territory.get() })
        }
        MovementError::UnloadToNonHostileInCombat { territory } => {
            openapi_gen::MovementError::MovementErrorUnloadToNonHostileInCombat(openapi_gen::MovementErrorUnloadToNonHostileInCombat {
                territory: territory.get(),
            })
        }
        MovementError::UnloadToNonFriendlyInNoncombat { territory } => {
            openapi_gen::MovementError::MovementErrorUnloadToNonFriendlyInNoncombat(openapi_gen::MovementErrorUnloadToNonFriendlyInNoncombat {
                territory: territory.get(),
            })
        }
        MovementError::InvalidCargoComposition => {
            openapi_gen::MovementError::MovementErrorInvalidCargoComposition(openapi_gen::MovementErrorInvalidCargoComposition {})
        }
        MovementError::UnitAlreadyMoved { unit } => {
            openapi_gen::MovementError::MovementErrorUnitAlreadyMoved(openapi_gen::MovementErrorUnitAlreadyMoved { unit: unit.get() })
        }
        MovementError::EmptyCargo => openapi_gen::MovementError::MovementErrorEmptyCargo(openapi_gen::MovementErrorEmptyCargo {}),
        MovementError::CargoNotPresent { territory, unit } => {
            openapi_gen::MovementError::MovementErrorCargoNotPresent(openapi_gen::MovementErrorCargoNotPresent {
                territory: territory.get(),
                unit: unit.get(),
            })
        }
        MovementError::LandNotAdjacent { at, land } => openapi_gen::MovementError::MovementErrorLandNotAdjacent(openapi_gen::MovementErrorLandNotAdjacent {
            at: at.get(),
            land: land.get(),
        }),
        MovementError::NotLandTerritory { territory } => {
            openapi_gen::MovementError::MovementErrorNotLandTerritory(openapi_gen::MovementErrorNotLandTerritory { territory: territory.get() })
        }
        MovementError::ForeignCargo => openapi_gen::MovementError::MovementErrorForeignCargo(openapi_gen::MovementErrorForeignCargo {}),
        MovementError::ForeignCarrier => openapi_gen::MovementError::MovementErrorForeignCarrier(openapi_gen::MovementErrorForeignCarrier {}),
        MovementError::ForeignStack { unit } => {
            openapi_gen::MovementError::MovementErrorForeignStack(openapi_gen::MovementErrorForeignStack { unit: unit.get() })
        }
        MovementError::NotCarrierOwner => openapi_gen::MovementError::MovementErrorNotCarrierOwner(openapi_gen::MovementErrorNotCarrierOwner {}),
        MovementError::AllyCarrierSameTurnLoadUnload => {
            openapi_gen::MovementError::MovementErrorAllyCarrierSameTurnLoadUnload(openapi_gen::MovementErrorAllyCarrierSameTurnLoadUnload {})
        }
        MovementError::InvalidLoadPhase => openapi_gen::MovementError::MovementErrorInvalidLoadPhase(openapi_gen::MovementErrorInvalidLoadPhase {}),
        MovementError::InsufficientUnits { territory, unit, need, have } => {
            openapi_gen::MovementError::MovementErrorInsufficientUnits(openapi_gen::MovementErrorInsufficientUnits {
                territory: territory.get(),
                unit: unit.get(),
                need: need,
                have: have,
            })
        }
        MovementError::MultipleUnloadSteps => openapi_gen::MovementError::MovementErrorMultipleUnloadSteps(openapi_gen::MovementErrorMultipleUnloadSteps {}),
        MovementError::UnloadNotLast => openapi_gen::MovementError::MovementErrorUnloadNotLast(openapi_gen::MovementErrorUnloadNotLast {}),
        MovementError::NoCombatMovement { unit } => {
            openapi_gen::MovementError::MovementErrorNoCombatMovement(openapi_gen::MovementErrorNoCombatMovement { unit: unit.get() })
        }
        MovementError::ImpassableTerritory(territory) => {
            openapi_gen::MovementError::MovementErrorImpassableTerritory(openapi_gen::MovementErrorImpassableTerritory { territory: territory.get() })
        }
        MovementError::DisengageNoEnemies { territory } => {
            openapi_gen::MovementError::MovementErrorDisengageNoEnemies(openapi_gen::MovementErrorDisengageNoEnemies { territory: territory.get() })
        }
        MovementError::DisengageNotEligible { territory } => {
            openapi_gen::MovementError::MovementErrorDisengageNotEligible(openapi_gen::MovementErrorDisengageNotEligible { territory: territory.get() })
        }
        MovementError::DisengageNoAttackers { territory } => {
            openapi_gen::MovementError::MovementErrorDisengageNoAttackers(openapi_gen::MovementErrorDisengageNoAttackers { territory: territory.get() })
        }
        MovementError::NeedsContinuation(err) => openapi_gen::MovementError::MovementErrorNeedsContinuation(openapi_gen::MovementErrorNeedsContinuation {
            error: needs_continuation_to_openapi(err),
        }),
        MovementError::NeedsCompanion(err) => openapi_gen::MovementError::MovementErrorNeedsCompanion(openapi_gen::MovementErrorNeedsCompanion {
            error: needs_companion_to_openapi(err),
        }),
    }
}

fn movement_error_from_openapi(err: openapi_gen::MovementError) -> MovementError {
    match err {
        openapi_gen::MovementError::MovementErrorDomainMismatch(inner) => MovementError::DomainMismatch {
            unit: UnitId::from(inner.unit),
            territory: TerritoryId::from(inner.territory),
        },
        openapi_gen::MovementError::MovementErrorInvalidPath(_) => MovementError::InvalidPath,
        openapi_gen::MovementError::MovementErrorNotAdjacent(inner) => MovementError::NotAdjacent {
            from: TerritoryId::from(inner.from),
            to: TerritoryId::from(inner.to),
        },
        openapi_gen::MovementError::MovementErrorCanalClosed(inner) => MovementError::CanalClosed {
            canal: inner.canal,
            from: TerritoryId::from(inner.from),
            to: TerritoryId::from(inner.to),
            blocker: TerritoryId::from(inner.blocker),
        },
        openapi_gen::MovementError::MovementErrorPassedHostileTerritory(inner) => MovementError::PassedHostileTerritory(TerritoryId::from(inner.territory)),
        openapi_gen::MovementError::MovementErrorInvalidMovementDestination(inner) => {
            MovementError::InvalidMovementDestination(TerritoryId::from(inner.territory))
        }
        openapi_gen::MovementError::MovementErrorInvalidDestinationLayer(inner) => MovementError::InvalidDestinationLayer {
            layer: board_layer_from_openapi(&inner.layer),
        },
        openapi_gen::MovementError::MovementErrorExceedsMovement(inner) => MovementError::ExceedsMovement {
            unit: UnitId::from(inner.unit),
            hops: inner.hops,
            movement_limit: inner.movement_limit,
        },
        openapi_gen::MovementError::MovementErrorInsufficientFuel(inner) => MovementError::ExceedsFuel {
            unit: UnitId::from(inner.unit),
            need: inner.need,
            have: inner.have,
        },
        openapi_gen::MovementError::MovementErrorMissingFuelAbility(inner) => MovementError::MissingFuelAbility(UnitId::from(inner.unit)),
        openapi_gen::MovementError::MovementErrorNonGenericStack(_) => MovementError::NonGenericStack,
        openapi_gen::MovementError::MovementErrorAlreadyMoved(inner) => MovementError::AlreadyMoved {
            territory: TerritoryId::from(inner.territory),
            unit: UnitId::from(inner.unit),
        },
        openapi_gen::MovementError::MovementErrorStackOvercommitted(inner) => MovementError::StackOvercommitted {
            origin: TerritoryId::from(inner.origin),
            unit: UnitId::from(inner.unit),
            need: inner.need,
            have: inner.have,
        },
        openapi_gen::MovementError::MovementErrorNotBombingTarget(inner) => MovementError::NotBombingTarget(TerritoryId::from(inner.territory)),
        openapi_gen::MovementError::MovementErrorIneligibleForStructureAirspace(inner) => {
            MovementError::IneligibleForStructureAirspace(UnitId::from(inner.unit))
        }
        openapi_gen::MovementError::MovementErrorNoAircraftLandingReachable(inner) => MovementError::NoAircraftLandingReachable {
            unit: UnitId::from(inner.unit),
            destination: TerritoryId::from(inner.destination),
            remaining: inner.remaining,
        },
        openapi_gen::MovementError::MovementErrorInvalidAirLandingDestination(inner) => {
            MovementError::InvalidAirLandingDestination(TerritoryId::from(inner.territory))
        }
        openapi_gen::MovementError::MovementErrorAirNotLanded(inner) => MovementError::AirNotLanded {
            unit: UnitId::from(inner.unit),
            territory: TerritoryId::from(inner.territory),
        },
        openapi_gen::MovementError::MovementErrorNotStrandedOwner(inner) => MovementError::NotStrandedOwner {
            unit: UnitId::from(inner.unit),
        },
        openapi_gen::MovementError::MovementErrorNoStrandedAircraft(_) => MovementError::NoStrandedAircraft,
        openapi_gen::MovementError::MovementErrorNoMoveLoading(inner) => MovementError::NoMoveLoading {
            unit: UnitId::from(inner.unit),
        },
        openapi_gen::MovementError::MovementErrorNonCarrierUnit(inner) => MovementError::NonCarrierUnit {
            unit: UnitId::from(inner.unit),
        },
        openapi_gen::MovementError::MovementErrorLoadInNonFriendlySea(inner) => MovementError::LoadInNonFriendlySea {
            territory: TerritoryId::from(inner.territory),
        },
        openapi_gen::MovementError::MovementErrorUnloadToNonHostileInCombat(inner) => MovementError::UnloadToNonHostileInCombat {
            territory: TerritoryId::from(inner.territory),
        },
        openapi_gen::MovementError::MovementErrorUnloadToNonFriendlyInNoncombat(inner) => MovementError::UnloadToNonFriendlyInNoncombat {
            territory: TerritoryId::from(inner.territory),
        },
        openapi_gen::MovementError::MovementErrorInvalidCargoComposition(_) => MovementError::InvalidCargoComposition,
        openapi_gen::MovementError::MovementErrorUnitAlreadyMoved(inner) => MovementError::UnitAlreadyMoved {
            unit: UnitId::from(inner.unit),
        },
        openapi_gen::MovementError::MovementErrorEmptyCargo(_) => MovementError::EmptyCargo,
        openapi_gen::MovementError::MovementErrorCargoNotPresent(inner) => MovementError::CargoNotPresent {
            territory: TerritoryId::from(inner.territory),
            unit: UnitId::from(inner.unit),
        },
        openapi_gen::MovementError::MovementErrorLandNotAdjacent(inner) => MovementError::LandNotAdjacent {
            at: TerritoryId::from(inner.at),
            land: TerritoryId::from(inner.land),
        },
        openapi_gen::MovementError::MovementErrorNotLandTerritory(inner) => MovementError::NotLandTerritory {
            territory: TerritoryId::from(inner.territory),
        },
        openapi_gen::MovementError::MovementErrorForeignCargo(_) => MovementError::ForeignCargo,
        openapi_gen::MovementError::MovementErrorForeignCarrier(_) => MovementError::ForeignCarrier,
        openapi_gen::MovementError::MovementErrorForeignStack(inner) => MovementError::ForeignStack {
            unit: UnitId::from(inner.unit),
        },
        openapi_gen::MovementError::MovementErrorNotCarrierOwner(_) => MovementError::NotCarrierOwner,
        openapi_gen::MovementError::MovementErrorAllyCarrierSameTurnLoadUnload(_) => MovementError::AllyCarrierSameTurnLoadUnload,
        openapi_gen::MovementError::MovementErrorInvalidLoadPhase(_) => MovementError::InvalidLoadPhase,
        openapi_gen::MovementError::MovementErrorInsufficientUnits(inner) => MovementError::InsufficientUnits {
            territory: TerritoryId::from(inner.territory),
            unit: UnitId::from(inner.unit),
            need: inner.need,
            have: inner.have,
        },
        openapi_gen::MovementError::MovementErrorMultipleUnloadSteps(_) => MovementError::MultipleUnloadSteps,
        openapi_gen::MovementError::MovementErrorUnloadNotLast(_) => MovementError::UnloadNotLast,
        openapi_gen::MovementError::MovementErrorNoCombatMovement(inner) => MovementError::NoCombatMovement {
            unit: UnitId::from(inner.unit),
        },
        openapi_gen::MovementError::MovementErrorImpassableTerritory(inner) => MovementError::ImpassableTerritory(TerritoryId::from(inner.territory)),
        openapi_gen::MovementError::MovementErrorDisengageNoEnemies(inner) => MovementError::DisengageNoEnemies {
            territory: TerritoryId::from(inner.territory),
        },
        openapi_gen::MovementError::MovementErrorDisengageNotEligible(inner) => MovementError::DisengageNotEligible {
            territory: TerritoryId::from(inner.territory),
        },
        openapi_gen::MovementError::MovementErrorDisengageNoAttackers(inner) => MovementError::DisengageNoAttackers {
            territory: TerritoryId::from(inner.territory),
        },
        openapi_gen::MovementError::MovementErrorNeedsContinuation(inner) => MovementError::NeedsContinuation(needs_continuation_from_openapi(inner.error)),
        openapi_gen::MovementError::MovementErrorNeedsCompanion(inner) => MovementError::NeedsCompanion(needs_companion_from_openapi(inner.error)),
    }
}

fn combat_error_to_openapi(err: CombatError) -> openapi_gen::CombatError {
    match err {
        CombatError::BadCasualties => openapi_gen::CombatError::CombatErrorBadCasualties(openapi_gen::CombatErrorBadCasualties {}),
        CombatError::InvalidUnitMovement => openapi_gen::CombatError::CombatErrorInvalidUnitMovement(openapi_gen::CombatErrorInvalidUnitMovement {}),
        CombatError::NonActingPowerUnits => openapi_gen::CombatError::CombatErrorNonActingPowerUnits(openapi_gen::CombatErrorNonActingPowerUnits {}),
        CombatError::TransportBeforeWarship => openapi_gen::CombatError::CombatErrorTransportBeforeWarship(openapi_gen::CombatErrorTransportBeforeWarship {}),
        CombatError::NoActiveBattle => openapi_gen::CombatError::CombatErrorNoActiveBattle(openapi_gen::CombatErrorNoActiveBattle {}),
        CombatError::NoDefenderActor => openapi_gen::CombatError::CombatErrorNoDefenderActor(openapi_gen::CombatErrorNoDefenderActor {}),
        CombatError::InvalidSubmerge => openapi_gen::CombatError::CombatErrorInvalidSubmerge(openapi_gen::CombatErrorInvalidSubmerge {}),
        CombatError::InvalidRetreat(territory) => {
            openapi_gen::CombatError::CombatErrorInvalidRetreat(openapi_gen::CombatErrorInvalidRetreat { territory: territory.get() })
        }
        CombatError::LandSeaUnitsRequireRetreatDestination => {
            openapi_gen::CombatError::CombatErrorLandSeaUnitsRequireRetreatDestination(openapi_gen::CombatErrorLandSeaUnitsRequireRetreatDestination {})
        }
        CombatError::NoUnitsToRetreat(None) => openapi_gen::CombatError::CombatErrorNoUnitsToRetreatInPlace(openapi_gen::CombatErrorNoUnitsToRetreatInPlace {}),
        CombatError::NoUnitsToRetreat(Some(territory)) => {
            openapi_gen::CombatError::CombatErrorNoUnitsToRetreatTo(openapi_gen::CombatErrorNoUnitsToRetreatTo { territory: territory.get() })
        }
        CombatError::NotContested(territory) => {
            openapi_gen::CombatError::CombatErrorNotContested(openapi_gen::CombatErrorNotContested { territory: territory.get() })
        }
        CombatError::MustResolveFirst { territory, kind, required } => {
            openapi_gen::CombatError::CombatErrorMustResolveFirst(openapi_gen::CombatErrorMustResolveFirst {
                territory: territory.get(),
                battle_kind: battle_kind_to_openapi(kind),
                required: battle_kind_to_openapi(required),
            })
        }
        CombatError::InvalidBombingTarget(territory) => {
            openapi_gen::CombatError::CombatErrorInvalidBombingTarget(openapi_gen::CombatErrorInvalidBombingTarget { territory: territory.get() })
        }
        CombatError::InvalidBombardmentSelection => {
            openapi_gen::CombatError::CombatErrorInvalidBombardmentSelection(openapi_gen::CombatErrorInvalidBombardmentSelection {})
        }
        CombatError::BombardOverCap { sea, land, selected, cap } => {
            openapi_gen::CombatError::CombatErrorBombardOverCap(openapi_gen::CombatErrorBombardOverCap {
                sea: sea.get(),
                land: land.get(),
                selected: selected,
                cap: cap,
            })
        }
        CombatError::BombardBelowMinArrived { sea, land, selected, min } => {
            openapi_gen::CombatError::CombatErrorBombardBelowMinArrived(openapi_gen::CombatErrorBombardBelowMinArrived {
                sea: sea.get(),
                land: land.get(),
                selected: selected,
                min: min,
            })
        }
    }
}

fn combat_error_from_openapi(err: openapi_gen::CombatError) -> CombatError {
    match err {
        openapi_gen::CombatError::CombatErrorBadCasualties(_) => CombatError::BadCasualties,
        openapi_gen::CombatError::CombatErrorInvalidUnitMovement(_) => CombatError::InvalidUnitMovement,
        openapi_gen::CombatError::CombatErrorNonActingPowerUnits(_) => CombatError::NonActingPowerUnits,
        openapi_gen::CombatError::CombatErrorTransportBeforeWarship(_) => CombatError::TransportBeforeWarship,
        openapi_gen::CombatError::CombatErrorNoActiveBattle(_) => CombatError::NoActiveBattle,
        openapi_gen::CombatError::CombatErrorNoDefenderActor(_) => CombatError::NoDefenderActor,
        openapi_gen::CombatError::CombatErrorInvalidSubmerge(_) => CombatError::InvalidSubmerge,
        openapi_gen::CombatError::CombatErrorInvalidRetreat(inner) => CombatError::InvalidRetreat(TerritoryId::from(inner.territory)),
        openapi_gen::CombatError::CombatErrorLandSeaUnitsRequireRetreatDestination(_) => CombatError::LandSeaUnitsRequireRetreatDestination,
        openapi_gen::CombatError::CombatErrorNoUnitsToRetreatInPlace(_) => CombatError::NoUnitsToRetreat(None),
        openapi_gen::CombatError::CombatErrorNoUnitsToRetreatTo(inner) => CombatError::NoUnitsToRetreat(Some(TerritoryId::from(inner.territory))),
        openapi_gen::CombatError::CombatErrorNotContested(inner) => CombatError::NotContested(TerritoryId::from(inner.territory)),
        openapi_gen::CombatError::CombatErrorMustResolveFirst(inner) => CombatError::MustResolveFirst {
            territory: TerritoryId::from(inner.territory),
            kind: battle_kind_from_openapi(inner.battle_kind),
            required: battle_kind_from_openapi(inner.required),
        },
        openapi_gen::CombatError::CombatErrorInvalidBombingTarget(inner) => CombatError::InvalidBombingTarget(TerritoryId::from(inner.territory)),
        openapi_gen::CombatError::CombatErrorInvalidBombardmentSelection(_) => CombatError::InvalidBombardmentSelection,
        openapi_gen::CombatError::CombatErrorBombardOverCap(inner) => CombatError::BombardOverCap {
            sea: TerritoryId::from(inner.sea),
            land: TerritoryId::from(inner.land),
            selected: inner.selected,
            cap: inner.cap,
        },
        openapi_gen::CombatError::CombatErrorBombardBelowMinArrived(inner) => CombatError::BombardBelowMinArrived {
            sea: TerritoryId::from(inner.sea),
            land: TerritoryId::from(inner.land),
            selected: inner.selected,
            min: inner.min,
        },
    }
}

fn purchase_error_to_openapi(err: PurchaseError) -> openapi_gen::PurchaseError {
    match err {
        PurchaseError::CostOverflow => openapi_gen::PurchaseError::PurchaseErrorCostOverflow(openapi_gen::PurchaseErrorCostOverflow {}),
        PurchaseError::InsufficientIpc { need, have } => {
            openapi_gen::PurchaseError::PurchaseErrorInsufficientIpc(openapi_gen::PurchaseErrorInsufficientIpc { need: need, have: have })
        }
        PurchaseError::ForeignPlacement => openapi_gen::PurchaseError::PurchaseErrorForeignPlacement(openapi_gen::PurchaseErrorForeignPlacement {}),
        PurchaseError::NonEmptyCargo => openapi_gen::PurchaseError::PurchaseErrorNonEmptyCargo(openapi_gen::PurchaseErrorNonEmptyCargo {}),
        PurchaseError::InvalidStructureRepair { territory, structure, reason } => {
            openapi_gen::PurchaseError::PurchaseErrorInvalidStructureRepair(openapi_gen::PurchaseErrorInvalidStructureRepair {
                territory: territory.get(),
                structure: structure.get(),
                reason: structure_repair_reason_to_openapi(reason),
            })
        }
        PurchaseError::ExceedsDeployCapacity { count, cap } => {
            openapi_gen::PurchaseError::PurchaseErrorExceedsDeployCapacity(openapi_gen::PurchaseErrorExceedsDeployCapacity { count: count, cap: cap })
        }
        PurchaseError::ExceedsSeaDeployCapacity { count, cap } => {
            openapi_gen::PurchaseError::PurchaseErrorExceedsSeaDeployCapacity(openapi_gen::PurchaseErrorExceedsSeaDeployCapacity { count: count, cap: cap })
        }
        PurchaseError::UnitCountOverflow => openapi_gen::PurchaseError::PurchaseErrorUnitCountOverflow(openapi_gen::PurchaseErrorUnitCountOverflow {}),
    }
}

fn purchase_error_from_openapi(err: openapi_gen::PurchaseError) -> PurchaseError {
    match err {
        openapi_gen::PurchaseError::PurchaseErrorCostOverflow(_) => PurchaseError::CostOverflow,
        openapi_gen::PurchaseError::PurchaseErrorInsufficientIpc(inner) => PurchaseError::InsufficientIpc {
            need: inner.need,
            have: inner.have,
        },
        openapi_gen::PurchaseError::PurchaseErrorForeignPlacement(_) => PurchaseError::ForeignPlacement,
        openapi_gen::PurchaseError::PurchaseErrorNonEmptyCargo(_) => PurchaseError::NonEmptyCargo,
        openapi_gen::PurchaseError::PurchaseErrorInvalidStructureRepair(inner) => PurchaseError::InvalidStructureRepair {
            territory: TerritoryId::from(inner.territory),
            structure: StructureId::from(inner.structure),
            reason: structure_repair_reason_from_openapi(inner.reason),
        },
        openapi_gen::PurchaseError::PurchaseErrorExceedsDeployCapacity(inner) => PurchaseError::ExceedsDeployCapacity {
            count: inner.count,
            cap: inner.cap,
        },
        openapi_gen::PurchaseError::PurchaseErrorExceedsSeaDeployCapacity(inner) => PurchaseError::ExceedsSeaDeployCapacity {
            count: inner.count,
            cap: inner.cap,
        },
        openapi_gen::PurchaseError::PurchaseErrorUnitCountOverflow(_) => PurchaseError::UnitCountOverflow,
    }
}

fn research_error_to_openapi(err: ResearchError) -> openapi_gen::ResearchError {
    match err {
        ResearchError::CostOverflow => openapi_gen::ResearchError::ResearchErrorCostOverflow(openapi_gen::ResearchErrorCostOverflow {}),
        ResearchError::InsufficientIpc { need, have } => {
            openapi_gen::ResearchError::ResearchErrorInsufficientIpc(openapi_gen::ResearchErrorInsufficientIpc { need, have })
        }
        ResearchError::InvalidChart { chart, n_charts } => {
            openapi_gen::ResearchError::ResearchErrorInvalidChart(openapi_gen::ResearchErrorInvalidChart { chart, n_charts })
        }
    }
}

fn research_error_from_openapi(err: openapi_gen::ResearchError) -> ResearchError {
    match err {
        openapi_gen::ResearchError::ResearchErrorCostOverflow(_) => ResearchError::CostOverflow,
        openapi_gen::ResearchError::ResearchErrorInsufficientIpc(inner) => ResearchError::InsufficientIpc {
            need: inner.need,
            have: inner.have,
        },
        openapi_gen::ResearchError::ResearchErrorInvalidChart(inner) => ResearchError::InvalidChart {
            chart: inner.chart,
            n_charts: inner.n_charts,
        },
    }
}

fn mobilization_error_to_openapi(err: MobilizationError) -> openapi_gen::MobilizationError {
    match err {
        MobilizationError::NoMobilizeStructure(territory) => {
            openapi_gen::MobilizationError::MobilizationErrorNoMobilizeStructure(openapi_gen::MobilizationErrorNoMobilizeStructure {
                territory: territory.get(),
            })
        }
        MobilizationError::ExceedsMobilizeCapacity { territory, count, cap } => {
            openapi_gen::MobilizationError::MobilizationErrorExceedsMobilizeCapacity(openapi_gen::MobilizationErrorExceedsMobilizeCapacity {
                territory: territory.get(),
                count: count,
                cap: cap,
            })
        }
        MobilizationError::InvalidMobilizeDestination { factory, destination } => {
            openapi_gen::MobilizationError::MobilizationErrorInvalidMobilizeDestination(openapi_gen::MobilizationErrorInvalidMobilizeDestination {
                factory: factory.get(),
                destination: destination.get(),
            })
        }
        MobilizationError::PurchaseMismatch => {
            openapi_gen::MobilizationError::MobilizationErrorPurchaseMismatch(openapi_gen::MobilizationErrorPurchaseMismatch {})
        }
        MobilizationError::StructurePurchaseMismatch => {
            openapi_gen::MobilizationError::MobilizationErrorStructurePurchaseMismatch(openapi_gen::MobilizationErrorStructurePurchaseMismatch {})
        }
        MobilizationError::InvalidStructurePlacement { territory, reason } => {
            openapi_gen::MobilizationError::MobilizationErrorInvalidStructurePlacement(openapi_gen::MobilizationErrorInvalidStructurePlacement {
                territory: territory.get(),
                reason: reason,
            })
        }
        MobilizationError::UnownedPlacement(territory) => {
            openapi_gen::MobilizationError::MobilizationErrorUnownedPlacement(openapi_gen::MobilizationErrorUnownedPlacement { territory: territory.get() })
        }
        MobilizationError::NotControlledSinceTurnStart(territory) => {
            openapi_gen::MobilizationError::MobilizationErrorNotControlledSinceTurnStart(openapi_gen::MobilizationErrorNotControlledSinceTurnStart {
                territory: territory.get(),
            })
        }
        MobilizationError::DomainMismatch { unit, territory } => {
            openapi_gen::MobilizationError::MobilizationErrorDomainMismatch(openapi_gen::MobilizationErrorDomainMismatch {
                unit: unit.get(),
                territory: territory.get(),
            })
        }
        MobilizationError::NoSeaLanding { territory, unit } => {
            openapi_gen::MobilizationError::MobilizationErrorNoSeaLanding(openapi_gen::MobilizationErrorNoSeaLanding {
                territory: territory.get(),
                unit: unit.get(),
            })
        }
        MobilizationError::UnitCountOverflow => {
            openapi_gen::MobilizationError::MobilizationErrorUnitCountOverflow(openapi_gen::MobilizationErrorUnitCountOverflow {})
        }
    }
}

fn mobilization_error_from_openapi(err: openapi_gen::MobilizationError) -> MobilizationError {
    match err {
        openapi_gen::MobilizationError::MobilizationErrorNoMobilizeStructure(inner) => {
            MobilizationError::NoMobilizeStructure(TerritoryId::from(inner.territory))
        }
        openapi_gen::MobilizationError::MobilizationErrorExceedsMobilizeCapacity(inner) => MobilizationError::ExceedsMobilizeCapacity {
            territory: TerritoryId::from(inner.territory),
            count: inner.count,
            cap: inner.cap,
        },
        openapi_gen::MobilizationError::MobilizationErrorInvalidMobilizeDestination(inner) => MobilizationError::InvalidMobilizeDestination {
            factory: TerritoryId::from(inner.factory),
            destination: TerritoryId::from(inner.destination),
        },
        openapi_gen::MobilizationError::MobilizationErrorPurchaseMismatch(_) => MobilizationError::PurchaseMismatch,
        openapi_gen::MobilizationError::MobilizationErrorStructurePurchaseMismatch(_) => MobilizationError::StructurePurchaseMismatch,
        openapi_gen::MobilizationError::MobilizationErrorInvalidStructurePlacement(inner) => MobilizationError::InvalidStructurePlacement {
            territory: TerritoryId::from(inner.territory),
            reason: inner.reason,
        },
        openapi_gen::MobilizationError::MobilizationErrorUnownedPlacement(inner) => MobilizationError::UnownedPlacement(TerritoryId::from(inner.territory)),
        openapi_gen::MobilizationError::MobilizationErrorNotControlledSinceTurnStart(inner) => {
            MobilizationError::NotControlledSinceTurnStart(TerritoryId::from(inner.territory))
        }
        openapi_gen::MobilizationError::MobilizationErrorDomainMismatch(inner) => MobilizationError::DomainMismatch {
            unit: UnitId::from(inner.unit),
            territory: TerritoryId::from(inner.territory),
        },
        openapi_gen::MobilizationError::MobilizationErrorNoSeaLanding(inner) => MobilizationError::NoSeaLanding {
            territory: TerritoryId::from(inner.territory),
            unit: UnitId::from(inner.unit),
        },
        openapi_gen::MobilizationError::MobilizationErrorUnitCountOverflow(_) => MobilizationError::UnitCountOverflow,
    }
}

fn convert_error_to_openapi(err: ConvertError) -> openapi_gen::ConvertError {
    match err {
        ConvertError::UnknownPower(power) => openapi_gen::ConvertError::ConvertErrorUnknownPower(openapi_gen::ConvertErrorUnknownPower { power: power.get() }),
        ConvertError::UnknownUnit(unit) => openapi_gen::ConvertError::ConvertErrorUnknownUnit(openapi_gen::ConvertErrorUnknownUnit { unit: unit.get() }),
        ConvertError::UnknownTerritory(territory) => {
            openapi_gen::ConvertError::ConvertErrorUnknownTerritory(openapi_gen::ConvertErrorUnknownTerritory { territory: territory.get() })
        }
        ConvertError::UnknownStructure(structure) => {
            openapi_gen::ConvertError::ConvertErrorUnknownStructure(openapi_gen::ConvertErrorUnknownStructure { structure: structure.get() })
        }
        ConvertError::InvalidStructureRepairKey(key) => {
            openapi_gen::ConvertError::ConvertErrorInvalidStructureRepairKey(openapi_gen::ConvertErrorInvalidStructureRepairKey { key: key })
        }
        ConvertError::EmptyMovementPath => openapi_gen::ConvertError::ConvertErrorEmptyMovementPath(openapi_gen::ConvertErrorEmptyMovementPath {}),
        ConvertError::MovementPathTooLong => openapi_gen::ConvertError::ConvertErrorMovementPathTooLong(openapi_gen::ConvertErrorMovementPathTooLong {}),
        ConvertError::InvalidTerritoryKey { key, context } => {
            openapi_gen::ConvertError::ConvertErrorInvalidTerritoryKey(openapi_gen::ConvertErrorInvalidTerritoryKey {
                key: key,
                context: territory_key_context_to_openapi(context),
            })
        }
        ConvertError::NonCarrierLoadUnload { unit } => {
            openapi_gen::ConvertError::ConvertErrorNonCarrierLoadUnload(openapi_gen::ConvertErrorNonCarrierLoadUnload { unit: unit.get() })
        }
        ConvertError::InvalidWire(message) => openapi_gen::ConvertError::ConvertErrorInvalidWire(openapi_gen::ConvertErrorInvalidWire { message: message }),
    }
}

fn convert_error_from_openapi(err: openapi_gen::ConvertError) -> ConvertError {
    match err {
        openapi_gen::ConvertError::ConvertErrorUnknownPower(inner) => ConvertError::UnknownPower(PowerId::from(inner.power)),
        openapi_gen::ConvertError::ConvertErrorUnknownUnit(inner) => ConvertError::UnknownUnit(UnitId::from(inner.unit)),
        openapi_gen::ConvertError::ConvertErrorUnknownTerritory(inner) => ConvertError::UnknownTerritory(TerritoryId::from(inner.territory)),
        openapi_gen::ConvertError::ConvertErrorUnknownStructure(inner) => ConvertError::UnknownStructure(StructureId::from(inner.structure)),
        openapi_gen::ConvertError::ConvertErrorInvalidStructureRepairKey(inner) => ConvertError::InvalidStructureRepairKey(inner.key),
        openapi_gen::ConvertError::ConvertErrorEmptyMovementPath(_) => ConvertError::EmptyMovementPath,
        openapi_gen::ConvertError::ConvertErrorMovementPathTooLong(_) => ConvertError::MovementPathTooLong,
        openapi_gen::ConvertError::ConvertErrorInvalidTerritoryKey(inner) => ConvertError::InvalidTerritoryKey {
            key: inner.key,
            context: territory_key_context_from_openapi(inner.context),
        },
        openapi_gen::ConvertError::ConvertErrorNonCarrierLoadUnload(inner) => ConvertError::NonCarrierLoadUnload {
            unit: UnitId::from(inner.unit),
        },
        openapi_gen::ConvertError::ConvertErrorInvalidWire(inner) => ConvertError::InvalidWire(inner.message),
    }
}

pub fn next_phase_error_to_openapi(err: NextPhaseError) -> openapi_gen::NextPhaseError {
    match err {
        NextPhaseError::WrongPhase { expected } => openapi_gen::NextPhaseError::NextPhaseErrorWrongPhase(openapi_gen::NextPhaseErrorWrongPhase {
            expected: turn_phase_to_openapi(expected),
        }),
        NextPhaseError::MovementError(err) => openapi_gen::NextPhaseError::NextPhaseErrorMovement(openapi_gen::NextPhaseErrorMovement {
            error: movement_error_to_openapi(err),
        }),
        NextPhaseError::Mobilization(err) => openapi_gen::NextPhaseError::NextPhaseErrorMobilization(openapi_gen::NextPhaseErrorMobilization {
            error: mobilization_error_to_openapi(err),
        }),
        NextPhaseError::Purchase(err) => openapi_gen::NextPhaseError::NextPhaseErrorPurchase(openapi_gen::NextPhaseErrorPurchase {
            error: purchase_error_to_openapi(err),
        }),
        NextPhaseError::Research(err) => openapi_gen::NextPhaseError::NextPhaseErrorResearch(openapi_gen::NextPhaseErrorResearch {
            error: research_error_to_openapi(err),
        }),
        NextPhaseError::Combat(err) => openapi_gen::NextPhaseError::NextPhaseErrorCombat(openapi_gen::NextPhaseErrorCombat {
            error: combat_error_to_openapi(err),
        }),
        NextPhaseError::Convert(err) => openapi_gen::NextPhaseError::NextPhaseErrorConvert(openapi_gen::NextPhaseErrorConvert {
            error: convert_error_to_openapi(err),
        }),
        NextPhaseError::InvalidWire(message) => openapi_gen::NextPhaseError::NextPhaseErrorInvalidWire(openapi_gen::NextPhaseErrorInvalidWire { message }),
        NextPhaseError::GameOver { victor } => {
            openapi_gen::NextPhaseError::NextPhaseErrorGameOver(openapi_gen::NextPhaseErrorGameOver { victor: victor.get() })
        }
    }
}

pub fn next_phase_error_from_openapi(err: openapi_gen::NextPhaseError) -> NextPhaseError {
    match err {
        openapi_gen::NextPhaseError::NextPhaseErrorWrongPhase(inner) => NextPhaseError::WrongPhase {
            expected: turn_phase_from_openapi(inner.expected),
        },
        openapi_gen::NextPhaseError::NextPhaseErrorMovement(inner) => NextPhaseError::MovementError(movement_error_from_openapi(inner.error)),
        openapi_gen::NextPhaseError::NextPhaseErrorMobilization(inner) => NextPhaseError::Mobilization(mobilization_error_from_openapi(inner.error)),
        openapi_gen::NextPhaseError::NextPhaseErrorPurchase(inner) => NextPhaseError::Purchase(purchase_error_from_openapi(inner.error)),
        openapi_gen::NextPhaseError::NextPhaseErrorResearch(inner) => NextPhaseError::Research(research_error_from_openapi(inner.error)),
        openapi_gen::NextPhaseError::NextPhaseErrorCombat(inner) => NextPhaseError::Combat(combat_error_from_openapi(inner.error)),
        openapi_gen::NextPhaseError::NextPhaseErrorConvert(inner) => NextPhaseError::Convert(convert_error_from_openapi(inner.error)),
        openapi_gen::NextPhaseError::NextPhaseErrorInvalidWire(inner) => NextPhaseError::InvalidWire(inner.message),
        openapi_gen::NextPhaseError::NextPhaseErrorGameOver(inner) => NextPhaseError::GameOver {
            victor: AllianceId::from(inner.victor),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{next_phase_error_from_openapi, next_phase_error_to_openapi};
    use crate::action::error::NextPhaseError;
    use crate::action::movement::{MovementError, NeedsCompanion, NeedsContinuation};
    use crate::domain::catalog::{AllianceId, TerritoryId, UnitId};
    use crate::domain::combat::CombatError;

    #[test]
    fn next_phase_error_round_trips_movement_and_game_over() {
        let err = NextPhaseError::MovementError(MovementError::NotAdjacent {
            from: TerritoryId::new(1),
            to: TerritoryId::new(2),
        });
        let wire = next_phase_error_to_openapi(err.clone());
        assert_eq!(next_phase_error_from_openapi(wire), err);

        let over = NextPhaseError::GameOver { victor: AllianceId::new(0) };
        let wire = next_phase_error_to_openapi(over.clone());
        assert_eq!(next_phase_error_from_openapi(wire), over);
    }

    #[test]
    fn next_phase_error_round_trips_nested_movement_grades() {
        let continuation = NextPhaseError::MovementError(MovementError::NeedsContinuation(NeedsContinuation::AircraftLanding {
            unit: UnitId::new(0),
            destination: TerritoryId::new(3),
            remaining: 2,
        }));
        let wire = next_phase_error_to_openapi(continuation.clone());
        assert_eq!(next_phase_error_from_openapi(wire), continuation);

        let companion = NextPhaseError::MovementError(MovementError::NeedsCompanion(NeedsCompanion::EscortWithoutBomber {
            destination: TerritoryId::new(4),
        }));
        let wire = next_phase_error_to_openapi(companion.clone());
        assert_eq!(next_phase_error_from_openapi(wire), companion);

        let incomplete = NextPhaseError::MovementError(MovementError::NeedsContinuation(NeedsContinuation::Incomplete(TerritoryId::new(5))));
        let wire = next_phase_error_to_openapi(incomplete.clone());
        assert_eq!(next_phase_error_from_openapi(wire), incomplete);
    }

    #[test]
    fn next_phase_error_round_trips_no_units_to_retreat() {
        let air = NextPhaseError::Combat(CombatError::NoUnitsToRetreat(None));
        let wire = next_phase_error_to_openapi(air.clone());
        assert_eq!(next_phase_error_from_openapi(wire), air);

        let land = NextPhaseError::Combat(CombatError::NoUnitsToRetreat(Some(TerritoryId::new(9))));
        let wire = next_phase_error_to_openapi(land.clone());
        assert_eq!(next_phase_error_from_openapi(wire), land);
    }
}
