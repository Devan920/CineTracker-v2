//! Headless Rust sync CLI executed by `.github/workflows/data_sync.yml`
//! (and safe for manual local runs) to scrape live Sacnilk collections and
//! upsert atomically into Supabase using `SUPABASE_SERVICE_ROLE_KEY`.

use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

use cinetracker_lib::config::AppConfig;
use cinetracker_lib::models::SyncReport;
use cinetracker_lib::normalizer::now_utc_and_ist;
use cinetracker_lib::scraper::SacnilkScraper;
use cinetracker_lib::supabase::SupabaseClient;
use cinetracker_lib::tmdb;

#[tokio::main]
async fn main() {
    let env_filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(env_filter)
        .with_target(false)
        .try_init();

    let args: Vec<String> = std::env::args().collect();
    let dry_run = args.iter().any(|a| a == "--dry-run");
    let languages: Vec<String> = std::env::var("SYNC_LANGUAGES")
        .ok()
        .map(|s| {
            s.split(',')
                .map(|part| part.trim().to_string())
                .filter(|part| !part.is_empty())
                .collect()
        })
        .filter(|v: &Vec<String>| !v.is_empty())
        .unwrap_or_else(|| {
            vec![
                "Pan-India".to_string(),
                "Malayalam".to_string(),
                "Tamil".to_string(),
            ]
        });

    let cfg = AppConfig::load();
    let (started_at, _) = now_utc_and_ist();
    let timer = Instant::now();

    tracing::info!(
        "Starting CineTracker headless sync (dry_run={dry_run}, languages={}, max_movies={})",
        languages.join(","),
        cfg.scrape_max_movies
    );

    let scraper = match SacnilkScraper::new(
        cfg.scrape_timeout_sec,
        cfg.scrape_max_retries,
        cfg.scrape_concurrency,
        cfg.scrape_min_delay_ms,
        cfg.whitelabel_sources,
    ) {
        Ok(s) => s,
        Err(err) => {
            tracing::error!("Failed to initialize scraper: {err}");
            std::process::exit(1);
        }
    };

    let cancel = Arc::new(AtomicBool::new(false));
    let mut outcome = match scraper
        .scrape(
            &languages,
            cfg.scrape_max_movies,
            cancel,
            |lvl, stage, msg| match lvl {
                "error" => tracing::error!("[{stage}] {msg}"),
                "warn" => tracing::warn!("[{stage}] {msg}"),
                _ => tracing::info!("[{stage}] {msg}"),
            },
            |_stage, _msg, _cur, _tot, _pct| {},
        )
        .await
    {
        Ok(o) => o,
        Err(err) => {
            tracing::error!("Scrape aborted: {err}");
            std::process::exit(1);
        }
    };

    tracing::info!(
        "Scraped {} live movies (discovered={}, errors={})",
        outcome.movies.len(),
        outcome.listings_discovered,
        outcome.scrape_errors
    );

    if outcome.movies.is_empty() {
        tracing::error!("No live movies scraped; exiting non-zero so CI flags the issue.");
        std::process::exit(1);
    }

    if let Some(tmdb_key) = cfg.tmdb_api_key.as_deref() {
        let count = tmdb::enrich_missing_trailers(&mut outcome.movies, tmdb_key).await;
        if count > 0 {
            tracing::info!("Enriched {count} official YouTube trailers via TMDB");
        }
    }

    let mut ott_items = scraper.scrape_ott_releases().await;
    tracing::info!(
        "Scraped {} live OTT releases directly from Sacnilk",
        ott_items.len()
    );
    if ott_items.is_empty() {
        if let Some(tmdb_key) = cfg.tmdb_api_key.as_deref() {
            ott_items = tmdb::fetch_upcoming_ott_releases(tmdb_key, 16).await;
            tracing::info!(
                "Fallback TMDB OTT discovery returned {} items",
                ott_items.len()
            );
        }
    } else if let Some(tmdb_key) = cfg.tmdb_api_key.as_deref() {
        let enriched = tmdb::enrich_ott_releases(&mut ott_items, tmdb_key).await;
        tracing::info!("Enriched {enriched} Sacnilk OTT releases via TMDB");
    }

    if dry_run {
        tracing::info!("Dry-run enabled; skipping Supabase upsert.");
        for m in outcome.movies.iter().take(10) {
            tracing::info!(
                "  • {} ({}) — WW: {:?} Cr | Net: {:.2} Cr | Day {} | Occ: {:?}",
                m.title,
                m.language,
                m.worldwide_gross_cr,
                m.india_net_cr,
                m.day_count,
                m.latest_occupancy_pct
            );
        }
        tracing::info!("Top 10 OTT releases:");
        for o in ott_items.iter().take(10) {
            tracing::info!(
                "  • {} — {} | {:?} | {:?}",
                o.title,
                o.platform,
                o.expected_release_date,
                o.language
            );
        }
    } else {
        let sb = match SupabaseClient::for_write(&cfg, cfg.whitelabel_sources) {
            Ok(c) => c,
            Err(err) => {
                tracing::error!("Supabase write config missing: {err}");
                std::process::exit(1);
            }
        };
        let sync_stats = match sb
            .sync_records(&outcome.movies, &|lvl, stage, msg| match lvl {
                "error" => tracing::error!("[{stage}] {msg}"),
                "warn" => tracing::warn!("[{stage}] {msg}"),
                _ => tracing::info!("[{stage}] {msg}"),
            })
            .await
        {
            Ok(st) => {
                tracing::info!(
                    "Supabase upsert OK: {} movies ({} locked), {} daily rows",
                    st.upserted,
                    st.manual_override_locked,
                    st.daily_rows_synced
                );
                st
            }
            Err(err) => {
                tracing::error!("Supabase upsert failed: {err}");
                std::process::exit(1);
            }
        };

        let (finished_at, finished_at_ist) = now_utc_and_ist();
        let report = SyncReport {
            started_at,
            finished_at,
            finished_at_ist,
            duration_ms: timer.elapsed().as_millis() as u64,
            trigger_mode: "cli".to_string(),
            source_mode: "supabase+upsert".to_string(),
            status: if outcome.scrape_errors > 0 {
                "partial".to_string()
            } else {
                "success".to_string()
            },
            listings_discovered: outcome.listings_discovered,
            movies_scraped: outcome.movies.len(),
            scrape_errors: outcome.scrape_errors,
            sync_stats,
            warnings: outcome.warnings,
            error_message: None,
        };
        sb.record_sync_run(&report).await;

        if !ott_items.is_empty() {
            match sb.sync_ott_releases(&ott_items).await {
                Ok(n) => tracing::info!("Synced {n} live Sacnilk OTT releases to Supabase"),
                Err(err) => tracing::warn!("OTT releases sync skipped: {err}"),
            }
        }
    }
}
