//! Open a [`GameStore`](axis_store::GameStore) for CLI commands (`--store fs|tigris`).

use std::path::PathBuf;
use std::sync::Arc;

use axis_store::{FsGameStore, GameStore, S3GameStore};
use clap::ValueEnum;

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum StoreKind {
    /// Filesystem store under `AXIS_GAME_STORE_DIR`.
    Fs,
    /// Tigris / S3 via `BUCKET_NAME` / `AWS_*` env (same as the Fly app).
    Tigris,
}

pub struct OpenedStore {
    pub store: Arc<dyn GameStore>,
    /// Path for `fs`, or `tigris:<bucket>` for Tigris.
    pub label: String,
}

/// Open the store selected by `--store`. Fail hard if required env is missing (no memory fallback).
pub fn open_game_store(kind: StoreKind) -> Result<OpenedStore, String> {
    match kind {
        StoreKind::Fs => {
            let store_dir =
                std::env::var_os("AXIS_GAME_STORE_DIR").map(PathBuf::from).ok_or_else(|| "AXIS_GAME_STORE_DIR must be set for --store fs".to_string())?;
            let label = store_dir.display().to_string();
            Ok(OpenedStore {
                store: Arc::new(FsGameStore::new(&store_dir)),
                label,
            })
        }
        StoreKind::Tigris => {
            let bucket = std::env::var("BUCKET_NAME")
                .or_else(|_| std::env::var("AWS_BUCKET_NAME"))
                .map_err(|_| "BUCKET_NAME or AWS_BUCKET_NAME is required for --store tigris".to_string())?;
            let store = S3GameStore::from_env()?;
            Ok(OpenedStore {
                store: Arc::new(store),
                label: format!("tigris:{bucket}"),
            })
        }
    }
}
