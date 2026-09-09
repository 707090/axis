use super::{CatalogResolved, Catalogs, PowerDef, PowerId, StructureDef, StructureId, TerritoryDef, TerritoryId, UnitDef, UnitId};

pub fn unit_name(catalogs: &Catalogs, id: UnitId) -> String {
    UnitDef::from_wire(&catalogs, &(id)).map(|unit| unit.name.to_string()).unwrap_or_else(|_| format!("unit {id}"))
}

pub fn territory_name(catalogs: &Catalogs, id: TerritoryId) -> String {
    TerritoryDef::from_wire(&catalogs, &(id)).map(|territory| territory.name.to_string()).unwrap_or_else(|_| format!("territory {id}"))
}

pub fn power_name(catalogs: &Catalogs, id: PowerId) -> String {
    PowerDef::from_wire(&catalogs, &(id)).map(|power| power.name.to_string()).unwrap_or_else(|_| format!("power {id}"))
}

pub fn structure_name(catalogs: &Catalogs, id: StructureId) -> String {
    StructureDef::from_wire(&catalogs, &(id)).map(|structure| structure.name.to_string()).unwrap_or_else(|_| format!("structure {id}"))
}
