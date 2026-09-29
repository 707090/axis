pub mod catalogs;
mod defs;
mod display;
pub mod ids;
mod resolved;
mod strings;
mod validate;

pub use catalogs::Catalogs;
pub use defs::{AllianceDef, PowerDef, StructureDef, TerritoryDef, UnitDef};
pub use display::{alliance_name, power_name, structure_name, territory_name, unit_name};
pub use ids::{AllianceId, PowerId, StructureId, TerritoryId, UnitId};
pub use resolved::CatalogResolved;
pub use strings::{CatalogStringMaps, CatalogStrings, GameConfigStrings, GameConfigStringsLoadError, NamedEntry};
