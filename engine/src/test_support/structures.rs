use crate::domain::api::openapi_gen::Structure;
use crate::domain::api::openapi_gen::{
    StructureAbility, StructureAbilityBombingTarget, StructureAbilityBombingTargetAbility, StructureAbilityMobilize, StructureAbilityMobilizeAbility,
    StructureCap,
};

/// 1942 Second Edition industrial complex for test catalogs.
pub fn industrial_complex() -> Structure {
    Structure::new(
        "Industrial Complex",
        15,
        [
            StructureAbility::StructureAbilityMobilize(StructureAbilityMobilize {
                ability: StructureAbilityMobilizeAbility::Mobilize,
                cap: StructureCap::TerritoryIpc,
            }),
            StructureAbility::StructureAbilityBombingTarget(StructureAbilityBombingTarget {
                ability: StructureAbilityBombingTargetAbility::BombingTarget,
                max_damage: StructureCap::DoubleTerritoryIpc,
            }),
        ],
    )
}
