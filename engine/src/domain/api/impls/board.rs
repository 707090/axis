//! Validation for OpenAPI board / rules / setup wire types.

use std::collections::{BTreeMap, BTreeSet};

use super::super::openapi_gen::{self, TerritoryKind};
use crate::domain::catalog::{AllianceId, StructureId, TerritoryId};
use crate::domain::rules::Rules;
use crate::domain::rules::{CatalogKind, ValidateError};

impl openapi_gen::Board {
    /// Validate edges and canals against `rules` (unknown ids, shape, adjacency, kinds).
    pub fn validate(&self, rules: &Rules) -> Vec<ValidateError> {
        let mut errors = Vec::new();
        errors.extend(self.validate_edges(rules));
        errors.extend(self.validate_canals(rules));
        errors
    }

    fn validate_edges(&self, rules: &Rules) -> Vec<ValidateError> {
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
            if !rules.board.territories.contains_key(&a) {
                errors.push(ValidateError::UnknownTerritory(a));
            }
            if !rules.board.territories.contains_key(&b) {
                errors.push(ValidateError::UnknownTerritory(b));
            }
            let (a, b) = if a <= b { (a, b) } else { (b, a) };
            if !seen.insert((a, b)) {
                errors.push(ValidateError::DuplicateConnection { a, b });
            }
        }
        errors
    }

    fn validate_canals(&self, rules: &Rules) -> Vec<ValidateError> {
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
                match territory_kind(rules, controller) {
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
                match territory_kind(rules, endpoint) {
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

impl openapi_gen::Rules {
    /// Validate board topology and victory goals against `rules`.
    pub fn validate(&self, rules: &Rules) -> Result<(), Vec<ValidateError>> {
        let mut errors = Vec::new();
        errors.extend(self.board.validate(rules));
        errors.extend(self.validate_victory(rules));
        if errors.is_empty() { Ok(()) } else { Err(errors) }
    }

    fn validate_victory(&self, rules: &Rules) -> Vec<ValidateError> {
        let mut errors = Vec::new();
        let mut goals = BTreeSet::new();
        for (key, goal) in &self.victory.alliances.additional_properties {
            let Ok(id) = key.parse::<u16>() else {
                errors.push(ValidateError::InvalidVictoryAllianceKey(key.clone()));
                continue;
            };
            let alliance = AllianceId::new(id);
            if rules.alliances.get(&alliance).is_none() {
                errors.push(ValidateError::UnknownAllianceId(alliance));
            }
            if goal.any.is_empty() {
                errors.push(ValidateError::EmptyVictoryAny { alliance });
            }
            for alt in &goal.any {
                if alt.all.is_empty() {
                    errors.push(ValidateError::EmptyVictoryAll { alliance });
                }
                for req in &alt.all {
                    errors.extend(validate_control_requirement(alliance, req, rules));
                }
            }
            goals.insert(alliance);
        }
        if goals.is_empty() {
            errors.push(ValidateError::EmptyVictory);
            return errors;
        }
        for alliance in rules.iter_alliances() {
            if !goals.contains(&alliance) {
                errors.push(ValidateError::MissingVictoryGoal { alliance });
            }
        }
        errors
    }
}

fn validate_control_requirement(alliance: AllianceId, req: &openapi_gen::VictoryRequirement, rules: &Rules) -> Vec<ValidateError> {
    let mut errors = Vec::new();
    let control = &req.control;
    if control.territories.is_empty() {
        errors.push(ValidateError::EmptyVictoryControlTerritories { alliance });
        return errors;
    }
    let mut seen = BTreeSet::new();
    for &raw in &control.territories {
        let territory = TerritoryId::new(raw);
        if !seen.insert(territory) {
            errors.push(ValidateError::DuplicateVictoryControlTerritory { alliance, territory });
        }
        if rules.territory(territory).is_none() {
            errors.push(ValidateError::UnknownTerritory(territory));
        }
    }
    let Ok(at_least) = u16::try_from(control.at_least) else {
        errors.push(ValidateError::InvalidVictoryControlAtLeast(control.at_least));
        return errors;
    };
    if at_least == 0 {
        errors.push(ValidateError::ZeroVictoryControlAtLeast { alliance });
    }
    // `at_least` may exceed `territories.len()` (never satisfiable) — useful for test fixtures.
    errors
}

impl openapi_gen::Setup {
    /// Wire-form setup checks (mergible stacks, unknown ids, domain, structure placement).
    pub fn validate(&self, rules: &Rules) -> Result<(), Vec<ValidateError>> {
        let mut errors = Vec::new();
        let mut unit_setup = BTreeMap::new();
        for (key, stacks) in &self.units.additional_properties {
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
        for (key, placement) in &self.structures.additional_properties {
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
            collect_mergible_setup_errors(*territory_id, stacks, rules, &mut errors);
            for stack in stacks.iter() {
                if crate::domain::api::convert::wire_stack_count(stack) == 0 {
                    errors.push(ValidateError::ZeroStackCount {
                        territory: *territory_id,
                        stack: stack.as_ref().clone(),
                    });
                }
                let power = crate::domain::api::convert::wire_stack_power(stack);
                if rules.try_power(power).is_err() {
                    errors.push(ValidateError::UnknownPower(power));
                }
                let unit_id = crate::domain::api::convert::wire_stack_unit(stack);
                let Some(unit) = rules.unit(unit_id) else {
                    errors.push(ValidateError::UnknownUnit(unit_id));
                    continue;
                };
                let Ok(territory) = rules.try_territory(*territory_id).map(|t| t.clone()) else {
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
            if rules.structure(structure).is_none() {
                errors.push(ValidateError::UnknownStructure(structure));
            }
            let Ok(territory_def) = rules.try_territory(*territory).map(|t| t.clone()) else {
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

        if errors.is_empty() { Ok(()) } else { Err(errors) }
    }
}

fn collect_mergible_setup_errors(territory: TerritoryId, stacks: &openapi_gen::UnitStacks, rules: &Rules, errors: &mut Vec<ValidateError>) {
    for (i, stack) in stacks.iter().enumerate() {
        if let Some(cargo) = crate::domain::api::convert::wire_stack_cargo(stack) {
            collect_mergible_setup_errors(territory, cargo, rules, errors);
            let carrier_unit = crate::domain::api::convert::wire_stack_unit(stack);
            if let Some(unit) = rules.unit(carrier_unit) {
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

fn territory_kind(rules: &Rules, id: TerritoryId) -> Option<TerritoryKind> {
    Some(rules.board.territories.get(&id)?.kind)
}
