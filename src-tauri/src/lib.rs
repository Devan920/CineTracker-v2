pub mod cache;
#[cfg(feature = "app")]
pub mod commands;
pub mod config;
pub mod error;
pub mod models;
pub mod normalizer;
pub mod scraper;
pub mod supabase;
pub mod tls;
pub mod tmdb;
pub mod updater;

#[cfg(feature = "app")]
mod app_runtime {
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    use tauri::{Emitter, Manager};
    use tokio::sync::{Notify, RwLock};
    use tokio::time::{interval, MissedTickBehavior};
    use tracing_subscriber::EnvFilter;

    use crate::cache::LocalCache;
    use crate::commands::{self, execute_sync, refresh_from_supabase, AppState, RuntimeData};
    use crate::config::AppConfig;
    use crate::models::AppSettings;
    use crate::updater;

    /// Background async loop using `tokio::time::interval` to refresh live box office
    /// data every 30–60 minutes (configurable) without blocking or freezing the UI.
    fn spawn_auto_refresh_loop(app: tauri::AppHandle, state: AppState) {
        tauri::async_runtime::spawn(async move {
            loop {
                let mins = state.inner.read().await.settings.auto_refresh_minutes;
                if mins == 0 {
                    state.scheduler_notify.notified().await;
                    continue;
                }

                state.recompute_next_refresh().await;
                let mut ticker = interval(Duration::from_secs(mins * 60));
                ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);
                // Skip immediate t=0 tick; startup task handles initial cloud hydration.
                ticker.tick().await;

                loop {
                    tokio::select! {
                        _ = ticker.tick() => {
                            if state
                                .is_syncing
                                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                                .is_err()
                            {
                                continue;
                            }
                            if state.config.can_read_supabase() {
                                if let Err(err) = refresh_from_supabase(&app, &state, "auto", true).await {
                                    let mut guard = state.inner.write().await;
                                    if !guard.movies.is_empty() {
                                        guard.is_offline_cache = true;
                                    }
                                    drop(guard);
                                    state
                                        .push_log(
                                            &app,
                                            "warn",
                                            "auto",
                                            format!("Auto-refresh failed (keeping cached data): {err}"),
                                        )
                                        .await;
                                    let snap = state.snapshot().await;
                                    let _ = app.emit("data://updated", &snap);
                                }
                                state.is_syncing.store(false, Ordering::SeqCst);
                            } else {
                                state.is_syncing.store(false, Ordering::SeqCst);
                                let _ = execute_sync(app.clone(), state.clone(), "auto").await;
                            }
                            state.recompute_next_refresh().await;
                        }
                        _ = state.scheduler_notify.notified() => {
                            break;
                        }
                    }
                }
            }
        });
    }

    /// Non-blocking startup hydration from live Supabase (offline-first: keeps local cache on failure).
    fn spawn_startup_refresh(app: tauri::AppHandle, state: AppState) {
        if !state.config.can_read_supabase() {
            return;
        }
        tauri::async_runtime::spawn(async move {
            if state
                .is_syncing
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_err()
            {
                return;
            }
            if let Err(err) = refresh_from_supabase(&app, &state, "startup", true).await {
                let mut guard = state.inner.write().await;
                if !guard.movies.is_empty() {
                    guard.is_offline_cache = true;
                }
                drop(guard);
                state
                    .push_log(
                        &app,
                        "warn",
                        "startup",
                        format!("Offline mode — showing cached snapshot ({err})"),
                    )
                    .await;
                let snap = state.snapshot().await;
                let _ = app.emit("data://updated", &snap);
            }
            state.is_syncing.store(false, Ordering::SeqCst);
        });
    }

    /// Non-blocking OTA update check against GitHub Releases shortly after app launch.
    fn spawn_startup_update_check(app: tauri::AppHandle, state: AppState) {
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_secs(4)).await;
            match updater::check_latest_release().await {
                Ok(info) if info.available => {
                    state.inner.write().await.pending_update = Some(info.clone());
                    let _ = app.emit("updater://available", &info);
                    state
                        .push_log(
                            &app,
                            "info",
                            "updater",
                            format!("New release v{} available on GitHub", info.latest_version),
                        )
                        .await;
                }
                Ok(_) => {}
                Err(err) => {
                    state
                        .push_log(
                            &app,
                            "warn",
                            "updater",
                            format!("Update check skipped: {err}"),
                        )
                        .await;
                }
            }
        });
    }

    pub fn run() {
        let env_filter =
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
        let _ = tracing_subscriber::fmt()
            .with_env_filter(env_filter)
            .with_target(false)
            .try_init();

        let cfg = Arc::new(AppConfig::load());

        tauri::Builder::default()
            .setup(move |app| {
                let data_dir = app
                    .path()
                    .app_data_dir()
                    .unwrap_or_else(|_| std::env::temp_dir().join("cinetracker"));
                let cache = Arc::new(LocalCache::new(data_dir));

                let default_settings = AppSettings {
                    max_movies: cfg.scrape_max_movies,
                    whitelabel_sources: cfg.whitelabel_sources,
                    ..AppSettings::default()
                };

                let (cached, settings) = tauri::async_runtime::block_on(async {
                    let c = cache.load_snapshot().await;
                    let s = cache.load_settings(default_settings).await;
                    (c, s)
                });

                let has_cached = !cached.movies.is_empty();
                let state = AppState {
                    config: cfg.clone(),
                    cache,
                    inner: Arc::new(RwLock::new(RuntimeData {
                        movies: cached.movies,
                        ott_releases: cached.ott_releases,
                        last_updated: cached.last_updated,
                        last_updated_ist: cached.last_updated_ist,
                        last_report: cached.last_report,
                        logs: VecDeque::new(),
                        settings,
                        is_offline_cache: has_cached,
                        next_auto_refresh_at: None,
                        pending_update: None,
                    })),
                    is_syncing: Arc::new(AtomicBool::new(false)),
                    cancel_flag: Arc::new(AtomicBool::new(false)),
                    scheduler_notify: Arc::new(Notify::new()),
                };

                app.manage(state.clone());
                spawn_startup_refresh(app.handle().clone(), state.clone());
                spawn_auto_refresh_loop(app.handle().clone(), state.clone());
                spawn_startup_update_check(app.handle().clone(), state);
                Ok(())
            })
            .invoke_handler(tauri::generate_handler![
                commands::get_box_office_data,
                commands::get_ott_releases,
                commands::get_last_updated,
                commands::sync_now,
                commands::cancel_sync,
                commands::check_for_update,
                commands::download_and_install_update,
                commands::update_settings,
                commands::resolve_movie_trailer,
                commands::lookup_official_trailer,
                commands::open_external_url,
            ])
            .run(tauri::generate_context!())
            .expect("error while running CineTracker");
    }
}

#[cfg(feature = "app")]
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    app_runtime::run();
}
