use super::Catalogs;
use crate::domain::ruleset::ValidateError;

/// Wire ↔ domain conversion for types whose own wire (de)serialization still needs catalog
/// lookups (unlike the fully owned catalog entries in `defs.rs`, which convert via `from_api`/
/// `to_api` instead).
///
/// Implement on the resolved type with `Output = Self`. `from_wire` looks up catalog
/// entries / validates ids; `to_wire` encodes ids (and nested payloads) back to wire.
pub trait CatalogResolved: Sized {
    type Input;
    type Output;

    fn from_wire(catalogs: &Catalogs, input: &Self::Input) -> Result<Self::Output, ValidateError>;
    fn to_wire(catalogs: &Catalogs, output: &Self::Output) -> Self::Input;

    /// Like [`from_wire`], but panics on failure.
    ///
    /// Use when the id is already known to belong to the catalog (engine-originated or
    /// previously resolved).
    fn expect_from_wire(catalogs: &Catalogs, input: &Self::Input) -> Self::Output {
        Self::from_wire(&catalogs, input).unwrap_or_else(|err| panic!("{err}"))
    }
}
