use super::Catalogs;
use crate::domain::ruleset::ValidateError;

/// Wire ↔ catalog-resolved conversion for types that borrow into [`Catalogs`].
///
/// Implement on the resolved type with `Output = Self`. `from_wire` looks up catalog
/// entries / validates ids; `to_wire` encodes ids (and nested payloads) back to wire.
pub trait CatalogResolved<'a>: Sized {
    type Input;
    type Output;

    fn from_wire(catalogs: &Catalogs<'a>, input: &Self::Input) -> Result<Self::Output, ValidateError>;
    fn to_wire(catalogs: &Catalogs<'a>, output: &Self::Output) -> Self::Input;

    /// Like [`from_wire`], but panics on failure.
    ///
    /// Use when the id is already known to belong to the catalog (engine-originated or
    /// previously resolved).
    fn expect_from_wire(catalogs: &Catalogs<'a>, input: &Self::Input) -> Self::Output {
        Self::from_wire(&catalogs, input).unwrap_or_else(|err| panic!("{err}"))
    }
}
