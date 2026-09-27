use super::{AllianceId, CatalogStrings, PowerId, StructureId, TerritoryId, UnitId};

pub fn unit_name(strings: &CatalogStrings, id: UnitId) -> String {
    strings.unit_name(id)
}

pub fn territory_name(strings: &CatalogStrings, id: TerritoryId) -> String {
    strings.territory_name(id)
}

pub fn power_name(strings: &CatalogStrings, id: PowerId) -> String {
    strings.power_name(id)
}

pub fn structure_name(strings: &CatalogStrings, id: StructureId) -> String {
    strings.structure_name(id)
}

pub fn alliance_name(strings: &CatalogStrings, id: AllianceId) -> String {
    strings.alliance_name(id)
}
