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
