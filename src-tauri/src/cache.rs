use std::path::{Path, PathBuf};

use crate::error::AppResult;
use crate::models::{AppSettings, LocalCacheSnapshot};

const CACHE_FILE: &str = "box_office_cache.json";
const SETTINGS_FILE: &str = "settings.json";

/// Offline-first atomic JSON cache stored inside the Android app data directory
/// (`Context.getFilesDir()` / Tauri `app_data_dir()`).
pub struct LocalCache {
    base_dir: PathBuf,
}

impl LocalCache {
    pub fn new(base_dir: PathBuf) -> Self {
        Self { base_dir }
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

    /// Loads cached snapshot safely; returns empty default if absent or corrupted.
    pub async fn load_snapshot(&self) -> LocalCacheSnapshot {
        read_json_or_default(&self.cache_path()).await
    }

    /// Writes snapshot atomically via temp-file rename so abrupt OS kills never corrupt cache.
    pub async fn save_snapshot(&self, snapshot: &LocalCacheSnapshot) -> AppResult<()> {
        write_json_atomic(&self.cache_path(), snapshot).await
    }

    pub async fn load_settings(&self, fallback: AppSettings) -> AppSettings {
        match tokio::fs::read_to_string(self.settings_path()).await {
            Ok(raw) => serde_json::from_str::<AppSettings>(&raw).unwrap_or(fallback),
            Err(_) => fallback,
        }
    }

    pub async fn save_settings(&self, settings: &AppSettings) -> AppResult<()> {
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
    let tmp_path = path.with_extension("json.tmp");
    let json = serde_json::to_vec_pretty(value)?;
    tokio::fs::write(&tmp_path, json).await?;
    tokio::fs::rename(&tmp_path, path).await?;
    Ok(())
}
