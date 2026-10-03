//! Open the local filesystem [`GameStore`](axis_store::GameStore) for CLI commands.

use std::path::PathBuf;
use std::sync::Arc;

use axis_store::{FsGameStore, GameStore};

/// Require `AXIS_GAME_STORE_DIR` and return `(root, store)`.
pub fn open_fs_store() -> Result<(PathBuf, FsGameStore), String> {
    let store_dir =
        std::env::var_os("AXIS_GAME_STORE_DIR").map(PathBuf::from).ok_or_else(|| "AXIS_GAME_STORE_DIR must be set (filesystem game store root)".to_string())?;
    let store = FsGameStore::new(&store_dir);
    Ok((store_dir, store))
}

/// Same as [`open_fs_store`], as `Arc<dyn GameStore>` for CRUD dispatch.
pub fn open_game_store() -> Result<Arc<dyn GameStore>, String> {
    let (_dir, store) = open_fs_store()?;
    Ok(Arc::new(store))
}
