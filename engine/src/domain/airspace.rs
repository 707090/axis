use super::catalog::UnitDef;
use crate::domain::api::openapi_gen::UnitAbilityTag;

/// Units that may enter structure airspace via attacker strategic bombing moves.
pub fn can_enter_structure_airspace(unit: UnitDef<'_>) -> bool {
    unit.has_ability(UnitAbilityTag::StrategicBomber)
    // future: || unit.has_ability(UnitAbilityTag::Escort)
}
