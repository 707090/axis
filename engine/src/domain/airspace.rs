use super::catalog::UnitDef;
use crate::domain::api::openapi_gen::{UnitAbilityTag, UnitDomain};

/// Units that may enter structure airspace via attacker strategic bombing moves.
pub fn can_enter_structure_airspace(unit: UnitDef<'_>) -> bool {
    unit.has_ability(UnitAbilityTag::StrategicBomber)
    // future: || unit.has_ability(UnitAbilityTag::Escort)
}

/// Whether AAA in structure airspace can target attacking air (ability-only, no domain check).
pub fn is_airspace_aaa_target(unit: UnitDef<'_>) -> bool {
    unit.has_ability(UnitAbilityTag::StrategicBomber) || unit.domain == UnitDomain::Air
}
