use crate::domain::api::openapi_gen::Structure;
use crate::domain::api::openapi_gen::{
    BombingTargetSource, StructureAbility, StructureAbilityBombingTarget, StructureAbilityBombingTargetAbility, StructureAbilityMobilize,
    StructureAbilityMobilizeAbility, StructureAbilityRocketLaunch, StructureAbilityRocketLaunchAbility, StructureCap,
};

/// IC-style bombing sources: strategic raids only (product 1942).
pub fn strategic_bombing_source() -> Vec<BombingTargetSource> {
    vec![BombingTargetSource::StrategicBombing]
}

/// G40 airbase/naval-base style: strategic, tactical, and rockets.
pub fn all_bombing_sources() -> Vec<BombingTargetSource> {
    vec![
        BombingTargetSource::StrategicBombing,
        BombingTargetSource::TacticalBombing,
        BombingTargetSource::Rockets,
    ]
}

/// IC that also accepts rocket damage (research / rocket tests).
pub fn strategic_and_rockets_source() -> Vec<BombingTargetSource> {
    vec![BombingTargetSource::StrategicBombing, BombingTargetSource::Rockets]
}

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
                source: strategic_bombing_source(),
            }),
        ],
    )
}

/// Airbase: RocketLaunch + BombingTarget accepting all sources.
pub fn airbase() -> Structure {
    Structure::new(
        15,
        [
            StructureAbility::StructureAbilityRocketLaunch(StructureAbilityRocketLaunch {
                ability: StructureAbilityRocketLaunchAbility::RocketLaunch,
            }),
            StructureAbility::StructureAbilityBombingTarget(StructureAbilityBombingTarget {
                ability: StructureAbilityBombingTargetAbility::BombingTarget,
                max_damage: StructureCap::constant(6),
                source: all_bombing_sources(),
            }),
        ],
    )
}

/// RocketLaunch only — not a bombing target (undamageable; always operational for rockets).
pub fn rocket_launch_only() -> Structure {
    Structure::new(
        15,
        [StructureAbility::StructureAbilityRocketLaunch(StructureAbilityRocketLaunch {
            ability: StructureAbilityRocketLaunchAbility::RocketLaunch,
        })],
    )
}

/// BombingTarget that accepts Rockets only (not StrategicBombing).
pub fn rockets_only_bombing_target() -> Structure {
    Structure::new(
        15,
        [StructureAbility::StructureAbilityBombingTarget(StructureAbilityBombingTarget {
            ability: StructureAbilityBombingTargetAbility::BombingTarget,
            max_damage: StructureCap::constant(6),
            source: vec![BombingTargetSource::Rockets],
        })],
    )
}

/// IC that accepts strategic bombing and rockets.
pub fn industrial_complex_with_rockets() -> Structure {
    Structure::new(
        15,
        [
            StructureAbility::StructureAbilityMobilize(StructureAbilityMobilize {
                ability: StructureAbilityMobilizeAbility::Mobilize,
                cap: StructureCap::territory_ipc(),
            }),
            StructureAbility::StructureAbilityBombingTarget(StructureAbilityBombingTarget {
                ability: StructureAbilityBombingTargetAbility::BombingTarget,
                max_damage: StructureCap::double_territory_ipc(),
                source: strategic_and_rockets_source(),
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
