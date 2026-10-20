//! CLI `--store` flag → shared [`axis_store::open_store`].

use axis_store::{OpenedStore, StoreKind as AxisStoreKind, open_store};
use clap::ValueEnum;

/// Clap-facing store kinds for `--store` (no `memory` — CLI CRUD/scenarios need a durable backend).
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum StoreKind {
    /// Filesystem store under `AXIS_GAME_STORE_DIR`.
    Fs,
    /// Tigris / S3 via `BUCKET_NAME` / `AWS_*` env (same as the Fly app).
    Tigris,
}

impl From<StoreKind> for AxisStoreKind {
    fn from(kind: StoreKind) -> Self {
        match kind {
            StoreKind::Fs => Self::Fs,
            StoreKind::Tigris => Self::Tigris,
        }
    }
}

/// Open the store selected by `--store`. Fail hard if required env is missing (no auto-fallback).
pub fn open_game_store(kind: StoreKind) -> Result<OpenedStore, String> {
    open_store(kind.into())
}
