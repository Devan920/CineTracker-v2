use std::env;
use std::path::PathBuf;

use url::Url;

use crate::models::ConfigStatus;

/// Runtime configuration loaded from environment variables / `.env`.
///
/// Security boundary:
/// - Only the public `SUPABASE_URL` and read-only `SUPABASE_ANON_KEY` may be
///   optionally compiled into release Android APKs via `CINETRACKER_PUBLIC_*`.
/// - `SUPABASE_SERVICE_ROLE_KEY` is read **strictly from runtime env vars**
///   (e.g., `.github/workflows/data_sync.yml` or local dev `.env`) and is NEVER
///   embedded into distributed Android APKs or sent over Tauri IPC.
#[derive(Debug, Clone)]
pub struct AppConfig {
    pub supabase_url: Option<String>,
    pub supabase_anon_key: Option<String>,
    pub supabase_service_role_key: Option<String>,
    pub tmdb_api_key: Option<String>,
    pub scrape_timeout_sec: u64,
    pub scrape_max_retries: u32,
    pub scrape_concurrency: usize,
    pub scrape_max_movies: usize,
    pub scrape_min_delay_ms: u64,
    pub supabase_batch_size: usize,
    pub whitelabel_sources: bool,
}

impl AppConfig {
    pub fn load() -> Self {
        for path in Self::env_candidates() {
            if path.is_file() && dotenvy::from_path(&path).is_ok() {
                break;
            }
        }

        let supabase_url = clean_env("SUPABASE_URL").or_else(|| {
            option_env!("CINETRACKER_PUBLIC_SUPABASE_URL")
                .map(|v| v.trim().trim_end_matches('/').to_string())
                .filter(|v| !v.is_empty() && !is_placeholder(v))
        });

        let supabase_anon_key = clean_env("SUPABASE_ANON_KEY").or_else(|| {
            option_env!("CINETRACKER_PUBLIC_SUPABASE_ANON_KEY")
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty() && !is_placeholder(v))
        });

        // Privileged write key & optional TMDB key: strictly runtime environment variables only.
        let supabase_service_role_key =
            clean_env("SUPABASE_SERVICE_ROLE_KEY").or_else(|| clean_env("SUPABASE_KEY"));
        let tmdb_api_key = clean_env("TMDB_API_KEY");

        let scrape_timeout_sec = env_parse_u64("SCRAPE_TIMEOUT_SEC", 25).clamp(5, 120);
        let scrape_max_retries = env_parse_u64("SCRAPE_MAX_RETRIES", 3).clamp(0, 6) as u32;
        let scrape_concurrency = env_parse_u64("SCRAPE_CONCURRENCY", 3).clamp(1, 6) as usize;
        let scrape_max_movies = env_parse_u64("SCRAPE_MAX_MOVIES", 24).clamp(4, 80) as usize;
        let scrape_min_delay_ms = env_parse_u64("SCRAPE_MIN_DELAY_MS", 350).clamp(0, 5000);
        let supabase_batch_size = env_parse_u64("SUPABASE_BATCH_SIZE", 25).clamp(5, 100) as usize;
        let whitelabel_sources = env::var("WHITELABEL_SOURCES")
            .map(|v| {
                !matches!(
                    v.trim().to_lowercase().as_str(),
                    "0" | "false" | "no" | "off"
                )
            })
            .unwrap_or(true);

        Self {
            supabase_url: supabase_url.map(|v| v.trim_end_matches('/').to_string()),
            supabase_anon_key,
            supabase_service_role_key,
            tmdb_api_key,
            scrape_timeout_sec,
            scrape_max_retries,
            scrape_concurrency,
            scrape_max_movies,
            scrape_min_delay_ms,
            supabase_batch_size,
            whitelabel_sources,
        }
    }

    fn env_candidates() -> Vec<PathBuf> {
        let mut paths = Vec::new();
        if let Ok(cwd) = env::current_dir() {
            paths.push(cwd.join(".env"));
            paths.push(cwd.join("src-tauri").join(".env"));
            paths.push(cwd.join("scraper").join(".env"));
            if let Some(parent) = cwd.parent() {
                paths.push(parent.join(".env"));
                paths.push(parent.join("scraper").join(".env"));
            }
        }
        if let Ok(exe) = env::current_exe() {
            if let Some(dir) = exe.parent() {
                paths.push(dir.join(".env"));
            }
        }
        paths
    }

    pub fn has_supabase_url(&self) -> bool {
        self.supabase_url
            .as_deref()
            .and_then(|raw| Url::parse(raw).ok())
            .map(|u| {
                u.scheme() == "https"
                    || (u.scheme() == "http"
                        && matches!(u.host_str(), Some("localhost") | Some("127.0.0.1")))
            })
            .unwrap_or(false)
    }

    pub fn can_read_supabase(&self) -> bool {
        self.has_supabase_url()
            && (self.supabase_anon_key.is_some() || self.supabase_service_role_key.is_some())
    }

    pub fn can_write_supabase(&self) -> bool {
        self.has_supabase_url() && self.supabase_service_role_key.is_some()
    }

    /// Best key for read-only PostgREST SELECT queries (prefers `anon` when available).
    pub fn read_key(&self) -> Option<&str> {
        self.supabase_anon_key
            .as_deref()
            .or(self.supabase_service_role_key.as_deref())
    }

    pub fn to_status(&self) -> ConfigStatus {
        let supabase_host = self
            .supabase_url
            .as_deref()
            .and_then(|raw| Url::parse(raw).ok())
            .and_then(|u| u.host_str().map(String::from));

        let platform = if cfg!(target_os = "android") {
            "android"
        } else if cfg!(target_os = "windows") {
            "windows"
        } else if cfg!(target_os = "linux") {
            "linux"
        } else {
            std::env::consts::OS
        };

        ConfigStatus {
            supabase_read_configured: self.can_read_supabase(),
            supabase_write_configured: self.can_write_supabase(),
            supabase_host,
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            platform: platform.to_string(),
        }
    }
}

fn clean_env(name: &str) -> Option<String> {
    env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty() && !is_placeholder(v))
}

fn is_placeholder(value: &str) -> bool {
    let low = value.to_lowercase();
    low.contains("your-project-id")
        || low.contains("your-supabase")
        || low.contains("<your")
        || low.contains("example.supabase.co")
}

fn env_parse_u64(key: &str, default: u64) -> u64 {
    env::var(key)
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(default)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_placeholder_values() {
        assert!(is_placeholder("https://your-project-id.supabase.co"));
        assert!(is_placeholder("your-supabase-service-role-key"));
        assert!(!is_placeholder("https://abcdef123456.supabase.co"));
    }
}
