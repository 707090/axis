//! Generic read-through cache: handlers talk to the cache; the cache owns load/save/delete.

mod game;

use std::hash::Hash;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use moka::future::Cache;
use tokio::sync::RwLock;

pub(crate) use game::GameBackend;

/// Shared handle to a cached entity; clone is cheap (`Arc`).
pub(crate) type Shared<V> = Arc<RwLock<V>>;

/// Durable typed store behind a [`ReadThroughCache`].
#[async_trait]
pub(crate) trait EntityBackend: Send + Sync {
    type Key: Hash + Eq + Clone + Send + Sync + 'static;
    type Value: Send + Sync + 'static;

    async fn load(&self, key: &Self::Key) -> Result<Option<Self::Value>, String>;
    async fn save(&self, key: &Self::Key, value: &Self::Value) -> Result<(), String>;
    async fn delete(&self, key: &Self::Key) -> Result<(), String>;
    async fn list_keys(&self) -> Result<Vec<Self::Key>, String>;
}

/// Moka-backed read-through / write-through cache over an [`EntityBackend`].
#[derive(Clone)]
pub(crate) struct ReadThroughCache<B: EntityBackend> {
    inner: Cache<B::Key, Shared<B::Value>>,
    backend: Arc<B>,
}

impl<B: EntityBackend + 'static> ReadThroughCache<B> {
    pub(crate) fn new(backend: Arc<B>, max_capacity: u64, time_to_idle: Option<Duration>) -> Self {
        let mut builder = Cache::builder().max_capacity(max_capacity);
        if let Some(tti) = time_to_idle {
            builder = builder.time_to_idle(tti);
        }
        Self {
            inner: builder.build(),
            backend,
        }
    }

    #[allow(dead_code)] // used when lobby entities share this cache surface
    pub(crate) fn backend(&self) -> &Arc<B> {
        &self.backend
    }

    /// Read-through: return a resident handle, loading from the backend on miss.
    pub(crate) async fn get(&self, key: B::Key) -> Result<Option<Shared<B::Value>>, String> {
        match self
            .inner
            .try_get_with(key.clone(), async {
                match self.backend.load(&key).await {
                    Ok(Some(value)) => Ok(Arc::new(RwLock::new(value))),
                    Ok(None) => Err(LoadError::NotFound),
                    Err(err) => Err(LoadError::Failed(err)),
                }
            })
            .await
        {
            Ok(shared) => Ok(Some(shared)),
            Err(err) => match err.as_ref() {
                LoadError::NotFound => Ok(None),
                LoadError::Failed(message) => Err(message.clone()),
            },
        }
    }

    /// Write-through create/replace: persist then insert into the hot cache.
    pub(crate) async fn insert(&self, key: B::Key, value: B::Value) -> Result<(), String> {
        self.backend.save(&key, &value).await?;
        self.inner.insert(key, Arc::new(RwLock::new(value))).await;
        Ok(())
    }

    /// Persist the current value (entity already mutated in the hot cache).
    pub(crate) async fn save(&self, key: &B::Key, value: &B::Value) -> Result<(), String> {
        self.backend.save(key, value).await
    }

    /// Delete from the backend and drop the hot entry. Returns false if neither had the key.
    pub(crate) async fn remove(&self, key: &B::Key) -> Result<bool, String> {
        let had_mem = self.inner.contains_key(key);
        let had_store = self.backend.load(key).await?.is_some();
        if !had_mem && !had_store {
            return Ok(false);
        }
        self.backend.delete(key).await?;
        self.inner.invalidate(key).await;
        Ok(true)
    }

    /// Drop the hot entry without touching the backend (e.g. after a failed save).
    pub(crate) async fn invalidate_local(&self, key: &B::Key) {
        self.inner.invalidate(key).await;
    }

    /// Reset idle timer without requiring a load (WS ping / subscribe).
    pub(crate) async fn touch(&self, key: &B::Key) {
        let _ = self.inner.get(key).await;
    }

    pub(crate) fn resident_keys(&self) -> Vec<B::Key> {
        self.inner.iter().map(|(key, _)| (*key).clone()).collect()
    }

    pub(crate) async fn list_keys(&self) -> Result<Vec<B::Key>, String> {
        self.backend.list_keys().await
    }
}

#[derive(Debug)]
enum LoadError {
    NotFound,
    Failed(String),
}

#[cfg(test)]
mod test {
    use super::*;
    use std::collections::HashMap;
    use tokio::sync::Mutex;

    const TEST_MAX_CAPACITY: u64 = 100_000;

    impl<B: EntityBackend + 'static> ReadThroughCache<B> {
        pub(crate) fn for_tests(backend: Arc<B>) -> Self {
            Self::new(backend, TEST_MAX_CAPACITY, None)
        }

        pub(crate) async fn clear(&self) {
            self.inner.invalidate_all();
            self.inner.run_pending_tasks().await;
        }

        pub(crate) fn contains_key(&self, key: &B::Key) -> bool {
            self.inner.contains_key(key)
        }
    }

    struct MemoryBackend {
        values: Mutex<HashMap<u64, String>>,
    }

    impl MemoryBackend {
        fn new() -> Self {
            Self {
                values: Mutex::new(HashMap::new()),
            }
        }
    }

    #[async_trait]
    impl EntityBackend for MemoryBackend {
        type Key = u64;
        type Value = String;

        async fn load(&self, key: &u64) -> Result<Option<String>, String> {
            Ok(self.values.lock().await.get(key).cloned())
        }

        async fn save(&self, key: &u64, value: &String) -> Result<(), String> {
            self.values.lock().await.insert(*key, value.clone());
            Ok(())
        }

        async fn delete(&self, key: &u64) -> Result<(), String> {
            self.values.lock().await.remove(key);
            Ok(())
        }

        async fn list_keys(&self) -> Result<Vec<u64>, String> {
            Ok(self.values.lock().await.keys().copied().collect())
        }
    }

    #[tokio::test]
    async fn touch_resets_time_to_idle() {
        let tti = Duration::from_millis(200);
        let cache = ReadThroughCache::new(Arc::new(MemoryBackend::new()), 10, Some(tti));
        cache.insert(1, "keep".into()).await.expect("insert");
        assert!(cache.contains_key(&1));

        for _ in 0..3 {
            tokio::time::sleep(tti / 2).await;
            cache.touch(&1).await;
        }
        cache.inner.run_pending_tasks().await;
        assert!(cache.contains_key(&1), "touch should keep the entry past one TTI window");

        tokio::time::sleep(tti + Duration::from_millis(100)).await;
        cache.inner.run_pending_tasks().await;
        assert!(!cache.contains_key(&1), "entry should expire after idle exceeds TTI");
    }
}
