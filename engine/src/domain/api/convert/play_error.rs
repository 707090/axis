//! Play-action rules errors ↔ OpenAPI wire types.

use crate::action::error::NextPhaseError;
use crate::domain::api::openapi_gen;
use crate::domain::catalog::AllianceId;

pub fn next_phase_error_to_openapi(err: NextPhaseError) -> openapi_gen::NextPhaseError {
    match err {
        NextPhaseError::WrongPhase { expected } => {
            openapi_gen::NextPhaseError::NextPhaseErrorWrongPhase(openapi_gen::NextPhaseErrorWrongPhase { expected: expected.into() })
        }
        NextPhaseError::MovementError(err) => openapi_gen::NextPhaseError::NextPhaseErrorMovement(openapi_gen::NextPhaseErrorMovement { error: err.into() }),
        NextPhaseError::Mobilization(err) => {
            openapi_gen::NextPhaseError::NextPhaseErrorMobilization(openapi_gen::NextPhaseErrorMobilization { error: err.into() })
        }
        NextPhaseError::Purchase(err) => openapi_gen::NextPhaseError::NextPhaseErrorPurchase(openapi_gen::NextPhaseErrorPurchase { error: err.into() }),
        NextPhaseError::Research(err) => openapi_gen::NextPhaseError::NextPhaseErrorResearch(openapi_gen::NextPhaseErrorResearch { error: err.into() }),
        NextPhaseError::Combat(err) => openapi_gen::NextPhaseError::NextPhaseErrorCombat(openapi_gen::NextPhaseErrorCombat { error: err.into() }),
        NextPhaseError::Convert(err) => openapi_gen::NextPhaseError::NextPhaseErrorConvert(openapi_gen::NextPhaseErrorConvert { error: err.into() }),
        NextPhaseError::InvalidWire(message) => openapi_gen::NextPhaseError::NextPhaseErrorInvalidWire(openapi_gen::NextPhaseErrorInvalidWire { message }),
        NextPhaseError::GameOver { victor } => {
            openapi_gen::NextPhaseError::NextPhaseErrorGameOver(openapi_gen::NextPhaseErrorGameOver { victor: victor.get() })
        }
    }
}

pub fn next_phase_error_from_openapi(err: openapi_gen::NextPhaseError) -> NextPhaseError {
    match err {
        openapi_gen::NextPhaseError::NextPhaseErrorWrongPhase(inner) => NextPhaseError::WrongPhase {
            expected: inner.expected.into(),
        },
        openapi_gen::NextPhaseError::NextPhaseErrorMovement(inner) => NextPhaseError::MovementError(inner.error.into()),
        openapi_gen::NextPhaseError::NextPhaseErrorMobilization(inner) => NextPhaseError::Mobilization(inner.error.into()),
        openapi_gen::NextPhaseError::NextPhaseErrorPurchase(inner) => NextPhaseError::Purchase(inner.error.into()),
        openapi_gen::NextPhaseError::NextPhaseErrorResearch(inner) => NextPhaseError::Research(inner.error.into()),
        openapi_gen::NextPhaseError::NextPhaseErrorCombat(inner) => NextPhaseError::Combat(inner.error.into()),
        openapi_gen::NextPhaseError::NextPhaseErrorConvert(inner) => NextPhaseError::Convert(inner.error.into()),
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
