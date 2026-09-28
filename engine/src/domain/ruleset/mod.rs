use std::collections::BTreeMap;
use std::fmt;

use super::board::BoardTopology;
use super::catalog::Catalogs;
use super::catalog::{AllianceId, CatalogResolved, PowerDef, PowerId, StructureDef, StructureId, TerritoryDef, TerritoryId, UnitDef, UnitId};
use super::stack::PlacedUnitStacks;
use super::structure::PlacedStructures;
use crate::domain::api::openapi_gen;
use crate::domain::api::openapi_gen::{TerritoryKind, UnitDomain};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CatalogKind {
    Alliance,
    Power,
    Unit,
    Territory,
    Structure,
}

impl fmt::Display for CatalogKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
            CatalogKind::Alliance => "alliance",
            CatalogKind::Power => "power",
            CatalogKind::Unit => "unit",
            CatalogKind::Territory => "territory",
            CatalogKind::Structure => "structure",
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
    /// Strings pack entry whose id is not present in the catalogs.
    OrphanStringName {
        kind: CatalogKind,
        id_key: String,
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
    DuplicateStructureAbility {
        structure: StructureId,
        ability: &'static str,
    },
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
    UnexpectedStackAbility {
        unit: UnitId,
        ability: &'static str,
    },
    InvalidStructureRepairKey(String),
    EmptyVictoryCitiesToWin,
    ZeroVictoryCitiesToWin {
        alliance: AllianceId,
    },
    MissingVictoryCitiesThreshold {
        alliance: AllianceId,
    },
    InvalidVictoryCitiesKey(String),
    UnknownOverlayId(String),
    UnknownOptionalRuleChoice {
        category: String,
        choice: String,
    },
    OptionalRuleOverlayMissing {
        category: String,
        choice: String,
        overlay: String,
    },
    /// Malformed `overlays` / `optional_rules` JSON while applying choices before parse.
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
            ValidateError::DuplicateStructureAbility { structure, ability } => {
                write!(f, "structure `{structure}` has duplicate `{ability}` ability")
            }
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
            ValidateError::UnexpectedStackAbility { unit, ability } => {
                write!(f, "unit `{unit}` does not support stack ability `{ability}`")
            }
            ValidateError::InvalidStructureRepairKey(key) => {
                write!(f, "invalid structure repair key `{key}`")
            }
            ValidateError::EmptyVictoryCitiesToWin => {
                write!(f, "victory_cities_to_win must not be empty")
            }
            ValidateError::ZeroVictoryCitiesToWin { alliance } => {
                write!(f, "victory_cities_to_win for alliance `{alliance}` must be at least 1")
            }
            ValidateError::MissingVictoryCitiesThreshold { alliance } => {
                write!(f, "victory_cities_to_win missing threshold for alliance `{alliance}`")
            }
            ValidateError::InvalidVictoryCitiesKey(key) => {
                write!(f, "invalid victory_cities_to_win key `{key}`")
            }
            ValidateError::UnknownOverlayId(id) => {
                write!(f, "unknown overlay id `{id}`")
            }
            ValidateError::UnknownOptionalRuleChoice { category, choice } => {
                write!(f, "unknown optional rule choice `{choice}` in category `{category}`")
            }
            ValidateError::OptionalRuleOverlayMissing { category, choice, overlay } => {
                write!(f, "optional rule `{category}.{choice}` references missing overlay `{overlay}`")
            }
            ValidateError::InvalidOptionalRulesJson(msg) => {
                write!(f, "invalid optional rules JSON: {msg}")
            }
        }
    }
}

impl std::error::Error for ValidateError {}

#[derive(Clone, Debug, PartialEq)]
pub struct Ruleset<'a> {
    pub name: &'a str,
    pub board: BoardTopology<'a>,
    pub unit_setup: PlacedUnitStacks<'a>,
    pub structure_setup: PlacedStructures<'a>,
    pub victory_cities_to_win: BTreeMap<AllianceId, u16>,
}

impl<'a> Ruleset<'a> {
    pub fn validate(&self, catalogs: &Catalogs) -> Result<(), Vec<ValidateError>> {
        let mut errors = Vec::new();
        errors.extend(self.board.validate_canals());
        errors.extend(self.structure_setup_errors());
        errors.extend(Self::victory_cities_errors(catalogs, &self.victory_cities_to_win));
        if errors.is_empty() { Ok(()) } else { Err(errors) }
    }

    pub(crate) fn victory_cities_errors(catalogs: &Catalogs, thresholds: &BTreeMap<AllianceId, u16>) -> Vec<ValidateError> {
        let mut errors = Vec::new();
        if thresholds.is_empty() {
            errors.push(ValidateError::EmptyVictoryCitiesToWin);
            return errors;
        }
        for (&alliance, &threshold) in thresholds {
            if catalogs.alliances.get(&alliance).is_none() {
                errors.push(ValidateError::UnknownAllianceId(alliance));
            }
            if threshold == 0 {
                errors.push(ValidateError::ZeroVictoryCitiesToWin { alliance });
            }
        }
        for alliance in catalogs.iter_alliances() {
            if !thresholds.contains_key(&alliance.id) {
                errors.push(ValidateError::MissingVictoryCitiesThreshold { alliance: alliance.id });
            }
        }
        errors
    }

    fn structure_setup_errors(&self) -> Vec<ValidateError> {
        let mut errors = Vec::new();
        for (territory, placement) in self.structure_setup.iter() {
            if territory.kind != TerritoryKind::Land {
                errors.push(ValidateError::StructureSetupNonLandTerritory {
                    structure: placement.structure.id,
                    territory: territory.id,
                    kind: territory.kind,
                });
            }
            if territory.original_owner.is_none() {
                errors.push(ValidateError::StructureSetupUncontrolledTerritory { territory: territory.id });
            }
        }
        errors
    }
}

/// Wire-form setup checks (mergible stacks, unknown ids, domain) before resolving into a [`Ruleset`].
pub(crate) fn validate_wire_setup(
    catalogs: &Catalogs,
    unit_setup: &BTreeMap<TerritoryId, openapi_gen::UnitStacks>,
    structure_setup: &BTreeMap<TerritoryId, openapi_gen::StructurePlacement>,
) -> Vec<ValidateError> {
    let mut errors = Vec::new();

    for (territory_id, stacks) in unit_setup {
        collect_mergible_setup_errors(*territory_id, stacks, catalogs, &mut errors);
        for stack in stacks.iter() {
            if crate::domain::api::convert::wire_stack_count(stack) == 0 {
                errors.push(ValidateError::ZeroStackCount {
                    territory: *territory_id,
                    stack: stack.as_ref().clone(),
                });
            }
            let power = crate::domain::api::convert::wire_stack_power(stack);
            if PowerDef::from_wire(&catalogs, &(power)).is_err() {
                errors.push(ValidateError::UnknownPower(power));
            }
            let unit_id = crate::domain::api::convert::wire_stack_unit(stack);
            let Ok(unit) = UnitDef::from_wire(&catalogs, &(unit_id)) else {
                errors.push(ValidateError::UnknownUnit(unit_id));
                continue;
            };
            let Ok(territory) = TerritoryDef::from_wire(&catalogs, &(*territory_id)) else {
                errors.push(ValidateError::UnknownTerritory(*territory_id));
                continue;
            };
            if !unit.domain.allowed_on(territory.kind) {
                errors.push(ValidateError::DomainMismatch {
                    unit: unit_id,
                    domain: unit.domain,
                    territory: *territory_id,
                    kind: territory.kind,
                });
            }
        }
    }

    for (territory, placement) in structure_setup {
        let structure = StructureId::new(placement.structure);
        if StructureDef::from_wire(&catalogs, &(structure)).is_err() {
            errors.push(ValidateError::UnknownStructure(structure));
        }
        let Ok(territory_def) = TerritoryDef::from_wire(&catalogs, &(*territory)) else {
            errors.push(ValidateError::UnknownTerritory(*territory));
            continue;
        };
        if territory_def.kind != TerritoryKind::Land {
            errors.push(ValidateError::StructureSetupNonLandTerritory {
                structure,
                territory: *territory,
                kind: territory_def.kind,
            });
        }
        if territory_def.original_owner.is_none() {
            errors.push(ValidateError::StructureSetupUncontrolledTerritory { territory: *territory });
        }
    }

    errors
}

/// Reject pairs of wire stacks that would merge at runtime.
fn collect_mergible_setup_errors(territory: TerritoryId, stacks: &openapi_gen::UnitStacks, catalogs: &Catalogs, errors: &mut Vec<ValidateError>) {
    for (i, stack) in stacks.iter().enumerate() {
        if let Some(cargo) = crate::domain::api::convert::wire_stack_cargo(stack) {
            collect_mergible_setup_errors(territory, cargo, catalogs, errors);
            let carrier_unit = crate::domain::api::convert::wire_stack_unit(stack);
            if let Ok(unit) = UnitDef::from_wire(&catalogs, &(carrier_unit)) {
                if let Some(profile) = unit.cargo_profile() {
                    if !super::stack::wire_cargo_matches(profile, cargo) {
                        errors.push(ValidateError::InvalidSetupCargo { territory, carrier_unit });
                    }
                }
            }
        }
        for other in &stacks[i + 1..] {
            if crate::domain::api::convert::wire_stack_try_add(stack, other).is_ok() {
                errors.push(ValidateError::MergibleSetupStacks {
                    territory,
                    a: stack.as_ref().clone(),
                    b: other.as_ref().clone(),
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load_1942_library() -> crate::domain::api::compose::ComponentLibrary {
        let config_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../config");
        crate::domain::api::compose::load_library(&config_dir).expect("load library")
    }

    fn compose_1942(selections: &[(&str, &str)]) -> EngineGameConfig {
        use crate::domain::api::compose::{compose_derivation, expand_profile};
        let library = load_1942_library();
        let map = selections.iter().map(|(k, v)| ((*k).to_string(), (*v).to_string())).collect();
        let derivation = expand_profile(&library, "1942", &map).expect("expand");
        compose_derivation(&library, &derivation).expect("compose").game_config
    }

    fn load_1942_base() -> EngineGameConfig {
        compose_1942(&[])
    }
    use crate::domain::api::convert::test::wire_stack_carrier;
    use crate::domain::api::game_config::EngineGameConfig;
    use crate::domain::api::openapi_gen::{Power, Territory, TerritoryTrait};
    use crate::domain::catalog::catalogs::test::{UNIT_FIGHTER, UNIT_INFANTRY, UNIT_TRANSPORT, alliances_axis, power_red, powers_red};
    use crate::domain::ruleset::test::GameConfigBuilder;
    const RED: u16 = 0;
    const INFANTRY: u16 = 0;
    const FIGHTER: u16 = 0;
    const TRANSPORT: u16 = 0;
    const HOME: u16 = 0;
    const SEA: u16 = 1;

    #[test]
    fn example_tiny_is_valid() {
        let game_config = EngineGameConfig::example_tiny();
        game_config.validate().expect("tiny example should validate");
        assert_eq!(game_config.catalogs.territories.len(), 3);
        assert_eq!(game_config.ruleset().board.neighbors(TerritoryId::new(0)).len(), 1);
        let eastland = TerritoryDef::from_wire(&game_config.catalogs, &(TerritoryId::new(0))).unwrap();
        assert!(eastland.has_trait(TerritoryTrait::VictoryCity));
    }

    #[test]
    fn example_tiny_json_roundtrip() {
        let game_config = EngineGameConfig::example_tiny();
        let json = game_config.to_json_pretty().expect("serialize");
        assert!(json.contains("\"structures\""));
        assert!(json.contains("\"unit_setup\""));
        assert!(json.contains("\"structure_setup\""));
        let strings_json = serde_json::to_string(&game_config.strings).expect("serialize strings");
        let roundtrip = EngineGameConfig::from_json_with_strings(&json, &strings_json).expect("deserialize");
        assert_eq!(roundtrip.name, game_config.name);
        assert_eq!(roundtrip.catalogs.powers.len(), game_config.catalogs.powers.len());
        assert_eq!(roundtrip.unit_setup.len(), game_config.unit_setup.len());
        assert_eq!(roundtrip.victory_cities_to_win, game_config.victory_cities_to_win);
        assert_eq!(roundtrip.strings, game_config.strings);
    }

    #[test]
    fn loads_aa_1942_config() {
        let game_config = load_1942_base();
        game_config.validate().expect("aa_1942 should validate");
        assert_eq!(game_config.name, "Axis & Allies 1942 Second Edition");
        assert_eq!(game_config.catalogs.powers.len(), 5);
        assert_eq!(game_config.catalogs.units.len(), 12);
        assert_eq!(game_config.catalogs.territories.len(), 161);
        assert_eq!(game_config.catalogs.structures.len(), 1);
        assert_eq!(game_config.strings.structure_name(StructureId::from_index(0)), "Industrial Complex");
        assert_eq!(game_config.structure_setup.len(), 10);
        assert!(game_config.structure_setup.values().all(|p| p.damage == 0));
        let india = game_config.catalogs.iter_territories().find(|t| game_config.strings.territory_name(t.id) == "India").expect("India");
        assert!(game_config.structure_setup.contains_key(&india.id));
        assert_eq!(game_config.strings.power_name(PowerId::from_index(0)), "Soviet Union");
        assert_eq!(game_config.catalogs.powers.get(&PowerId::from_index(0)).unwrap().starting_ipc, 24);
        assert!(game_config.catalogs.iter_territories().any(|t| game_config.strings.territory_name(t.id) == "Germany" && t.has_trait(TerritoryTrait::Capital)));
        let ruleset = game_config.ruleset();
        let canals = ruleset.board.canals();
        assert_eq!(canals.len(), 2);
        assert_eq!(canals[0].name, "Panama Canal");
        assert_eq!(canals[0].endpoints().0.id, TerritoryId::new(17));
        assert_eq!(canals[0].endpoints().1.id, TerritoryId::new(18));
        assert_eq!(canals[0].controllers.iter().map(|c| c.id).collect::<Vec<_>>(), vec![TerritoryId::new(82)]);
        assert_eq!(canals[1].name, "Suez Canal");
        assert_eq!(canals[1].endpoints().0.id, TerritoryId::new(16));
        assert_eq!(canals[1].endpoints().1.id, TerritoryId::new(33));
        assert_eq!(
            canals[1].controllers.iter().map(|c| c.id).collect::<Vec<_>>(),
            vec![TerritoryId::new(91), TerritoryId::new(146)]
        );
        assert_eq!(game_config.victory_cities_to_win.get(&AllianceId::new(0)), Some(&9));
        assert_eq!(game_config.victory_cities_to_win.get(&AllianceId::new(1)), Some(&10));
    }

    #[test]
    fn loads_aa_1942_total_victory_overlay() {
        let game_config = compose_1942(&[("victory", "total")]);
        game_config.validate().expect("total victory ruleset should validate");
        assert_eq!(game_config.name, "Axis & Allies 1942 Second Edition");
        assert_eq!(game_config.victory_cities_to_win.get(&AllianceId::new(0)), Some(&13));
        assert_eq!(game_config.victory_cities_to_win.get(&AllianceId::new(1)), Some(&13));
    }

    #[test]
    fn loads_aa_1942_turkish_straits_config() {
        let game_config = compose_1942(&[("turkish_straits", "on")]);
        game_config.validate().expect("turkish straits ruleset should validate");
        assert_eq!(game_config.name, "Axis & Allies 1942 Second Edition (Turkish Straits)");
        let ruleset = game_config.ruleset();
        let canals = ruleset.board.canals();
        assert_eq!(canals.len(), 3);
        assert_eq!(canals[0].name, "Panama Canal");
        assert_eq!(canals[0].endpoints().0.id, TerritoryId::new(17));
        assert_eq!(canals[0].endpoints().1.id, TerritoryId::new(18));
        assert_eq!(canals[0].controllers.iter().map(|c| c.id).collect::<Vec<_>>(), vec![TerritoryId::new(82)]);
        assert_eq!(canals[1].name, "Suez Canal");
        assert_eq!(canals[1].endpoints().0.id, TerritoryId::new(16));
        assert_eq!(canals[1].endpoints().1.id, TerritoryId::new(33));
        assert_eq!(
            canals[1].controllers.iter().map(|c| c.id).collect::<Vec<_>>(),
            vec![TerritoryId::new(91), TerritoryId::new(146)]
        );
        assert_eq!(canals[2].name, "Turkish Straits");
        assert_eq!(canals[2].endpoints().0.id, TerritoryId::new(14));
        assert_eq!(canals[2].endpoints().1.id, TerritoryId::new(15));
        assert_eq!(canals[2].controllers.iter().map(|c| c.id).collect::<Vec<_>>(), vec![TerritoryId::new(147)]);
        let turkey = canals[2].controllers[0];
        assert_eq!(game_config.strings.territory_name(turkey.id), "Turkey");
        assert!(turkey.original_owner.is_none());
    }

    #[test]
    fn loads_tiny_config() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../test_config/tiny.json");
        let game_config = EngineGameConfig::from_json_path(&path).expect("load tiny");
        let example = EngineGameConfig::example_tiny();
        assert_eq!(game_config.name, example.name);
        assert_eq!(game_config.catalogs.powers.len(), example.catalogs.powers.len());
        assert_eq!(game_config.unit_setup.len(), example.unit_setup.len());
        assert_eq!(game_config.victory_cities_to_win, example.victory_cities_to_win);
    }

    #[test]
    fn rejects_no_values() {
        let errors = EngineGameConfig::from_parts(
            "bad",
            vec![],
            vec![],
            vec![],
            vec![],
            vec![],
            Vec::<(u16, u16)>::new(),
            Vec::<(u16, openapi_gen::UnitStack)>::new(),
            Vec::<(u16, u16)>::new(),
        )
        .unwrap_err();
        assert!(errors.iter().any(|e| matches!(e, ValidateError::NoValues { .. })));
    }

    #[test]
    fn rejects_unknown_alliance() {
        let errors = EngineGameConfig::from_parts(
            "bad",
            alliances_axis(),
            vec![Power::new(9u16, 0)],
            vec![UNIT_INFANTRY.unit.clone()],
            vec![Territory::land(1, RED)],
            vec![],
            Vec::<(u16, u16)>::new(),
            Vec::<(u16, openapi_gen::UnitStack)>::new(),
            Vec::<(u16, u16)>::new(),
        )
        .unwrap_err();
        assert!(errors.iter().any(|e| matches!(e, ValidateError::UnknownAlliance { .. })));
    }

    #[test]
    fn rejects_self_adjacency_and_missing_territory() {
        let errors = EngineGameConfig::from_parts(
            "bad",
            alliances_axis(),
            vec![power_red(0)],
            vec![UNIT_INFANTRY.unit.clone()],
            vec![Territory::land(1, RED)],
            vec![],
            vec![(HOME, HOME), (HOME, 9u16)],
            Vec::<(u16, openapi_gen::UnitStack)>::new(),
            Vec::<(u16, u16)>::new(),
        )
        .unwrap_err();
        assert!(errors.iter().any(|e| matches!(e, ValidateError::SelfAdjacency(_))));
        assert!(errors.iter().any(|e| matches!(e, ValidateError::UnknownTerritory(_))));
    }

    #[test]
    fn rejects_land_unit_on_sea() {
        let errors = EngineGameConfig::from_parts(
            "bad",
            alliances_axis(),
            vec![power_red(0)],
            vec![UNIT_INFANTRY.unit.clone()],
            vec![Territory::land(1, RED), Territory::sea()],
            vec![],
            Vec::<(u16, u16)>::new(),
            vec![(SEA, crate::domain::api::convert::test::wire_stack_new(RED, INFANTRY, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .unwrap_err();
        assert!(errors.iter().any(|e| matches!(e, ValidateError::DomainMismatch { .. })));
    }

    #[test]
    fn rejects_sea_unit_on_land() {
        let errors = EngineGameConfig::from_parts(
            "bad",
            alliances_axis(),
            vec![power_red(0)],
            vec![UNIT_TRANSPORT.unit.clone()],
            vec![Territory::land(1, RED)],
            vec![],
            Vec::<(u16, u16)>::new(),
            vec![(HOME, crate::domain::api::convert::test::wire_stack_new(RED, TRANSPORT, 1))],
            Vec::<(u16, u16)>::new(),
        )
        .unwrap_err();
        assert!(errors.iter().any(|e| matches!(e, ValidateError::DomainMismatch { .. })));
    }

    #[test]
    fn rejects_structure_on_sea() {
        let errors = EngineGameConfig::from_parts(
            "bad",
            alliances_axis(),
            vec![power_red(0)],
            vec![UNIT_INFANTRY.unit.clone()],
            vec![Territory::sea()],
            vec![crate::domain::structure::test::industrial_complex()],
            Vec::<(u16, u16)>::new(),
            Vec::<(u16, openapi_gen::UnitStack)>::new(),
            vec![(0u16, 0u16)],
        )
        .unwrap_err();
        assert!(errors.iter().any(|e| {
            matches!(
                e,
                ValidateError::StructureSetupNonLandTerritory {
                    structure,
                    territory,
                    kind: TerritoryKind::Sea,
                } if *structure == StructureId::new(0) && *territory == TerritoryId::new(0)
            )
        }));
        assert!(!errors.iter().any(|e| matches!(e, ValidateError::DomainMismatch { .. })));
    }

    #[test]
    fn allows_air_on_land_and_sea() {
        let game_config = GameConfigBuilder::new("ok")
            .alliances(alliances_axis())
            .powers(powers_red())
            .unit(&UNIT_FIGHTER)
            .land("Home", 1, RED)
            .sea("Channel")
            .edge(HOME, SEA)
            .stack(HOME, crate::domain::api::convert::test::wire_stack_new(RED, FIGHTER, 1))
            .stack(SEA, crate::domain::api::convert::test::wire_stack_new(RED, FIGHTER, 1))
            .expect_build("air units may start on land or sea");
        game_config.validate().unwrap();
    }

    #[test]
    fn rejects_duplicate_names() {
        let errors =
            GameConfigBuilder::new("bad").alliance("Axis").power("Red", 0, 0).power("Red", 0, 0).unit(&UNIT_INFANTRY).land("Home", 1, RED).build().unwrap_err();
        assert!(errors.iter().any(|e| matches!(e, ValidateError::DuplicateName { .. })));
    }

    #[test]
    fn rejects_duplicate_connection() {
        let errors = EngineGameConfig::from_parts(
            "bad",
            alliances_axis(),
            vec![power_red(0)],
            vec![UNIT_INFANTRY.unit.clone()],
            vec![Territory::land(1, RED), Territory::land(1, RED)],
            vec![],
            vec![(0u16, 1u16), (1u16, 0u16)],
            Vec::<(u16, openapi_gen::UnitStack)>::new(),
            Vec::<(u16, u16)>::new(),
        )
        .unwrap_err();
        assert!(errors.iter().any(|e| matches!(e, ValidateError::DuplicateConnection { .. })));
    }

    #[test]
    fn rejects_canal_endpoints_not_adjacent() {
        let errors = GameConfigBuilder::new("bad")
            .alliances(alliances_axis())
            .powers(powers_red())
            .unit(&UNIT_INFANTRY)
            .sea("West")
            .sea("East")
            .land("Bank", 1, RED)
            .edges([(0, 2), (1, 2)])
            .canal("Gap", (0, 1), [2])
            .build()
            .unwrap_err();
        assert!(errors.iter().any(|e| matches!(e, ValidateError::CanalEndpointsNotAdjacent { .. })));
    }

    #[test]
    fn rejects_canal_land_endpoint() {
        let errors = GameConfigBuilder::new("bad")
            .alliances(alliances_axis())
            .powers(powers_red())
            .unit(&UNIT_INFANTRY)
            .land("West", 1, RED)
            .sea("East")
            .land("Bank", 1, RED)
            .edges([(0, 1), (0, 2), (1, 2)])
            .canal("Wrong", (0, 1), [2])
            .build()
            .unwrap_err();
        assert!(errors.iter().any(|e| matches!(e, ValidateError::CanalEndpointNotSea { .. })));
    }

    #[test]
    fn rejects_canal_sea_controller() {
        let errors = GameConfigBuilder::new("bad")
            .alliances(alliances_axis())
            .powers(powers_red())
            .unit(&UNIT_INFANTRY)
            .sea("West")
            .sea("East")
            .sea("Bank")
            .edges([(0, 1), (0, 2), (1, 2)])
            .canal("Wrong", (0, 1), [2])
            .build()
            .unwrap_err();
        assert!(errors.iter().any(|e| matches!(e, ValidateError::CanalControllerNotLand { .. })));
    }

    #[test]
    fn rejects_duplicate_canal_on_same_edge() {
        let errors = GameConfigBuilder::new("bad")
            .alliances(alliances_axis())
            .powers(powers_red())
            .unit(&UNIT_INFANTRY)
            .sea("West")
            .sea("East")
            .land("Bank", 1, RED)
            .edges([(0, 1), (0, 2), (1, 2)])
            .canal("One", (0, 1), [2])
            .canal("Two", (1, 0), [2])
            .build()
            .unwrap_err();
        assert!(errors.iter().any(|e| matches!(e, ValidateError::DuplicateCanal { .. })));
    }

    #[test]
    fn rejects_unknown_placement_refs() {
        let errors = EngineGameConfig::from_parts(
            "bad",
            alliances_axis(),
            vec![power_red(0)],
            vec![UNIT_INFANTRY.unit.clone()],
            vec![Territory::land(1, RED)],
            vec![],
            Vec::<(u16, u16)>::new(),
            vec![
                (HOME, crate::domain::api::convert::test::wire_stack_new(9u16, INFANTRY, 1)),
                (HOME, crate::domain::api::convert::test::wire_stack_new(RED, 9u16, 1)),
                (9u16, crate::domain::api::convert::test::wire_stack_new(RED, INFANTRY, 1)),
            ],
            Vec::<(u16, u16)>::new(),
        )
        .unwrap_err();
        assert!(errors.iter().any(|e| matches!(e, ValidateError::UnknownPower(_))));
        assert!(errors.iter().any(|e| matches!(e, ValidateError::UnknownUnit(_))));
        assert!(errors.iter().any(|e| matches!(e, ValidateError::UnknownTerritory(_))));
    }

    #[test]
    fn rejects_mergible_setup_stacks() {
        let errors = EngineGameConfig::from_parts(
            "bad",
            alliances_axis(),
            vec![power_red(0)],
            vec![UNIT_INFANTRY.unit.clone()],
            vec![Territory::land(1, RED)],
            vec![],
            Vec::<(u16, u16)>::new(),
            vec![
                (HOME, crate::domain::api::convert::test::wire_stack_new(RED, INFANTRY, 2)),
                (HOME, crate::domain::api::convert::test::wire_stack_new(RED, INFANTRY, 3)),
            ],
            Vec::<(u16, u16)>::new(),
        )
        .unwrap_err();
        assert!(errors.iter().any(|e| matches!(e, ValidateError::MergibleSetupStacks { .. })));
    }

    #[test]
    fn rejects_mergible_carrier_duplicates() {
        let errors = EngineGameConfig::from_parts(
            "ok",
            alliances_axis(),
            vec![power_red(0)],
            vec![UNIT_TRANSPORT.unit.clone()],
            vec![Territory::sea()],
            vec![],
            Vec::<(u16, u16)>::new(),
            vec![
                (HOME, crate::domain::api::convert::test::wire_stack_carrier(RED, TRANSPORT, Vec::new())),
                (HOME, crate::domain::api::convert::test::wire_stack_carrier(RED, TRANSPORT, Vec::new())),
            ],
            Vec::<(u16, u16)>::new(),
        )
        .unwrap_err();
        assert!(errors.iter().any(|e| matches!(e, ValidateError::MergibleSetupStacks { .. })));
    }

    #[test]
    fn game_state_seeds_structure_placements_from_setup() {
        use crate::domain::state::GameState;

        let game_config = EngineGameConfig::example_tiny();
        let state = GameState::from_game_config(&game_config.catalogs, &game_config.ruleset());
        assert_eq!(state.structures.iter().count(), 1);
        let eastland = TerritoryDef::expect_from_wire(&game_config.catalogs, &(TerritoryId::new(0)));
        let placement = state.structure_at(eastland.id).expect("IC on Eastland");
        assert_eq!(game_config.strings.structure_name(placement.structure.id), "Industrial Complex");

        let game_config = load_1942_base();
        let state = GameState::from_game_config(&game_config.catalogs, &game_config.ruleset());
        assert_eq!(state.structures.iter().count(), 10);
        let russia = game_config.catalogs.iter_territories().find(|t| game_config.strings.territory_name(t.id) == "Russia").expect("Russia");
        let placement = state.structure_at(russia.id).expect("IC on Russia");
        assert_eq!(game_config.strings.structure_name(placement.structure.id), "Industrial Complex");
        assert_eq!(state.owner(russia.id).unwrap().id.get(), 0, "structure controller follows territory control");
        assert_eq!(placement.damage, 0);
    }

    #[test]
    fn rejects_duplicate_carrier_stacks_in_setup() {
        let errors = EngineGameConfig::from_parts(
            "carriers",
            alliances_axis(),
            vec![power_red(10)],
            vec![UNIT_TRANSPORT.unit.clone()],
            vec![Territory::sea()],
            vec![],
            Vec::<(u16, u16)>::new(),
            vec![
                (0u16, wire_stack_carrier(RED, 0u16, Vec::new())),
                (0u16, wire_stack_carrier(RED, 0u16, Vec::new())),
            ],
            Vec::<(u16, u16)>::new(),
        )
        .unwrap_err();
        assert!(errors.iter().any(|e| matches!(e, ValidateError::MergibleSetupStacks { .. })));
    }
}

#[cfg(any(test, feature = "test-support"))]
pub mod test;
