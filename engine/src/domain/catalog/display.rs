use super::{Catalogs, PowerId, StructureId, TerritoryId, UnitId};

pub fn unit_name(catalogs: &Catalogs, id: UnitId) -> String {
    catalogs.unit(id).map(|unit| unit.name.to_string()).unwrap_or_else(|_| format!("unit {id}"))
}

pub fn territory_name(catalogs: &Catalogs, id: TerritoryId) -> String {
    catalogs.territory(id).map(|territory| territory.name.to_string()).unwrap_or_else(|_| format!("territory {id}"))
}

pub fn power_name(catalogs: &Catalogs, id: PowerId) -> String {
    catalogs.power(id).map(|power| power.name.to_string()).unwrap_or_else(|_| format!("power {id}"))
}

pub fn structure_name(catalogs: &Catalogs, id: StructureId) -> String {
    catalogs.structure(id).map(|structure| structure.name.to_string()).unwrap_or_else(|_| format!("structure {id}"))
}
