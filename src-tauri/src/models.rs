use serde::{Deserialize, Deserializer, Serialize};

fn null_to_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

fn null_to_primary_source<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(Option::<String>::deserialize(deserializer)?
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(default_primary_source))
}

fn null_to_true<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(Option::<bool>::deserialize(deserializer)?.unwrap_or(true))
}

/// Canonical single-day box office collection entry (Day 0 = paid previews).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DailyCollectionEntry {
    #[serde(default, deserialize_with = "null_to_default")]
    pub day: i32,
    #[serde(default)]
    pub date: Option<String>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub india_net_cr: f64,
    #[serde(default)]
    pub change_pct: Option<f64>,
    #[serde(default)]
    pub shows: Option<i32>,
    #[serde(default)]
    pub occupancy_pct: Option<f64>,
}

/// Normalized movie box office record matching the CineTracker Supabase contract.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MovieRecord {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub movie_slug: String,
    #[serde(default, deserialize_with = "null_to_default")]
    pub title: String,
    #[serde(default, deserialize_with = "null_to_default")]
    pub language: String,
    #[serde(default)]
    pub original_language: Option<String>,
    #[serde(default)]
    pub release_date: Option<String>,
    #[serde(default)]
    pub tmdb_id: Option<i64>,
    #[serde(default)]
    pub poster_url: Option<String>,
    #[serde(default)]
    pub backdrop_url: Option<String>,
    #[serde(default)]
    pub trailer_youtube_id: Option<String>,
    #[serde(default)]
    pub trailer_url: Option<String>,
    #[serde(default)]
    pub director: Option<String>,
    #[serde(default)]
    pub synopsis: Option<String>,
    #[serde(default)]
    pub cast_summary: Option<String>,
    #[serde(default)]
    pub budget_cr: Option<f64>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub india_net_cr: f64,
    #[serde(default)]
    pub india_gross_cr: Option<f64>,
    #[serde(default)]
    pub overseas_cr: Option<f64>,
    #[serde(default)]
    pub worldwide_gross_cr: Option<f64>,
    #[serde(default)]
    pub verdict: Option<String>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub day_count: i32,
    #[serde(default, deserialize_with = "null_to_default")]
    pub daily_breakdown: Vec<DailyCollectionEntry>,
    #[serde(
        default = "default_primary_source",
        deserialize_with = "null_to_primary_source"
    )]
    pub primary_source: String,
    #[serde(default, deserialize_with = "null_to_default")]
    pub source_urls: Vec<String>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub variance_flag: bool,
    #[serde(default, deserialize_with = "null_to_default")]
    pub manual_override: bool,
    #[serde(default)]
    pub latest_shows: Option<i32>,
    #[serde(default)]
    pub latest_occupancy_pct: Option<f64>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub last_scraped_at: String,
    #[serde(default)]
    pub last_updated: Option<String>,
    #[serde(default)]
    pub last_updated_ist: Option<String>,
}

fn default_primary_source() -> String {
    "cinetracker_bo".to_string()
}

/// Summary counters returned by the Supabase PostgREST upsert step.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SupabaseSyncStats {
    pub upserted: usize,
    pub daily_rows_synced: usize,
    pub manual_override_locked: usize,
    pub skipped_read_only: bool,
    pub optional_columns_missing: Vec<String>,
}

/// Full outcome report produced by a single scrape / refresh / sync run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncReport {
    pub started_at: String,
    pub finished_at: String,
    pub finished_at_ist: String,
    pub duration_ms: u64,
    pub trigger_mode: String, // "manual" | "auto" | "cli"
    pub source_mode: String,  // "supabase+upsert" | "supabase_read" | "on_device_scrape"
    pub status: String,       // "success" | "partial" | "error" | "cancelled"
    pub listings_discovered: usize,
    pub movies_scraped: usize,
    pub scrape_errors: usize,
    pub sync_stats: SupabaseSyncStats,
    pub warnings: Vec<String>,
    pub error_message: Option<String>,
}

/// Timestamp payload returned by `get_last_updated`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LastUpdatedInfo {
    pub last_updated_utc: Option<String>,
    pub last_updated_ist: Option<String>,
    pub cache_count: usize,
}

/// User-adjustable mobile settings persisted locally in Android app storage.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    /// Background auto-refresh interval in minutes (`0` disables, default `30`).
    #[serde(default = "default_auto_refresh_minutes")]
    pub auto_refresh_minutes: u64,
    /// Target regional/national Sacnilk categories to track.
    #[serde(default = "default_languages")]
    pub languages: Vec<String>,
    /// Upper bound on detail pages enriched when scraping on-device.
    #[serde(default = "default_max_movies")]
    pub max_movies: usize,
    /// White-label `primary_source` (`sacnilk` -> `cinetracker_bo`).
    #[serde(default = "default_true", deserialize_with = "null_to_true")]
    pub whitelabel_sources: bool,
}

fn default_auto_refresh_minutes() -> u64 {
    30
}

fn default_languages() -> Vec<String> {
    vec![
        "Pan-India".to_string(),
        "Malayalam".to_string(),
        "Tamil".to_string(),
    ]
}

fn default_max_movies() -> usize {
    24
}

fn default_true() -> bool {
    true
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            auto_refresh_minutes: default_auto_refresh_minutes(),
            languages: default_languages(),
            max_movies: default_max_movies(),
            whitelabel_sources: true,
        }
    }
}

/// Safe, non-secret status summary exposed to the mobile UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfigStatus {
    pub supabase_read_configured: bool,
    pub supabase_write_configured: bool,
    pub supabase_host: Option<String>,
    pub app_version: String,
    pub platform: String,
}

/// Real-time log entry kept in memory for diagnostics.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncLogEntry {
    pub timestamp: String,
    pub level: String, // "info" | "warn" | "error" | "success"
    pub stage: String,
    pub message: String,
}

/// Real-time progress update streamed from Rust to the UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncProgressEvent {
    pub stage: String,
    pub message: String,
    pub current: usize,
    pub total: usize,
    pub percent: u8,
}

/// Live upcoming / recent digital streaming (OTT) release item.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OttRelease {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub slug: String,
    #[serde(default, deserialize_with = "null_to_default")]
    pub title: String,
    #[serde(default, deserialize_with = "null_to_default")]
    pub platform: String,
    #[serde(default)]
    pub expected_release_date: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub genre: Option<String>,
    #[serde(default)]
    pub poster_url: Option<String>,
    #[serde(default)]
    pub tmdb_id: Option<i64>,
    #[serde(default)]
    pub trailer_url: Option<String>,
    #[serde(default)]
    pub trailer_youtube_id: Option<String>,
    #[serde(default)]
    pub last_updated: Option<String>,
}

/// Bump whenever cache structure or default ordering semantics change so stale
/// snapshots from older app versions never mask fresh Supabase data.
pub const CACHE_SCHEMA_VERSION: u32 = 2;

/// Persisted offline-first snapshot stored inside Android app data directory.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LocalCacheSnapshot {
    #[serde(default)]
    pub schema_version: u32,
    #[serde(default, deserialize_with = "null_to_default")]
    pub movies: Vec<MovieRecord>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub ott_releases: Vec<OttRelease>,
    #[serde(default)]
    pub last_updated: Option<String>,
    #[serde(default)]
    pub last_updated_ist: Option<String>,
    #[serde(default)]
    pub last_report: Option<SyncReport>,
}

/// Combined state payload returned by `get_box_office_data`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardSnapshot {
    pub movies: Vec<MovieRecord>,
    #[serde(default, deserialize_with = "null_to_default")]
    pub ott_releases: Vec<OttRelease>,
    pub last_updated: Option<String>,
    pub last_updated_ist: Option<String>,
    pub last_report: Option<SyncReport>,
    pub recent_logs: Vec<SyncLogEntry>,
    pub settings: AppSettings,
    pub config_status: ConfigStatus,
    pub is_syncing: bool,
    pub is_offline_cache: bool,
    pub next_auto_refresh_at: Option<String>,
}

/// Result returned by `check_for_update` (GitHub Releases API).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub available: bool,
    pub current_version: String,
    pub latest_version: String,
    pub release_name: Option<String>,
    pub published_at: Option<String>,
    pub changelog: String,
    pub apk_name: Option<String>,
    pub apk_url: Option<String>,
    pub apk_size_bytes: Option<u64>,
    pub apk_sha256: Option<String>,
    pub html_url: Option<String>,
    pub message: Option<String>,
}

/// Streaming download & install progress emitted via `updater://progress`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateProgressEvent {
    pub stage: String, // "downloading" | "verifying" | "installing" | "ready" | "error"
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: u8,
    pub message: String,
}

/// Resolved trailer metadata returned to the Movie Detail Bottom Sheet.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrailerInfo {
    pub youtube_id: Option<String>,
    pub watch_url: Option<String>,
    pub embed_url: Option<String>,
    pub thumbnail_url: Option<String>,
    pub search_url: String,
    pub is_direct: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deserializes_explicit_null_fields_safely() {
        let raw = r#"{
            "movie_slug": "test-film",
            "title": "Test Film",
            "language": "Malayalam",
            "india_net_cr": null,
            "day_count": null,
            "daily_breakdown": null,
            "primary_source": null,
            "source_urls": null,
            "variance_flag": null,
            "manual_override": null,
            "last_scraped_at": "2026-12-19T05:00:00Z"
        }"#;
        let rec: MovieRecord = serde_json::from_str(raw).expect("null fields must deserialize");
        assert_eq!(rec.india_net_cr, 0.0);
        assert_eq!(rec.day_count, 0);
        assert!(rec.daily_breakdown.is_empty());
        assert_eq!(rec.primary_source, "cinetracker_bo");
        assert!(rec.source_urls.is_empty());
        assert!(!rec.variance_flag);
        assert!(!rec.manual_override);
    }

    #[test]
    fn deserializes_all_nullable_new_columns_safely() {
        let raw = r#"{
            "movie_slug": "null-edge-film",
            "title": "Null Edge Film",
            "language": "Tamil",
            "release_date": null,
            "trailer_youtube_id": null,
            "trailer_url": null,
            "latest_occupancy_pct": null,
            "latest_shows": null,
            "last_updated": null,
            "last_updated_ist": null,
            "india_net_cr": 0,
            "day_count": 0,
            "daily_breakdown": [],
            "last_scraped_at": "2026-12-21T08:00:00Z"
        }"#;
        let rec: MovieRecord = serde_json::from_str(raw).expect("all-null fields must deserialize");
        assert!(rec.trailer_youtube_id.is_none());
        assert!(rec.latest_occupancy_pct.is_none());
        assert!(rec.latest_shows.is_none());
        assert!(rec.last_updated_ist.is_none());
        assert!(rec.daily_breakdown.is_empty());
    }
}
