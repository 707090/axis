//! Read-through hot cache for live [`GameEntry`] values (moka).

use std::env;
use std::sync::Arc;
use std::time::Duration;

use moka::future::Cache;
use tokio::sync::RwLock;
use uuid::Uuid;

use crate::game_entry::GameEntry;

/// Shared handle to a hot game; clone is cheap (`Arc`).
pub(crate) type SharedGameEntry = Arc<RwLock<GameEntry>>;

const DEFAULT_TTI_SECS: u64 = 3 * 60 * 60;
const DEFAULT_MAX_CAPACITY: u64 = 5000;
/// Tests: no TTI; capacity high enough that suites never size-evict.
#[cfg(test)]
const TEST_MAX_CAPACITY: u64 = 100_000;

/// In-memory working set of games backed by moka (TTI + max capacity in production).
#[derive(Clone)]
pub(crate) struct GameHotCache {
    inner: Cache<Uuid, SharedGameEntry>,
}

impl GameHotCache {
    pub(crate) fn from_env() -> Self {
        let max_capacity = env_u64("AXIS_GAME_CACHE_MAX_CAPACITY", DEFAULT_MAX_CAPACITY);
        let tti_secs = env_u64("AXIS_GAME_CACHE_TTI_SECS", DEFAULT_TTI_SECS);
        let inner = Cache::builder().max_capacity(max_capacity).time_to_idle(Duration::from_secs(tti_secs)).build();
        Self { inner }
    }

    #[cfg(test)]
    pub(crate) fn for_tests() -> Self {
        let inner = Cache::builder().max_capacity(TEST_MAX_CAPACITY).build();
        Self { inner }
    }

    pub(crate) async fn get(&self, id: Uuid) -> Option<SharedGameEntry> {
        self.inner.get(&id).await
    }

    pub(crate) fn contains_key(&self, id: Uuid) -> bool {
        self.inner.contains_key(&id)
    }

    pub(crate) async fn insert(&self, id: Uuid, entry: GameEntry) {
        self.inner.insert(id, Arc::new(RwLock::new(entry))).await;
    }

    pub(crate) async fn invalidate(&self, id: Uuid) {
        self.inner.invalidate(&id).await;
    }

    /// Ids currently resident in the hot cache (approximate; see moka `iter` docs).
    pub(crate) fn resident_ids(&self) -> Vec<Uuid> {
        self.inner.iter().map(|(id, _)| *id).collect()
    }

    /// Insert only if missing (race-safe with concurrent ensures). Returns the resident handle.
    pub(crate) async fn get_or_insert(&self, id: Uuid, entry: GameEntry) -> SharedGameEntry {
        self.inner.get_with(id, async { Arc::new(RwLock::new(entry)) }).await
    }

    #[cfg(test)]
    pub(crate) async fn clear(&self) {
        self.inner.invalidate_all();
        self.inner.run_pending_tasks().await;
    }
}

fn env_u64(name: &str, default: u64) -> u64 {
    match env::var(name) {
        Ok(raw) => raw.parse().unwrap_or_else(|_| {
            tracing::warn!(%name, %raw, %default, "invalid u64 env; using default");
            default
        }),
        Err(_) => default,
    }
}
