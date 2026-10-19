use std::fmt;

use crate::domain::api::openapi_gen;
use crate::domain::api::openapi_gen::{TerritoryKind, UnitDomain};
use crate::domain::catalog::{AllianceId, PowerId, StructureId, TechId, TerritoryId, UnitId};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CatalogKind {
    Alliance,
    Power,
    Unit,
    Territory,
    Structure,
    Tech,
}

impl fmt::Display for CatalogKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
            CatalogKind::Alliance => "alliance",
            CatalogKind::Power => "power",
            CatalogKind::Unit => "unit",
            CatalogKind::Territory => "territory",
            CatalogKind::Structure => "structure",
            CatalogKind::Tech => "tech",
        };
        f.write_str(label)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ValidateError {
    NoValues {
        kind: CatalogKind,
    },
    DuplicateName {
        kind: CatalogKind,
        name: String,
    },
    /// Catalog id has no entry (or an empty name) in the strings pack.
    MissingStringName {
        kind: CatalogKind,
        id: u16,
    },
    /// Strings pack entry whose id is not present in the rules.
    OrphanStringName {
        kind: CatalogKind,
        id_key: String,
    },
    /// Required locale is missing from `GameConfig.strings`.
    MissingStringsLocale {
        locale: String,
    },
    InvalidCatalogKey {
        kind: CatalogKind,
        key: String,
    },
    UnknownAlliance {
        power: PowerId,
        alliance: AllianceId,
    },
    UnknownAllianceId(AllianceId),
    UnknownOriginalOwner {
        territory: TerritoryId,
        power: PowerId,
    },
    UnknownTerritory(TerritoryId),
    UnknownPower(PowerId),
    UnknownUnit(UnitId),
    UnknownStructure(StructureId),
    UnknownTech(TechId),
    DuplicateStructureAbility {
        structure: StructureId,
        ability: &'static str,
    },
    /// A research chart entry references an unknown tech id.
    UnknownResearchChartTech {
        chart: u16,
        index: u16,
        tech: TechId,
    },
    /// `shipyard_discounts` key is not a unit catalog id.
    UnknownShipyardDiscountUnit(UnitId),
    StructureSetupUncontrolledTerritory {
        territory: TerritoryId,
    },
    StructureSetupNonLandTerritory {
        structure: StructureId,
        territory: TerritoryId,
        kind: TerritoryKind,
    },
    SelfAdjacency(TerritoryId),
    DuplicateConnection {
        a: TerritoryId,
        b: TerritoryId,
    },
    EmptyCanalName,
    CanalEndpointsNotDistinct {
        name: String,
    },
    CanalEndpointsNotAdjacent {
        name: String,
        a: TerritoryId,
        b: TerritoryId,
    },
    CanalEndpointNotSea {
        name: String,
        territory: TerritoryId,
    },
    CanalControllerNotLand {
        name: String,
        territory: TerritoryId,
    },
    EmptyCanalControllers {
        name: String,
    },
    DuplicateCanal {
        a: TerritoryId,
        b: TerritoryId,
    },
    DuplicateCanalController {
        name: String,
        territory: TerritoryId,
    },
    CanalEndpointLength {
        name: String,
        len: usize,
    },
    DomainMismatch {
        unit: UnitId,
        domain: UnitDomain,
        territory: TerritoryId,
        kind: TerritoryKind,
    },
    ZeroStackCount {
        territory: TerritoryId,
        stack: openapi_gen::UnitStack,
    },
    /// Two setup stacks in the same territory (or carrier cargo) would merge at runtime.
    MergibleSetupStacks {
        territory: TerritoryId,
        a: openapi_gen::UnitStack,
        b: openapi_gen::UnitStack,
    },
    EdgeLength {
        index: usize,
        len: usize,
    },
    ValueOutOfRange {
        field: &'static str,
        value: u16,
    },
    EmptyCargoLayouts {
        unit: UnitId,
    },
    EmptyCargoLayout {
        unit: UnitId,
        layout: usize,
    },
    EmptyIncludeFilter {
        unit: UnitId,
        layout: usize,
        slot: usize,
    },
    InvalidCargoSlotBounds {
        unit: UnitId,
        layout: usize,
        slot: usize,
        min: u16,
        max: u16,
    },
    UnknownCargoFilterUnit {
        unit: UnitId,
        filter_unit: UnitId,
    },
    EmptySupportIncludeFilter {
        unit: UnitId,
    },
    UnknownSupportFilterUnit {
        unit: UnitId,
        filter_unit: UnitId,
    },
    InvalidSupportCapacity {
        unit: UnitId,
        capacity_per_supporter: u16,
    },
    InvalidSetupCargo {
        territory: TerritoryId,
        carrier_unit: UnitId,
    },
    InvalidStructureRepairKey(String),
    EmptyVictory,
    InvalidVictoryAllianceKey(String),
    MissingVictoryGoal {
        alliance: AllianceId,
    },
    EmptyVictoryAny {
        alliance: AllianceId,
    },
    EmptyVictoryAll {
        alliance: AllianceId,
    },
    EmptyVictoryControlTerritories {
        alliance: AllianceId,
    },
    DuplicateVictoryControlTerritory {
        alliance: AllianceId,
        territory: TerritoryId,
    },
    ZeroVictoryControlAtLeast {
        alliance: AllianceId,
    },
    InvalidVictoryControlAtLeast(i64),
    /// Malformed component / merge JSON while composing a GameConfig document.
    InvalidOptionalRulesJson(String),
}

impl fmt::Display for ValidateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ValidateError::NoValues { kind } => {
                write!(f, "no {kind} values provided")
            }
            ValidateError::DuplicateName { kind, name } => {
                write!(f, "duplicate {kind} name `{name}`")
            }
            ValidateError::MissingStringName { kind, id } => {
                write!(f, "missing {kind} display name for id `{id}`")
            }
            ValidateError::OrphanStringName { kind, id_key } => {
                write!(f, "orphan {kind} display name for key `{id_key}`")
            }
            ValidateError::MissingStringsLocale { locale } => {
                write!(f, "composed game config missing strings locale `{locale}`")
            }
            ValidateError::InvalidCatalogKey { kind, key } => {
                write!(f, "invalid {kind} catalog key `{key}` (expected decimal id)")
            }
            ValidateError::UnknownAlliance { power, alliance } => {
                write!(f, "power `{power}` references unknown alliance `{alliance}`")
            }
            ValidateError::UnknownAllianceId(id) => write!(f, "unknown alliance `{id}`"),
            ValidateError::UnknownOriginalOwner { territory, power } => {
                write!(f, "territory `{territory}` has unknown original owner `{power}`")
            }
            ValidateError::UnknownTerritory(id) => {
                write!(f, "unknown territory `{id}`")
            }
            ValidateError::UnknownPower(id) => write!(f, "unknown power `{id}`"),
            ValidateError::UnknownUnit(id) => write!(f, "unknown unit type `{id}`"),
            ValidateError::UnknownStructure(id) => write!(f, "unknown structure `{id}`"),
            ValidateError::UnknownTech(id) => write!(f, "unknown tech `{id}`"),
            ValidateError::DuplicateStructureAbility { structure, ability } => {
                write!(f, "structure `{structure}` has duplicate `{ability}` ability")
            }
            ValidateError::UnknownResearchChartTech { chart, index, tech } => {
                write!(f, "research chart {chart} entry {index} references unknown tech `{tech}`")
            }
            ValidateError::UnknownShipyardDiscountUnit(id) => write!(f, "shipyard_discounts references unknown unit `{id}`"),
            ValidateError::StructureSetupUncontrolledTerritory { territory } => {
                write!(f, "structure setup in `{territory}` has no starting controller")
            }
            ValidateError::StructureSetupNonLandTerritory { structure, territory, kind } => {
                write!(f, "structure `{structure}` cannot be placed on {kind:?} territory `{territory}`")
            }
            ValidateError::SelfAdjacency(id) => {
                write!(f, "territory `{id}` cannot be adjacent to itself")
            }
            ValidateError::DuplicateConnection { a, b } => {
                write!(f, "duplicate connection between `{a}` and `{b}`")
            }
            ValidateError::EmptyCanalName => write!(f, "canal name must not be empty"),
            ValidateError::CanalEndpointsNotDistinct { name } => {
                write!(f, "canal `{name}` endpoints must be two distinct territories")
            }
            ValidateError::CanalEndpointsNotAdjacent { name, a, b } => {
                write!(f, "canal `{name}` endpoints `{a}` and `{b}` are not adjacent")
            }
            ValidateError::CanalEndpointNotSea { name, territory } => {
                write!(f, "canal `{name}` endpoint `{territory}` is not a sea zone")
            }
            ValidateError::CanalControllerNotLand { name, territory } => {
                write!(f, "canal `{name}` controller `{territory}` is not land")
            }
            ValidateError::EmptyCanalControllers { name } => {
                write!(f, "canal `{name}` has no controlling territories")
            }
            ValidateError::DuplicateCanal { a, b } => {
                write!(f, "duplicate canal on connection `{a}`–`{b}`")
            }
            ValidateError::DuplicateCanalController { name, territory } => {
                write!(f, "canal `{name}` lists controller `{territory}` more than once")
            }
            ValidateError::CanalEndpointLength { name, len } => {
                write!(f, "canal `{name}` endpoints must be a pair, got {len} entries")
            }
            ValidateError::DomainMismatch { unit, domain, territory, kind } => {
                write!(f, "{domain:?} unit `{unit}` cannot be placed on {kind:?} territory `{territory}`")
            }
            ValidateError::ZeroStackCount { territory, stack } => {
                write!(
                    f,
                    "stack of `{}` for `{}` in `{territory}` has count 0",
                    crate::domain::api::convert::wire_stack_unit(stack),
                    crate::domain::api::convert::wire_stack_power(stack),
                )
            }
            ValidateError::MergibleSetupStacks { territory, a, b } => {
                write!(
                    f,
                    "mergible setup stacks in `{territory}`: `{}`×{} and `{}`×{} for power `{}` (combine into one placement)",
                    crate::domain::api::convert::wire_stack_unit(a),
                    crate::domain::api::convert::wire_stack_count(a),
                    crate::domain::api::convert::wire_stack_unit(b),
                    crate::domain::api::convert::wire_stack_count(b),
                    crate::domain::api::convert::wire_stack_power(a),
                )
            }
            ValidateError::EdgeLength { index, len } => {
                write!(f, "edge {index} must be a pair, got {len} entries")
            }
            ValidateError::ValueOutOfRange { field, value } => {
                write!(f, "catalog field `{field}` value {value} exceeds u8::MAX")
            }
            ValidateError::EmptyCargoLayouts { unit } => {
                write!(f, "unit `{unit}` Cargo ability has no layouts")
            }
            ValidateError::EmptyCargoLayout { unit, layout } => {
                write!(f, "unit `{unit}` Cargo layout {layout} has no slots")
            }
            ValidateError::EmptyIncludeFilter { unit, layout, slot } => {
                write!(f, "unit `{unit}` Cargo layout {layout} slot {slot} has empty Include filter")
            }
            ValidateError::InvalidCargoSlotBounds { unit, layout, slot, min, max } => {
                write!(f, "unit `{unit}` Cargo layout {layout} slot {slot} has invalid bounds min={min} max={max}")
            }
            ValidateError::UnknownCargoFilterUnit { unit, filter_unit } => {
                write!(f, "unit `{unit}` Cargo filter references unknown unit `{filter_unit}`")
            }
            ValidateError::EmptySupportIncludeFilter { unit } => {
                write!(f, "unit `{unit}` Support ability has empty Include filter")
            }
            ValidateError::UnknownSupportFilterUnit { unit, filter_unit } => {
                write!(f, "unit `{unit}` Support filter references unknown unit `{filter_unit}`")
            }
            ValidateError::InvalidSupportCapacity { unit, capacity_per_supporter } => {
                write!(f, "unit `{unit}` Support capacity_per_supporter must be >= 1, got {capacity_per_supporter}")
            }
            ValidateError::InvalidSetupCargo { territory, carrier_unit } => {
                write!(
                    f,
                    "setup cargo on carrier unit `{carrier_unit}` in territory `{territory}` does not match Cargo profile"
                )
            }
            ValidateError::InvalidStructureRepairKey(key) => {
                write!(f, "invalid structure repair key `{key}`")
            }
            ValidateError::EmptyVictory => {
                write!(f, "victory.alliances must not be empty")
            }
            ValidateError::InvalidVictoryAllianceKey(key) => {
                write!(f, "invalid victory.alliances key `{key}`")
            }
            ValidateError::MissingVictoryGoal { alliance } => {
                write!(f, "victory missing goal for alliance `{alliance}`")
            }
            ValidateError::EmptyVictoryAny { alliance } => {
                write!(f, "victory goal for alliance `{alliance}` must have at least one alternative")
            }
            ValidateError::EmptyVictoryAll { alliance } => {
                write!(f, "victory alternative for alliance `{alliance}` must have at least one requirement")
            }
            ValidateError::EmptyVictoryControlTerritories { alliance } => {
                write!(f, "victory control for alliance `{alliance}` must list at least one territory")
            }
            ValidateError::DuplicateVictoryControlTerritory { alliance, territory } => {
                write!(f, "victory control for alliance `{alliance}` lists territory `{territory}` more than once")
            }
            ValidateError::ZeroVictoryControlAtLeast { alliance } => {
                write!(f, "victory control for alliance `{alliance}` at_least must be at least 1")
            }
            ValidateError::InvalidVictoryControlAtLeast(value) => {
                write!(f, "victory control at_least `{value}` is out of u16 range")
            }
            ValidateError::InvalidOptionalRulesJson(msg) => {
                write!(f, "invalid component merge JSON: {msg}")
            }
        }
    }
}

impl std::error::Error for ValidateError {}
