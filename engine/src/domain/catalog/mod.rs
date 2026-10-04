pub mod catalogs;
mod defs;
pub mod ids;
mod resolved;
mod strings;

pub use catalogs::Catalogs;
pub use defs::{AllianceDef, PowerDef, StructureDef, TechDef, TerritoryDef, UnitDef};
pub use ids::{AllianceId, PowerId, StructureId, TechId, TerritoryId, UnitId};
pub use resolved::CatalogResolved;
pub use strings::{CatalogStringMaps, CatalogStrings, GameConfigStrings, GameConfigStringsLoadError, NamedEntry};

#[cfg(any(test, feature = "test-support"))]
pub mod test;
