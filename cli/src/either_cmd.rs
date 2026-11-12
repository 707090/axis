//! Clap-friendly `Either` that flattens two [`Subcommand`] enums into one parent.

use clap::Subcommand;

/// Left/right subcommand either. Variants are flattened so `game list` and `game replay`
/// both appear as direct subcommands of `game`.
#[derive(Debug, Subcommand)]
pub enum Either<L, R>
where
    L: Subcommand,
    R: Subcommand,
{
    #[command(flatten)]
    Left(L),
    #[command(flatten)]
    Right(R),
}
