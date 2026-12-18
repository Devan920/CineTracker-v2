use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use chrono::{Duration, Utc};
use tauri::{AppHandle, Emitter, State};
use tokio::sync::{Notify, RwLock};

use crate::cache::LocalCache;
use crate::config::AppConfig;
use crate::error::{AppError, UiError};
use crate::models::{
    AppSettings, DashboardSnapshot, LastUpdatedInfo, LocalCacheSnapshot, MovieRecord,
    SupabaseSyncStats, SyncLogEntry, SyncProgressEvent, SyncReport, UpdateInfo,
    UpdateProgressEvent,
};
use crate::normalizer::{format_utc_to_ist, now_utc_and_ist};
use crate::scraper::SacnilkScraper;
use crate::supabase::SupabaseClient;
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
        last_updated: String,
        last_updated_ist: String,
        report: Option<SyncReport>,
        offline: bool,
    ) {
        let snap = LocalCacheSnapshot {
            movies: movies.clone(),
            last_updated: Some(last_updated.clone()),
            last_updated_ist: Some(last_updated_ist.clone()),
            last_report: report.clone(),
        };
        {
            let mut guard = self.inner.write().await;
            guard.movies = movies;
            guard.last_updated = Some(last_updated);
            guard.last_updated_ist = Some(last_updated_ist);
            if let Some(r) = report {
                guard.last_report = Some(r);
            }
            guard.is_offline_cache = offline;
        }
        let _ = self.cache.save_snapshot(&snap).await;
    }
}

/// Fast cloud refresh from Supabase PostgREST (used on startup and background interval).
pub async fn refresh_from_supabase(
    app: &AppHandle,
    state: &AppState,
    trigger_mode: &str,
) -> Result<usize, AppError> {
    let whitelabel = state.inner.read().await.settings.whitelabel_sources;
    let sb = SupabaseClient::for_read(&state.config, whitelabel)?;
    let movies = sb.fetch_movies(120).await?;

    if movies.is_empty() {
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

    let (now_utc, now_ist) = now_utc_and_ist();
    let newest_utc = movies
        .iter()
        .filter_map(|m| {
            m.last_updated
                .clone()
                .or_else(|| Some(m.last_scraped_at.clone()))
        })
        .max()
        .unwrap_or(now_utc);
    let newest_ist = movies
        .iter()
        .filter_map(|m| m.last_updated_ist.clone())
        .max()
        .or_else(|| format_utc_to_ist(&newest_utc))
        .unwrap_or(now_ist);

    let count = movies.len();
    let existing_report = state.inner.read().await.last_report.clone();
    state
        .persist_movies(movies, newest_utc, newest_ist, existing_report, false)
        .await;

    state
        .push_log(
            app,
            "success",
            "supabase",
            format!("Refreshed {count} live movies from Supabase ({trigger_mode})"),
        )
        .await;
    let snapshot = state.snapshot().await;
    let _ = app.emit("data://updated", &snapshot);
    let _ = app.emit("sync://complete", &snapshot);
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
            match refresh_from_supabase(&app, &state, trigger_mode).await {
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
    if info.available {
        state.inner.write().await.pending_update = Some(info.clone());
    }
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

    let app_prog = app.clone();
    let result = updater::download_and_install_apk(&info, state.cache.base_dir(), move |ev| {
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
