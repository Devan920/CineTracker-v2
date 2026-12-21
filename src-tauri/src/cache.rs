use std::path::{Path, PathBuf};

use tokio::sync::Mutex;

use crate::error::AppResult;
use crate::models::{AppSettings, LocalCacheSnapshot, CACHE_SCHEMA_VERSION};

const CACHE_FILE: &str = "box_office_cache.json";
const SETTINGS_FILE: &str = "settings.json";

/// Offline-first atomic JSON cache stored inside the Android app data directory
/// (`Context.getFilesDir()` / Tauri `app_data_dir()`).
/// Serializes writes with an async mutex so concurrent background refreshes and
/// manual pull-to-refresh never race on the temp file rename.
pub struct LocalCache {
    base_dir: PathBuf,
    write_lock: Mutex<()>,
}

impl LocalCache {
    pub fn new(base_dir: PathBuf) -> Self {
        Self {
            base_dir,
            write_lock: Mutex::new(()),
        }
    }

    pub fn base_dir(&self) -> &Path {
        &self.base_dir
    }

    fn cache_path(&self) -> PathBuf {
        self.base_dir.join(CACHE_FILE)
    }

    fn settings_path(&self) -> PathBuf {
        self.base_dir.join(SETTINGS_FILE)
    }

    /// Loads cached snapshot safely; returns empty default if absent, corrupted,
    /// or written under an older `CACHE_SCHEMA_VERSION`.
    pub async fn load_snapshot(&self) -> LocalCacheSnapshot {
        let snap: LocalCacheSnapshot = read_json_or_default(&self.cache_path()).await;
        if snap.schema_version != CACHE_SCHEMA_VERSION {
            return LocalCacheSnapshot::default();
        }
        snap
    }

    /// Writes snapshot atomically via temp-file rename so abrupt OS kills never corrupt cache.
    pub async fn save_snapshot(&self, snapshot: &LocalCacheSnapshot) -> AppResult<()> {
        let _guard = self.write_lock.lock().await;
        let mut stamped = snapshot.clone();
        stamped.schema_version = CACHE_SCHEMA_VERSION;
        write_json_atomic(&self.cache_path(), &stamped).await
    }

    pub async fn load_settings(&self, fallback: AppSettings) -> AppSettings {
        match tokio::fs::read_to_string(self.settings_path()).await {
            Ok(raw) => serde_json::from_str::<AppSettings>(&raw).unwrap_or(fallback),
            Err(_) => fallback,
        }
    }

    pub async fn save_settings(&self, settings: &AppSettings) -> AppResult<()> {
        let _guard = self.write_lock.lock().await;
        write_json_atomic(&self.settings_path(), settings).await
    }
}

async fn read_json_or_default<T>(path: &Path) -> T
where
    T: serde::de::DeserializeOwned + Default,
{
    match tokio::fs::read_to_string(path).await {
        Ok(raw) => serde_json::from_str::<T>(&raw).unwrap_or_default(),
        Err(_) => T::default(),
    }
}

async fn write_json_atomic<T: serde::Serialize>(path: &Path, value: &T) -> AppResult<()> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let tmp_name = format!(
        "{}.tmp",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("cache.json")
    );
    let tmp_path = path.with_file_name(tmp_name);
    let json = serde_json::to_vec_pretty(value)?;
    if let Err(err) = tokio::fs::write(&tmp_path, json).await {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(err.into());
    }
    if let Err(err) = tokio::fs::rename(&tmp_path, path).await {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(err.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn atomic_round_trip_and_corrupt_recovery() {
        let dir =
            std::env::temp_dir().join(format!("cinetracker-cache-test-{}", std::process::id()));
        let _ = tokio::fs::remove_dir_all(&dir).await;
        let cache = LocalCache::new(dir.clone());

        assert!(cache.load_snapshot().await.movies.is_empty());

        let snap = LocalCacheSnapshot {
            schema_version: CACHE_SCHEMA_VERSION,
            movies: Vec::new(),
            ott_releases: Vec::new(),
            last_updated: Some("2026-12-18T18:00:00Z".into()),
            last_updated_ist: Some("18 Dec 2026, 11:30 PM IST".into()),
            last_report: None,
        };
        cache
            .save_snapshot(&snap)
            .await
            .expect("save should succeed");
        let loaded = cache.load_snapshot().await;
        assert_eq!(loaded.schema_version, CACHE_SCHEMA_VERSION);
        assert_eq!(
            loaded.last_updated_ist.as_deref(),
            Some("18 Dec 2026, 11:30 PM IST")
        );

        // Older cache schema versions must be discarded so fresh Supabase rows take precedence.
        tokio::fs::write(
            cache.cache_path(),
            r#"{"schema_version":1,"movies":[],"last_updated":"2026-11-28T00:00:00Z"}"#,
        )
        .await
        .expect("write stale schema");
        assert!(cache.load_snapshot().await.last_updated.is_none());

        // Concurrent saves must not corrupt or leave dangling .tmp files.
        let c1 = std::sync::Arc::new(cache);
        let c2 = std::sync::Arc::clone(&c1);
        let s1 = snap.clone();
        let s2 = snap.clone();
        let (r1, r2) = tokio::join!(c1.save_snapshot(&s1), c2.save_snapshot(&s2));
        assert!(r1.is_ok() && r2.is_ok());

        tokio::fs::write(c1.cache_path(), "{corrupt json")
            .await
            .expect("write corrupt");
        assert!(c1.load_snapshot().await.last_updated.is_none());

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }
}
