use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use chrono::{Duration, Utc};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::{Notify, RwLock};

use crate::cache::LocalCache;
use crate::config::AppConfig;
use crate::error::{AppError, UiError};
use crate::models::{
    AppSettings, DashboardSnapshot, LastUpdatedInfo, LocalCacheSnapshot, MovieRecord, OttRelease,
    SupabaseSyncStats, SyncLogEntry, SyncProgressEvent, SyncReport, TrailerInfo, UpdateInfo,
    UpdateProgressEvent, CACHE_SCHEMA_VERSION,
};
use crate::normalizer::{
    build_youtube_search_url, build_youtube_watch_url, extract_youtube_video_id, format_utc_to_ist,
    is_blocked_trailer_text, now_utc_and_ist,
};
use crate::scraper::SacnilkScraper;
use crate::supabase::SupabaseClient;
use crate::tmdb;
use crate::updater;

const MAX_LOG_ENTRIES: usize = 200;

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<AppConfig>,
    pub cache: Arc<LocalCache>,
    pub inner: Arc<RwLock<RuntimeData>>,
    pub is_syncing: Arc<AtomicBool>,
    pub cancel_flag: Arc<AtomicBool>,
    pub scheduler_notify: Arc<Notify>,
}

#[derive(Default)]
pub struct RuntimeData {
    pub movies: Vec<MovieRecord>,
    pub ott_releases: Vec<OttRelease>,
    pub last_updated: Option<String>,
    pub last_updated_ist: Option<String>,
    pub last_report: Option<SyncReport>,
    pub logs: VecDeque<SyncLogEntry>,
    pub settings: AppSettings,
    pub is_offline_cache: bool,
    pub next_auto_refresh_at: Option<String>,
    pub pending_update: Option<UpdateInfo>,
}

impl AppState {
    pub async fn push_log(&self, app: &AppHandle, level: &str, stage: &str, message: String) {
        let entry = SyncLogEntry {
            timestamp: Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            level: level.to_string(),
            stage: stage.to_string(),
            message,
        };
        {
            let mut guard = self.inner.write().await;
            if guard.logs.len() >= MAX_LOG_ENTRIES {
                guard.logs.pop_front();
            }
            guard.logs.push_back(entry.clone());
        }
        let _ = app.emit("sync://log", &entry);
    }

    pub fn emit_progress(
        app: &AppHandle,
        stage: &str,
        message: &str,
        current: usize,
        total: usize,
        percent: u8,
    ) {
        let payload = SyncProgressEvent {
            stage: stage.to_string(),
            message: message.to_string(),
            current,
            total,
            percent,
        };
        let _ = app.emit("sync://progress", &payload);
    }

    pub async fn snapshot(&self) -> DashboardSnapshot {
        let guard = self.inner.read().await;
        DashboardSnapshot {
            movies: guard.movies.clone(),
            ott_releases: guard.ott_releases.clone(),
            last_updated: guard.last_updated.clone(),
            last_updated_ist: guard.last_updated_ist.clone(),
            last_report: guard.last_report.clone(),
            recent_logs: guard.logs.iter().cloned().collect(),
            settings: guard.settings.clone(),
            config_status: self.config.to_status(),
            is_syncing: self.is_syncing.load(Ordering::Relaxed),
            is_offline_cache: guard.is_offline_cache,
            next_auto_refresh_at: guard.next_auto_refresh_at.clone(),
        }
    }

    pub async fn recompute_next_refresh(&self) {
        let mut guard = self.inner.write().await;
        if guard.settings.auto_refresh_minutes == 0 {
            guard.next_auto_refresh_at = None;
        } else {
            let next = Utc::now() + Duration::minutes(guard.settings.auto_refresh_minutes as i64);
            guard.next_auto_refresh_at =
                Some(next.to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
        }
    }

    async fn persist_movies(
        &self,
        movies: Vec<MovieRecord>,
        ott_releases: Option<Vec<OttRelease>>,
        last_updated: String,
        last_updated_ist: String,
        report: Option<SyncReport>,
        offline: bool,
    ) {
        let resolved_ott = {
            let mut guard = self.inner.write().await;
            guard.movies = movies.clone();
            if let Some(ott) = ott_releases {
                guard.ott_releases = ott;
            }
            guard.last_updated = Some(last_updated.clone());
            guard.last_updated_ist = Some(last_updated_ist.clone());
            if let Some(r) = report.clone() {
                guard.last_report = Some(r);
            }
            guard.is_offline_cache = offline;
            guard.ott_releases.clone()
        };
        let snap = LocalCacheSnapshot {
            schema_version: CACHE_SCHEMA_VERSION,
            movies,
            ott_releases: resolved_ott,
            last_updated: Some(last_updated),
            last_updated_ist: Some(last_updated_ist),
            last_report: report,
        };
        let _ = self.cache.save_snapshot(&snap).await;
    }
}

/// Extract the chronologically newest `(utc_iso, ist_display)` timestamp pair from movies.
/// Never sorts formatted IST strings alphabetically (`"28 Nov"` would wrongly beat `"18 Dec"`).
pub fn latest_timestamp_from_movies(movies: &[MovieRecord]) -> Option<(String, String)> {
    let mut best: Option<(
        chrono::DateTime<chrono::FixedOffset>,
        String,
        Option<String>,
    )> = None;
    for m in movies {
        let candidate_utc = m
            .last_updated
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(&m.last_scraped_at);
        if let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(candidate_utc) {
            let replace = best
                .as_ref()
                .map(|(cur, _, _)| parsed > *cur)
                .unwrap_or(true);
            if replace {
                best = Some((
                    parsed,
                    candidate_utc.to_string(),
                    m.last_updated_ist.clone(),
                ));
            }
        }
    }
    best.map(|(_, utc, ist_opt)| {
        let ist = ist_opt
            .filter(|s| !s.trim().is_empty())
            .or_else(|| format_utc_to_ist(&utc))
            .unwrap_or_else(|| utc.clone());
        (utc, ist)
    })
}

/// Fast cloud refresh from Supabase PostgREST (used on startup and background interval).
pub async fn refresh_from_supabase(
    app: &AppHandle,
    state: &AppState,
    trigger_mode: &str,
    emit_events: bool,
) -> Result<usize, AppError> {
    let whitelabel = state.inner.read().await.settings.whitelabel_sources;
    let sb = SupabaseClient::for_read(&state.config, whitelabel)?;
    let mut movies = sb.fetch_movies(250).await?;

    // Temporarily paused while the OTT Releases UI shows a "Coming Soon" placeholder.
    // Flip to `true` to re-enable client-side OTT fetches without rebuilding backend scrapers.
    const OTT_CLIENT_FETCH_ENABLED: bool = false;
    let ott_releases = if OTT_CLIENT_FETCH_ENABLED {
        let mut items = match sb.fetch_ott_releases(30).await {
            Ok(rows) => rows,
            Err(err) => {
                tracing::warn!("OTT releases read skipped: {err}");
                Vec::new()
            }
        };
        if items.is_empty() {
            if let Some(tmdb_key) = state.config.tmdb_api_key.as_deref() {
                items = tmdb::fetch_upcoming_ott_releases(tmdb_key, 12).await;
            }
        }
        items.sort_by(|a, b| {
            let ad = a.expected_release_date.as_deref().unwrap_or("");
            let bd = b.expected_release_date.as_deref().unwrap_or("");
            let au = a.last_updated.as_deref().unwrap_or("");
            let bu = b.last_updated.as_deref().unwrap_or("");
            bd.cmp(ad)
                .then_with(|| bu.cmp(au))
                .then_with(|| a.title.cmp(&b.title))
        });
        items
    } else {
        Vec::new()
    };

    if movies.is_empty() {
        if !ott_releases.is_empty() {
            let (now_utc, now_ist) = now_utc_and_ist();
            let existing_report = state.inner.read().await.last_report.clone();
            state
                .persist_movies(
                    Vec::new(),
                    Some(ott_releases),
                    now_utc,
                    now_ist,
                    existing_report,
                    false,
                )
                .await;
            if emit_events {
                let snapshot = state.snapshot().await;
                let _ = app.emit("data://updated", &snapshot);
            }
        }
        state
            .push_log(
                app,
                "info",
                "supabase",
                "Connected to Supabase (no movie rows yet)".to_string(),
            )
            .await;
        return Ok(0);
    }

    // Defensive dedup & deterministic sort prioritizing newest active releases first.
    let mut seen_slugs = std::collections::HashSet::new();
    movies.retain(|m| !m.movie_slug.is_empty() && seen_slugs.insert(m.movie_slug.clone()));
    for m in &mut movies {
        let mut by_day = std::collections::BTreeMap::new();
        for entry in m.daily_breakdown.drain(..) {
            if entry.day < 0 {
                continue;
            }
            by_day
                .entry(entry.day)
                .and_modify(|cur: &mut crate::models::DailyCollectionEntry| {
                    if entry.india_net_cr > cur.india_net_cr {
                        *cur = entry.clone();
                    }
                })
                .or_insert(entry);
        }
        m.daily_breakdown = by_day.into_values().collect();
    }
    // Collapse duplicate slug aliases (e.g., `dune` vs `dune-part-three`) sharing title + release_date + language.
    let mut best_by_key: std::collections::HashMap<(String, String, String), MovieRecord> =
        std::collections::HashMap::new();
    for m in movies {
        let norm_key = (
            crate::normalizer::normalize_title(&m.title, false),
            m.release_date.clone().unwrap_or_default(),
            m.language.trim().to_lowercase(),
        );
        match best_by_key.get(&norm_key) {
            Some(prev) => {
                let replace = m.last_scraped_at > prev.last_scraped_at
                    || (m.last_scraped_at == prev.last_scraped_at
                        && (m.daily_breakdown.len() > prev.daily_breakdown.len()
                            || (m.daily_breakdown.len() == prev.daily_breakdown.len()
                                && m.worldwide_gross_cr.unwrap_or(0.0)
                                    > prev.worldwide_gross_cr.unwrap_or(0.0))));
                if replace {
                    best_by_key.insert(norm_key, m);
                }
            }
            None => {
                best_by_key.insert(norm_key, m);
            }
        }
    }
    let mut movies: Vec<MovieRecord> = best_by_key.into_values().collect();
    movies.sort_by(|a, b| {
        let a_corrupt = a.release_date.is_none() && a.worldwide_gross_cr.unwrap_or(0.0) > 10_000.0;
        let b_corrupt = b.release_date.is_none() && b.worldwide_gross_cr.unwrap_or(0.0) > 10_000.0;
        a_corrupt
            .cmp(&b_corrupt)
            .then_with(|| {
                let a_ts = chrono::DateTime::parse_from_rfc3339(&a.last_scraped_at)
                    .map(|dt| dt.timestamp_millis())
                    .unwrap_or(0);
                let b_ts = chrono::DateTime::parse_from_rfc3339(&b.last_scraped_at)
                    .map(|dt| dt.timestamp_millis())
                    .unwrap_or(0);
                b_ts.cmp(&a_ts)
            })
            .then_with(|| {
                let a_rel = a.release_date.as_deref().unwrap_or("");
                let b_rel = b.release_date.as_deref().unwrap_or("");
                b_rel.cmp(a_rel)
            })
            .then_with(|| {
                let aw = a
                    .worldwide_gross_cr
                    .or(a.india_gross_cr)
                    .unwrap_or(a.india_net_cr);
                let bw = b
                    .worldwide_gross_cr
                    .or(b.india_gross_cr)
                    .unwrap_or(b.india_net_cr);
                bw.total_cmp(&aw)
            })
    });

    let (now_utc, now_ist) = now_utc_and_ist();
    let (newest_utc, newest_ist) =
        latest_timestamp_from_movies(&movies).unwrap_or((now_utc, now_ist));

    let count = movies.len();
    let existing_report = state.inner.read().await.last_report.clone();
    state
        .persist_movies(
            movies,
            Some(ott_releases),
            newest_utc,
            newest_ist,
            existing_report,
            false,
        )
        .await;

    state
        .push_log(
            app,
            "success",
            "supabase",
            format!("Refreshed {count} live movies from Supabase ({trigger_mode})"),
        )
        .await;
    if emit_events {
        let snapshot = state.snapshot().await;
        let _ = app.emit("data://updated", &snapshot);
        let _ = app.emit("sync://complete", &snapshot);
    }
    Ok(count)
}

/// Full sync flow invoked by manual "Sync Now" (or auto-sync fallback when cloud DB isn't set):
/// 1. If Supabase write key is present (dev/admin builds), scrapes Sacnilk and upserts atomically.
/// 2. If only read-only `anon` key is present (public Android APK), pulls latest cloud rows first
///    AND runs on-device Sacnilk scrape if requested so numbers are always fresh with zero secret leak.
pub async fn execute_sync(
    app: AppHandle,
    state: AppState,
    trigger_mode: &str,
) -> Result<SyncReport, AppError> {
    if state
        .is_syncing
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err(AppError::SyncInProgress);
    }

    state.cancel_flag.store(false, Ordering::SeqCst);
    let (started_at, _) = now_utc_and_ist();
    let timer = Instant::now();
    let settings = state.inner.read().await.settings.clone();
    let cfg = state.config.clone();

    let result: Result<SyncReport, AppError> = async {
        // For public read-only Android APKs, pull Supabase first (instant when CI keeps it warm).
        if cfg.can_read_supabase() && !cfg.can_write_supabase() {
            AppState::emit_progress(
                &app,
                "supabase",
                "Fetching live data from Supabase…",
                0,
                1,
                15,
            );
            match refresh_from_supabase(&app, &state, trigger_mode, false).await {
                Ok(n) if n > 0 => {
                    let (finished_at, finished_at_ist) = now_utc_and_ist();
                    let report = SyncReport {
                        started_at: started_at.clone(),
                        finished_at,
                        finished_at_ist,
                        duration_ms: timer.elapsed().as_millis() as u64,
                        trigger_mode: trigger_mode.to_string(),
                        source_mode: "supabase_read".to_string(),
                        status: "success".to_string(),
                        listings_discovered: n,
                        movies_scraped: n,
                        scrape_errors: 0,
                        sync_stats: SupabaseSyncStats {
                            skipped_read_only: true,
                            ..Default::default()
                        },
                        warnings: vec![],
                        error_message: None,
                    };
                    state.inner.write().await.last_report = Some(report.clone());
                    return Ok(report);
                }
                Ok(_) => {
                    state
                        .push_log(
                            &app,
                            "info",
                            "sync",
                            "Supabase empty — falling back to direct on-device Sacnilk scrape"
                                .to_string(),
                        )
                        .await;
                }
                Err(err) => {
                    state
                        .push_log(
                            &app,
                            "warn",
                            "supabase",
                            format!("Supabase read failed ({err}); falling back to live scrape"),
                        )
                        .await;
                }
            }
        }

        state
            .push_log(
                &app,
                "info",
                "init",
                format!(
                    "Starting {trigger_mode} Sacnilk scrape (languages: {}, max_movies: {})",
                    settings.languages.join(", "),
                    settings.max_movies
                ),
            )
            .await;
        AppState::emit_progress(&app, "listings", "Fetching live box office pages…", 0, 1, 5);

        let scraper = SacnilkScraper::new(
            cfg.scrape_timeout_sec,
            cfg.scrape_max_retries,
            cfg.scrape_concurrency,
            cfg.scrape_min_delay_ms,
            settings.whitelabel_sources,
        )?;

        let app_log = app.clone();
        let state_log = state.clone();
        let app_prog = app.clone();
        let outcome = scraper
            .scrape(
                &settings.languages,
                settings.max_movies,
                state.cancel_flag.clone(),
                move |lvl, stage, msg| {
                    let a = app_log.clone();
                    let s = state_log.clone();
                    let l = lvl.to_string();
                    let st = stage.to_string();
                    tauri::async_runtime::spawn(async move {
                        s.push_log(&a, &l, &st, msg).await;
                    });
                },
                move |stage, msg, cur, tot, pct| {
                    AppState::emit_progress(&app_prog, stage, msg, cur, tot, pct);
                },
            )
            .await?;

        let mut warnings = outcome.warnings;
        let mut sync_stats = SupabaseSyncStats::default();
        let mut error_message: Option<String> = None;
        let source_mode = if cfg.can_write_supabase() {
            "supabase+upsert"
        } else {
            "on_device_scrape"
        };

        if cfg.can_write_supabase() {
            AppState::emit_progress(
                &app,
                "supabase",
                &format!("Upserting {} movies to Supabase…", outcome.movies.len()),
                0,
                outcome.movies.len(),
                86,
            );
            match SupabaseClient::for_write(&cfg, settings.whitelabel_sources) {
                Ok(sb) => {
                    let app_sb = app.clone();
                    let state_sb = state.clone();
                    let log_cb = move |lvl: &str, stage: &str, msg: String| {
                        let a = app_sb.clone();
                        let s = state_sb.clone();
                        let l = lvl.to_string();
                        let st = stage.to_string();
                        tauri::async_runtime::spawn(async move {
                            s.push_log(&a, &l, &st, msg).await;
                        });
                    };
                    match sb.sync_records(&outcome.movies, &log_cb).await {
                        Ok(st) => {
                            sync_stats = st;
                            state
                                .push_log(
                                    &app,
                                    "success",
                                    "supabase",
                                    format!(
                                        "Upserted {} movies ({} locked), {} daily rows",
                                        sync_stats.upserted,
                                        sync_stats.manual_override_locked,
                                        sync_stats.daily_rows_synced
                                    ),
                                )
                                .await;
                        }
                        Err(err) => {
                            let msg = format!("Supabase upsert failed: {err}");
                            warnings.push(msg.clone());
                            error_message = Some(msg.clone());
                            state.push_log(&app, "error", "supabase", msg).await;
                        }
                    }
                }
                Err(err) => {
                    let msg = format!("Supabase write client error: {err}");
                    warnings.push(msg.clone());
                    error_message = Some(msg.clone());
                    state.push_log(&app, "error", "supabase", msg).await;
                }
            }
        } else {
            sync_stats.skipped_read_only = true;
            state
                .push_log(
                    &app,
                    "info",
                    "cache",
                    "Saved live scrape to offline cache (Supabase writes run securely via CI)"
                        .to_string(),
                )
                .await;
        }

        let (finished_at, finished_at_ist) = now_utc_and_ist();
        let status = if error_message.is_some() || outcome.scrape_errors > 0 {
            "partial"
        } else {
            "success"
        };

        let report = SyncReport {
            started_at: started_at.clone(),
            finished_at: finished_at.clone(),
            finished_at_ist: finished_at_ist.clone(),
            duration_ms: timer.elapsed().as_millis() as u64,
            trigger_mode: trigger_mode.to_string(),
            source_mode: source_mode.to_string(),
            status: status.to_string(),
            listings_discovered: outcome.listings_discovered,
            movies_scraped: outcome.movies.len(),
            scrape_errors: outcome.scrape_errors,
            sync_stats,
            warnings,
            error_message,
        };

        if cfg.can_write_supabase() && report.error_message.is_none() {
            if let Ok(sb) = SupabaseClient::for_write(&cfg, settings.whitelabel_sources) {
                sb.record_sync_run(&report).await;
            }
        }

        if !outcome.movies.is_empty() {
            state
                .persist_movies(
                    outcome.movies,
                    None,
                    finished_at,
                    finished_at_ist,
                    Some(report.clone()),
                    false,
                )
                .await;
        } else {
            let mut guard = state.inner.write().await;
            guard.last_report = Some(report.clone());
            guard.is_offline_cache = true;
        }

        Ok(report)
    }
    .await;

    state.is_syncing.store(false, Ordering::SeqCst);
    state.recompute_next_refresh().await;

    let snapshot = state.snapshot().await;
    match &result {
        Ok(report) => {
            AppState::emit_progress(
                &app,
                "done",
                &format!(
                    "Updated {} releases in {:.1}s",
                    report.movies_scraped,
                    report.duration_ms as f64 / 1000.0
                ),
                report.movies_scraped,
                report.movies_scraped,
                100,
            );
            let _ = app.emit("data://updated", &snapshot);
        }
        Err(AppError::Cancelled) => {
            state
                .push_log(&app, "warn", "sync", "Sync cancelled".to_string())
                .await;
            AppState::emit_progress(&app, "idle", "Sync cancelled", 0, 1, 0);
        }
        Err(err) => {
            {
                let mut guard = state.inner.write().await;
                if !guard.movies.is_empty() {
                    guard.is_offline_cache = true;
                }
            }
            state
                .push_log(&app, "error", "sync", format!("Sync failed: {err}"))
                .await;
            AppState::emit_progress(&app, "error", &err.to_string(), 0, 1, 0);
        }
    }
    let _ = app.emit("sync://complete", &snapshot);

    result
}

#[tauri::command]
pub async fn get_box_office_data(state: State<'_, AppState>) -> Result<DashboardSnapshot, UiError> {
    Ok(state.snapshot().await)
}

#[tauri::command]
pub async fn get_ott_releases(state: State<'_, AppState>) -> Result<Vec<OttRelease>, UiError> {
    Ok(state.inner.read().await.ott_releases.clone())
}

#[tauri::command]
pub async fn get_last_updated(state: State<'_, AppState>) -> Result<LastUpdatedInfo, UiError> {
    let guard = state.inner.read().await;
    Ok(LastUpdatedInfo {
        last_updated_utc: guard.last_updated.clone(),
        last_updated_ist: guard.last_updated_ist.clone(),
        cache_count: guard.movies.len(),
    })
}

#[tauri::command]
pub async fn sync_now(app: AppHandle, state: State<'_, AppState>) -> Result<SyncReport, UiError> {
    execute_sync(app, state.inner().clone(), "manual")
        .await
        .map_err(UiError::from)
}

#[tauri::command]
pub async fn cancel_sync(state: State<'_, AppState>) -> Result<bool, UiError> {
    if state.is_syncing.load(Ordering::Relaxed) {
        state.cancel_flag.store(true, Ordering::SeqCst);
        Ok(true)
    } else {
        Ok(false)
    }
}

#[tauri::command]
pub async fn check_for_update(state: State<'_, AppState>) -> Result<UpdateInfo, UiError> {
    let info = updater::check_latest_release()
        .await
        .map_err(UiError::from)?;
    state.inner.write().await.pending_update = if info.available {
        Some(info.clone())
    } else {
        None
    };
    Ok(info)
}

#[tauri::command]
pub async fn download_and_install_update(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<String, UiError> {
    let info = match state.inner.read().await.pending_update.clone() {
        Some(existing) if existing.available => existing,
        _ => updater::check_latest_release()
            .await
            .map_err(UiError::from)?,
    };
    if !info.available {
        return Err(UiError::from(AppError::Updater(
            "No newer APK release available".to_string(),
        )));
    }

    // Download specifically into the app's private cache dir (exposed via FileProvider <cache-path>),
    // falling back to app_data_dir (<files-path>) — never restricted public Scoped Storage.
    let download_root = app
        .path()
        .app_cache_dir()
        .ok()
        .or_else(|| app.path().app_data_dir().ok())
        .unwrap_or_else(|| state.cache.base_dir().to_path_buf());

    let app_prog = app.clone();
    let result = updater::download_and_install_apk(&info, &download_root, move |ev| {
        let _ = app_prog.emit("updater://progress", &ev);
    })
    .await;

    if let Err(ref err) = result {
        let _ = app.emit(
            "updater://progress",
            &UpdateProgressEvent {
                stage: "error".to_string(),
                downloaded_bytes: 0,
                total_bytes: info.apk_size_bytes,
                percent: 0,
                message: err.to_string(),
            },
        );
    }

    result.map_err(UiError::from)
}

#[tauri::command]
pub async fn update_settings(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<DashboardSnapshot, UiError> {
    let sanitized = AppSettings {
        auto_refresh_minutes: if settings.auto_refresh_minutes == 0 {
            0
        } else {
            settings.auto_refresh_minutes.clamp(15, 240)
        },
        languages: if settings.languages.is_empty() {
            vec!["Pan-India".into(), "Malayalam".into(), "Tamil".into()]
        } else {
            settings.languages
        },
        max_movies: settings.max_movies.clamp(6, 60),
        whitelabel_sources: settings.whitelabel_sources,
    };

    {
        let mut guard = state.inner.write().await;
        guard.settings = sanitized.clone();
    }
    state.recompute_next_refresh().await;
    state.scheduler_notify.notify_waiters();
    state
        .cache
        .save_settings(&sanitized)
        .await
        .map_err(UiError::from)?;

    Ok(state.snapshot().await)
}

#[tauri::command]
pub fn resolve_movie_trailer(
    title: String,
    release_date: Option<String>,
    trailer_url: Option<String>,
    trailer_youtube_id: Option<String>,
) -> TrailerInfo {
    let safe_url = trailer_url
        .as_deref()
        .filter(|u| u.starts_with("https://") && !is_blocked_trailer_text(u));
    let youtube_id = trailer_youtube_id
        .as_deref()
        .and_then(extract_youtube_video_id)
        .or_else(|| safe_url.and_then(extract_youtube_video_id));

    let year = release_date
        .as_deref()
        .and_then(|d| d.get(0..4))
        .filter(|y| y.chars().all(|c| c.is_ascii_digit()));
    let search_url = build_youtube_search_url(&title, year);
    if let Some(id) = youtube_id {
        TrailerInfo {
            watch_url: Some(build_youtube_watch_url(&id)),
            embed_url: Some(format!(
                "https://www.youtube-nocookie.com/embed/{id}?rel=0&modestbranding=1&playsinline=1"
            )),
            thumbnail_url: Some(format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg")),
            youtube_id: Some(id),
            search_url,
            is_direct: true,
        }
    } else {
        TrailerInfo {
            youtube_id: None,
            watch_url: safe_url
                .filter(|u| u.contains("youtube.com/watch") || u.contains("youtu.be/"))
                .map(String::from),
            embed_url: None,
            thumbnail_url: None,
            search_url,
            is_direct: false,
        }
    }
}

/// Optional async TMDB `/videos` lookup for official YouTube trailers when `TMDB_API_KEY`
/// is provided via runtime environment variables (never hardcoded into the client).
#[tauri::command]
pub async fn lookup_official_trailer(
    state: State<'_, AppState>,
    title: String,
    release_date: Option<String>,
    tmdb_id: Option<i64>,
) -> Result<Option<TrailerInfo>, UiError> {
    let Some(api_key) = state.config.tmdb_api_key.as_deref() else {
        return Ok(None);
    };
    let year = release_date
        .as_deref()
        .and_then(|d| d.get(0..4))
        .filter(|y| y.chars().all(|c| c.is_ascii_digit()));
    let Some(id) = tmdb::fetch_official_trailer_id(api_key, tmdb_id, &title, year).await else {
        return Ok(None);
    };
    let search_url = build_youtube_search_url(&title, year);
    Ok(Some(TrailerInfo {
        watch_url: Some(build_youtube_watch_url(&id)),
        embed_url: Some(format!(
            "https://www.youtube-nocookie.com/embed/{id}?rel=0&modestbranding=1&playsinline=1"
        )),
        thumbnail_url: Some(format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg")),
        youtube_id: Some(id),
        search_url,
        is_direct: true,
    }))
}

#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), UiError> {
    updater::open_external_url(&url).map_err(UiError::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_chronologically_newest_ist_timestamp() {
        let m_old = MovieRecord {
            id: None,
            movie_slug: "old".into(),
            title: "Old".into(),
            language: "Malayalam".into(),
            original_language: None,
            release_date: None,
            tmdb_id: None,
            poster_url: None,
            backdrop_url: None,
            trailer_youtube_id: None,
            trailer_url: None,
            director: None,
            synopsis: None,
            cast_summary: None,
            budget_cr: None,
            india_net_cr: 1.0,
            india_gross_cr: None,
            overseas_cr: None,
            worldwide_gross_cr: Some(2.0),
            verdict: None,
            day_count: 1,
            daily_breakdown: vec![],
            primary_source: "cinetracker_bo".into(),
            source_urls: vec![],
            variance_flag: false,
            manual_override: false,
            latest_shows: None,
            latest_occupancy_pct: None,
            last_scraped_at: "2026-11-28T05:00:00Z".into(),
            last_updated: Some("2026-11-28T05:00:00Z".into()),
            // Alphabetically "28 Nov..." > "19 Dec..."!
            last_updated_ist: Some("28 Nov 2026, 10:30 AM IST".into()),
        };
        let mut m_new = m_old.clone();
        m_new.movie_slug = "new".into();
        m_new.last_scraped_at = "2026-12-19T05:30:00Z".into();
        m_new.last_updated = Some("2026-12-19T05:30:00Z".into());
        m_new.last_updated_ist = Some("19 Dec 2026, 11:00 AM IST".into());

        let (utc, ist) = latest_timestamp_from_movies(&[m_old, m_new]).expect("should find newest");
        assert_eq!(utc, "2026-12-19T05:30:00Z");
        assert_eq!(ist, "19 Dec 2026, 11:00 AM IST");
    }
}
