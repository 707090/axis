//! Validation for OpenAPI board / ruleset wire types.

use std::collections::{BTreeMap, BTreeSet};

use super::super::openapi_gen::{self, Territory, TerritoryKind};
use crate::domain::catalog::{AllianceId, CatalogResolved, Catalogs, PowerDef, StructureDef, StructureId, TerritoryDef, TerritoryId, UnitDef};
use crate::domain::ruleset::{CatalogKind, ValidateError};

impl openapi_gen::BoardTopology {
    /// Validate edges and canals against `catalogs` (unknown ids, shape, adjacency, kinds).
    pub fn validate(&self, catalogs: &Catalogs<'_>) -> Vec<ValidateError> {
        let mut errors = Vec::new();
        errors.extend(self.validate_edges(catalogs));
        errors.extend(self.validate_canals(catalogs));
        errors
    }

    fn validate_edges(&self, catalogs: &Catalogs<'_>) -> Vec<ValidateError> {
        let mut errors = Vec::new();
        let mut seen = BTreeSet::new();
        for (index, pair) in self.edges.iter().enumerate() {
            if pair.len() != 2 {
                errors.push(ValidateError::EdgeLength { index, len: pair.len() });
                continue;
            }
            let a = TerritoryId::new(pair[0]);
            let b = TerritoryId::new(pair[1]);
            if a == b {
                errors.push(ValidateError::SelfAdjacency(a));
                continue;
            }
            if !catalogs.territories.contains_key(&a) {
                errors.push(ValidateError::UnknownTerritory(a));
            }
            if !catalogs.territories.contains_key(&b) {
                errors.push(ValidateError::UnknownTerritory(b));
            }
            let (a, b) = if a <= b { (a, b) } else { (b, a) };
            if !seen.insert((a, b)) {
                errors.push(ValidateError::DuplicateConnection { a, b });
            }
        }
        errors
    }

    fn validate_canals(&self, catalogs: &Catalogs<'_>) -> Vec<ValidateError> {
        let mut errors = Vec::new();
        let mut seen_edges = BTreeSet::new();
        let Some(canals) = self.canals.as_ref() else {
            return errors;
        };
        for canal in canals.additional_properties.values() {
            if canal.name.is_empty() {
                errors.push(ValidateError::EmptyCanalName);
            }
            if canal.endpoints.len() != 2 {
                errors.push(ValidateError::CanalEndpointLength {
                    name: canal.name.clone(),
                    len: canal.endpoints.len(),
                });
                continue;
            }
            let a = TerritoryId::new(canal.endpoints[0]);
            let b = TerritoryId::new(canal.endpoints[1]);
            if a == b {
                errors.push(ValidateError::CanalEndpointsNotDistinct { name: canal.name.clone() });
            }
            if canal.controllers.is_empty() {
                errors.push(ValidateError::EmptyCanalControllers { name: canal.name.clone() });
            }

            let mut seen_controllers = BTreeSet::new();
            for &controller_id in &canal.controllers {
                let controller = TerritoryId::new(controller_id);
                match territory_kind(catalogs, controller) {
                    Some(TerritoryKind::Land) => {}
                    Some(_) => errors.push(ValidateError::CanalControllerNotLand {
                        name: canal.name.clone(),
                        territory: controller,
                    }),
                    None => errors.push(ValidateError::UnknownTerritory(controller)),
                }
                if !seen_controllers.insert(controller) {
                    errors.push(ValidateError::DuplicateCanalController {
                        name: canal.name.clone(),
                        territory: controller,
                    });
                }
            }

            for endpoint in [a, b] {
                match territory_kind(catalogs, endpoint) {
                    Some(TerritoryKind::Sea) => {}
                    Some(_) => errors.push(ValidateError::CanalEndpointNotSea {
                        name: canal.name.clone(),
                        territory: endpoint,
                    }),
                    None => errors.push(ValidateError::UnknownTerritory(endpoint)),
                }
            }

            if a != b && !self.has_edge(a, b) {
                errors.push(ValidateError::CanalEndpointsNotAdjacent {
                    name: canal.name.clone(),
                    a,
                    b,
                });
            }

            if a != b {
                let edge = if a <= b { (a, b) } else { (b, a) };
                if !seen_edges.insert(edge) {
                    errors.push(ValidateError::DuplicateCanal { a: edge.0, b: edge.1 });
                }
            }
        }
        errors
    }

    fn has_edge(&self, a: TerritoryId, b: TerritoryId) -> bool {
        let a = a.get();
        let b = b.get();
        self.edges.iter().any(|pair| pair.len() == 2 && ((pair[0] == a && pair[1] == b) || (pair[0] == b && pair[1] == a)))
    }
}

impl openapi_gen::Ruleset {
    /// Validate board, victory thresholds, and unit/structure setup against `catalogs`.
    pub fn validate(&self, catalogs: &Catalogs<'_>) -> Result<(), Vec<ValidateError>> {
        let mut errors = Vec::new();
        errors.extend(self.board.validate(catalogs));
        errors.extend(self.validate_victory_cities(catalogs));
        errors.extend(self.validate_setup(catalogs));
        if errors.is_empty() { Ok(()) } else { Err(errors) }
    }

    fn validate_victory_cities(&self, catalogs: &Catalogs<'_>) -> Vec<ValidateError> {
        let mut errors = Vec::new();
        let mut thresholds = BTreeMap::new();
        for (key, &threshold) in &self.victory_cities_to_win.additional_properties {
            let Ok(id) = key.parse::<u16>() else {
                errors.push(ValidateError::InvalidVictoryCitiesKey(key.clone()));
                continue;
            };
            thresholds.insert(AllianceId::new(id), threshold);
        }
        if thresholds.is_empty() {
            errors.push(ValidateError::EmptyVictoryCitiesToWin);
            return errors;
        }
        for (&alliance, &threshold) in &thresholds {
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

    /// Wire-form setup checks (mergible stacks, unknown ids, domain, structure placement).
    fn validate_setup(&self, catalogs: &Catalogs<'_>) -> Vec<ValidateError> {
        let mut errors = Vec::new();
        let mut unit_setup = BTreeMap::new();
        for (key, stacks) in &self.unit_setup.additional_properties {
            let Ok(raw) = key.parse::<u16>() else {
                errors.push(ValidateError::InvalidCatalogKey {
                    kind: CatalogKind::Territory,
                    key: key.clone(),
                });
                continue;
            };
            if !stacks.is_empty() {
                unit_setup.insert(TerritoryId::new(raw), stacks.as_ref().clone());
            }
        }
        let mut structure_setup = BTreeMap::new();
        for (key, placement) in &self.structure_setup.additional_properties {
            let Ok(raw) = key.parse::<u16>() else {
                errors.push(ValidateError::InvalidCatalogKey {
                    kind: CatalogKind::Territory,
                    key: key.clone(),
                });
                continue;
            };
            structure_setup.insert(TerritoryId::new(raw), placement.clone());
        }

        for (territory_id, stacks) in &unit_setup {
            collect_mergible_setup_errors(*territory_id, stacks, catalogs, &mut errors);
            for stack in stacks.iter() {
                if crate::domain::api::convert::wire_stack_count(stack) == 0 {
                    errors.push(ValidateError::ZeroStackCount {
                        territory: *territory_id,
                        stack: stack.as_ref().clone(),
                    });
                }
                let power = crate::domain::api::convert::wire_stack_power(stack);
                if PowerDef::from_wire(catalogs, &(power)).is_err() {
                    errors.push(ValidateError::UnknownPower(power));
                }
                let unit_id = crate::domain::api::convert::wire_stack_unit(stack);
                let Ok(unit) = UnitDef::from_wire(catalogs, &(unit_id)) else {
                    errors.push(ValidateError::UnknownUnit(unit_id));
                    continue;
                };
                let Ok(territory) = TerritoryDef::from_wire(catalogs, &(*territory_id)) else {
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

        for (territory, placement) in &structure_setup {
            let structure = StructureId::new(placement.structure);
            if StructureDef::from_wire(catalogs, &(structure)).is_err() {
                errors.push(ValidateError::UnknownStructure(structure));
            }
            let Ok(territory_def) = TerritoryDef::from_wire(catalogs, &(*territory)) else {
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
}

fn collect_mergible_setup_errors(territory: TerritoryId, stacks: &openapi_gen::UnitStacks, catalogs: &Catalogs<'_>, errors: &mut Vec<ValidateError>) {
    for (i, stack) in stacks.iter().enumerate() {
        if let Some(cargo) = crate::domain::api::convert::wire_stack_cargo(stack) {
            collect_mergible_setup_errors(territory, cargo, catalogs, errors);
            let carrier_unit = crate::domain::api::convert::wire_stack_unit(stack);
            if let Ok(unit) = UnitDef::from_wire(catalogs, &(carrier_unit)) {
                if let Some(profile) = unit.cargo_profile() {
                    if !crate::domain::stack::wire_cargo_matches(profile, cargo) {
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

fn territory_kind(catalogs: &Catalogs<'_>, id: TerritoryId) -> Option<TerritoryKind> {
    match catalogs.territories.get(&id)? {
        Territory::TerritoryLand(_) => Some(TerritoryKind::Land),
        Territory::TerritorySea(_) => Some(TerritoryKind::Sea),
    }
}
