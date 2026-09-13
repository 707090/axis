//! Tigris / S3-compatible game store via `rust-s3`.

use async_trait::async_trait;
use s3::Bucket;
use s3::creds::Credentials;
use s3::region::Region;
use uuid::Uuid;

use super::GameStore;
use super::record::{PersistedGame, object_key};
use super::validate_blob_key;

#[derive(Clone, Debug)]
pub struct S3GameStore {
    bucket: Box<Bucket>,
}

impl S3GameStore {
    pub fn new(bucket: Bucket) -> Self {
        Self { bucket: Box::new(bucket) }
    }

    pub fn from_env() -> Result<Self, String> {
        let bucket_name = std::env::var("BUCKET_NAME")
            .or_else(|_| std::env::var("AWS_BUCKET_NAME"))
            .map_err(|_| "BUCKET_NAME or AWS_BUCKET_NAME is required for S3 game store".to_string())?;

        let access_key = std::env::var("AWS_ACCESS_KEY_ID").map_err(|_| "AWS_ACCESS_KEY_ID is required".to_string())?;
        let secret_key = std::env::var("AWS_SECRET_ACCESS_KEY").map_err(|_| "AWS_SECRET_ACCESS_KEY is required".to_string())?;
        let endpoint = std::env::var("AWS_ENDPOINT_URL_S3").unwrap_or_else(|_| "https://t3.storage.dev".to_string());
        let region_name = std::env::var("AWS_REGION").unwrap_or_else(|_| "auto".to_string());

        let region = Region::Custom { region: region_name, endpoint };
        let credentials = Credentials::new(Some(&access_key), Some(&secret_key), None, None, None).map_err(|err| format!("invalid S3 credentials: {err}"))?;

        let mut bucket = Bucket::new(&bucket_name, region, credentials).map_err(|err| format!("failed to create S3 bucket client: {err}"))?;
        // Tigris / many S3-compatible APIs expect path-style addressing.
        bucket = bucket.with_path_style();
        Ok(Self::new(*bucket))
    }
}

#[async_trait]
impl GameStore for S3GameStore {
    async fn put(&self, game: &PersistedGame) -> Result<(), String> {
        let id = game.parse_id()?;
        let key = object_key(id);
        let json = serde_json::to_vec(game).map_err(|err| format!("failed to serialize game: {err}"))?;
        let response = self.bucket.put_object_with_content_type(&key, &json, "application/json").await.map_err(|err| format!("S3 put_object {key}: {err}"))?;
        if response.status_code() >= 300 {
            return Err(format!("S3 put_object {key}: HTTP {}", response.status_code()));
        }
        Ok(())
    }

    async fn get(&self, id: Uuid) -> Result<Option<PersistedGame>, String> {
        let key = object_key(id);
        match self.bucket.get_object(&key).await {
            Ok(response) => {
                if response.status_code() == 404 {
                    return Ok(None);
                }
                if response.status_code() >= 300 {
                    return Err(format!("S3 get_object {key}: HTTP {}", response.status_code()));
                }
                let game: PersistedGame = serde_json::from_slice(response.as_slice()).map_err(|err| format!("failed to parse S3 object {key}: {err}"))?;
                Ok(Some(game))
            }
            Err(err) => {
                let msg = err.to_string();
                if msg.contains("404") || msg.contains("NoSuchKey") || msg.contains("Not Found") {
                    return Ok(None);
                }
                Err(format!("S3 get_object {key}: {err}"))
            }
        }
    }

    async fn delete(&self, id: Uuid) -> Result<(), String> {
        let key = object_key(id);
        let response = self.bucket.delete_object(&key).await.map_err(|err| format!("S3 delete_object {key}: {err}"))?;
        if response.status_code() >= 300 && response.status_code() != 404 {
            return Err(format!("S3 delete_object {key}: HTTP {}", response.status_code()));
        }
        Ok(())
    }

    async fn list_ids(&self) -> Result<Vec<Uuid>, String> {
        let listed = self.bucket.list("games/".to_string(), None).await.map_err(|err| format!("S3 list games/: {err}"))?;
        let mut ids = Vec::new();
        for page in listed {
            for object in page.contents {
                let Some(name) = object.key.strip_prefix("games/") else {
                    continue;
                };
                let Some(stem) = name.strip_suffix(".json") else {
                    continue;
                };
                if let Ok(id) = Uuid::parse_str(stem) {
                    ids.push(id);
                }
            }
        }
        Ok(ids)
    }

    async fn put_bytes(&self, key: &str, bytes: &[u8]) -> Result<(), String> {
        validate_blob_key(key)?;
        let response = self.bucket.put_object_with_content_type(key, bytes, "application/json").await.map_err(|err| format!("S3 put_object {key}: {err}"))?;
        if response.status_code() >= 300 {
            return Err(format!("S3 put_object {key}: HTTP {}", response.status_code()));
        }
        Ok(())
    }

    async fn get_bytes(&self, key: &str) -> Result<Option<Vec<u8>>, String> {
        validate_blob_key(key)?;
        match self.bucket.get_object(key).await {
            Ok(response) => {
                if response.status_code() == 404 {
                    return Ok(None);
                }
                if response.status_code() >= 300 {
                    return Err(format!("S3 get_object {key}: HTTP {}", response.status_code()));
                }
                Ok(Some(response.as_slice().to_vec()))
            }
            Err(err) => {
                let msg = err.to_string();
                if msg.contains("404") || msg.contains("NoSuchKey") || msg.contains("Not Found") {
                    return Ok(None);
                }
                Err(format!("S3 get_object {key}: {err}"))
            }
        }
    }

    async fn delete_bytes(&self, key: &str) -> Result<(), String> {
        validate_blob_key(key)?;
        let response = self.bucket.delete_object(key).await.map_err(|err| format!("S3 delete_object {key}: {err}"))?;
        if response.status_code() >= 300 && response.status_code() != 404 {
            return Err(format!("S3 delete_object {key}: HTTP {}", response.status_code()));
        }
        Ok(())
    }

    async fn list_keys(&self, prefix: &str) -> Result<Vec<String>, String> {
        let listed = self.bucket.list(prefix.to_string(), None).await.map_err(|err| format!("S3 list {prefix}: {err}"))?;
        let mut keys = Vec::new();
        for page in listed {
            for object in page.contents {
                if object.key.starts_with(prefix) && !object.key.ends_with(".tmp") {
                    keys.push(object.key);
                }
            }
        }
        Ok(keys)
    }
}
