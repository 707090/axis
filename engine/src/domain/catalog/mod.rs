pub mod catalogs;
mod defs;
pub mod ids;
mod resolved;
mod strings;
mod validate;

pub use catalogs::Catalogs;
pub use defs::{AllianceDef, PowerDef, StructureDef, TerritoryDef, UnitDef};
pub use ids::{AllianceId, PowerId, StructureId, TerritoryId, UnitId};
pub use resolved::CatalogResolved;
pub use strings::{CatalogStringMaps, CatalogStrings, GameConfigStrings, GameConfigStringsLoadError, NamedEntry};

#[cfg(any(test, feature = "test-support"))]
pub mod test;
