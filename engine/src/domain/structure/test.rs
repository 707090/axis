use crate::domain::api::openapi_gen::Structure;
use crate::domain::api::openapi_gen::{
    StructureAbility, StructureAbilityBombingTarget, StructureAbilityBombingTargetAbility, StructureAbilityMobilize, StructureAbilityMobilizeAbility,
    StructureCap,
};

fn mobilize_and_bombing(cost: u16, mobilize_cap: StructureCap, max_damage: StructureCap) -> Structure {
    Structure::new(
        cost,
        [
            StructureAbility::StructureAbilityMobilize(StructureAbilityMobilize {
                ability: StructureAbilityMobilizeAbility::Mobilize,
                cap: mobilize_cap,
            }),
            StructureAbility::StructureAbilityBombingTarget(StructureAbilityBombingTarget {
                ability: StructureAbilityBombingTargetAbility::BombingTarget,
                max_damage,
            }),
        ],
    )
}

/// 1942 Second Edition industrial complex for test rules.
pub fn industrial_complex() -> Structure {
    mobilize_and_bombing(15, StructureCap::territory_ipc(), StructureCap::double_territory_ipc())
}

/// 1940 minor industrial complex: 3 production, 6 bombing damage.
pub fn minor_industrial_complex() -> Structure {
    mobilize_and_bombing(12, StructureCap::constant(3), StructureCap::constant(6))
}

/// 1940 major industrial complex: 10 production, 20 bombing damage.
pub fn major_industrial_complex() -> Structure {
    mobilize_and_bombing(30, StructureCap::constant(10), StructureCap::constant(20))
}
