use super::Catalogs;
use crate::domain::ruleset::ValidateError;

/// Wire ↔ catalog-resolved conversion for types that borrow into [`Catalogs`].
///
/// Implement on the resolved type with `Output = Self`. `from_wire` looks up catalog
/// entries / validates ids; `to_wire` encodes ids (and nested payloads) back to wire.
pub trait CatalogResolved<'a>: Sized {
    type Input;
    type Output;

    fn from_wire(catalogs: &'a Catalogs, input: &Self::Input) -> Result<Self::Output, ValidateError>;
    fn to_wire(catalogs: &Catalogs, output: &Self::Output) -> Self::Input;
}
