use super::{CatalogStrings, NamedEntry};

impl NamedEntry {
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            abbrev: None,
        }
    }
}

impl CatalogStrings {
    pub fn insert_alliance(&mut self, id: u16, name: impl Into<String>) {
        self.catalogs.alliances.additional_properties.insert(id.to_string(), NamedEntry::named(name));
    }

    pub fn insert_power(&mut self, id: u16, name: impl Into<String>) {
        self.catalogs.powers.additional_properties.insert(id.to_string(), NamedEntry::named(name));
    }

    pub fn insert_unit(&mut self, id: u16, name: impl Into<String>) {
        self.catalogs.units.additional_properties.insert(id.to_string(), NamedEntry::named(name));
    }

    pub fn insert_territory(&mut self, id: u16, name: impl Into<String>) {
        self.catalogs.territories.additional_properties.insert(id.to_string(), NamedEntry::named(name));
    }

    pub fn insert_structure(&mut self, id: u16, name: impl Into<String>) {
        self.catalogs.structures.additional_properties.insert(id.to_string(), NamedEntry::named(name));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::openapi_gen::Territory;
    use crate::domain::catalog::Catalogs;
    use crate::domain::catalog::catalogs::test::{UNIT_INFANTRY, alliances_axis_allies, powers_red_blue};
    use crate::domain::catalog::ids::test::RED;
    use crate::domain::ruleset::ValidateError;
    use std::collections::BTreeMap;

    #[test]
    fn validate_rejects_duplicate_power_names() {
        use crate::domain::catalog::{StructureId, TerritoryId, UnitId};
        let alliances = alliances_axis_allies();
        let powers = powers_red_blue();
        let units = BTreeMap::from([(UnitId::new(0), UNIT_INFANTRY.clone())]);
        let territories = BTreeMap::from([(TerritoryId::new(0), Territory::land(1, RED))]);
        let structures = BTreeMap::<StructureId, crate::domain::api::openapi_gen::Structure>::new();
        let catalogs = Catalogs::from_maps(&alliances, &powers, &units, &territories, &structures).expect("catalogs");
        let mut strings = CatalogStrings::default();
        strings.insert_alliance(0, "Axis");
        strings.insert_alliance(1, "Allies");
        strings.insert_power(0, "Red");
        strings.insert_power(1, "Red");
        strings.insert_unit(0, "Infantry");
        strings.insert_territory(0, "Home");
        let errors = strings.validate_against(&catalogs).unwrap_err();
        assert!(errors.iter().any(|e| matches!(e, ValidateError::DuplicateName { .. })));
    }

    #[test]
    fn retain_for_catalogs_drops_orphan_entries() {
        use crate::domain::catalog::{StructureId, TerritoryId, UnitId};
        let alliances = alliances_axis_allies();
        let powers = powers_red_blue();
        let units = BTreeMap::from([(UnitId::new(0), UNIT_INFANTRY.clone())]);
        let territories = BTreeMap::from([(TerritoryId::new(0), Territory::land(1, RED))]);
        let structures = BTreeMap::<StructureId, crate::domain::api::openapi_gen::Structure>::new();
        let catalogs = Catalogs::from_maps(&alliances, &powers, &units, &territories, &structures).expect("catalogs");
        let mut strings = CatalogStrings::default();
        strings.insert_alliance(0, "Axis");
        strings.insert_alliance(1, "Allies");
        strings.insert_alliance(9, "Orphan Alliance");
        strings.insert_power(0, "Red");
        strings.insert_power(1, "Blue");
        strings.insert_unit(0, "Infantry");
        strings.insert_territory(0, "Home");
        strings.insert_territory(99, "Ghost");
        strings.retain_for_catalogs(&catalogs);
        strings.validate_against(&catalogs).expect("orphans dropped");
        assert!(!strings.catalogs.alliances.additional_properties.contains_key("9"));
        assert!(!strings.catalogs.territories.additional_properties.contains_key("99"));
    }
}
