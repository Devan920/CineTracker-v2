use std::collections::{HashMap, HashSet};
use std::time::Duration;

use reqwest::header::{HeaderMap, HeaderValue, CACHE_CONTROL, CONTENT_TYPE, PRAGMA};
use reqwest::Client;
use serde_json::{Map, Value};

use crate::config::AppConfig;
use crate::error::{AppError, AppResult};
use crate::models::{MovieRecord, OttRelease, SupabaseSyncStats, SyncReport};
use crate::normalizer::{format_utc_to_ist, now_utc_and_ist, sanitize_source_name};
use crate::tls::build_http_client;

/// Financial fields preserved when an existing Supabase row has `manual_override = true`.
const LOCKED_FINANCIAL_FIELDS: &[&str] = &[
    "india_net_cr",
    "india_gross_cr",
    "overseas_cr",
    "worldwide_gross_cr",
    "budget_cr",
    "day_count",
    "daily_breakdown",
    "verdict",
    "manual_override",
    "variance_flag",
];

/// Optional additive columns introduced in `supabase/migrations/002_mobile_sync_and_rls.sql`.
/// If absent in an older database schema, the client drops them gracefully instead of failing.
const OPTIONAL_COLUMNS: &[&str] = &[
    "last_updated_ist",
    "last_updated",
    "latest_occupancy_pct",
    "latest_shows",
    "trailer_youtube_id",
    "trailer_url",
];

const SELECT_BASE_COLUMNS: &[&str] = &[
    "id",
    "movie_slug",
    "poster_url",
    "backdrop_url",
    "trailer_youtube_id",
    "trailer_url",
    "india_net_cr",
    "india_gross_cr",
    "overseas_cr",
    "worldwide_gross_cr",
    "budget_cr",
    "day_count",
    "daily_breakdown",
    "verdict",
    "manual_override",
    "variance_flag",
];

/// Strictly public columns granted to `anon` on `public.movies` (omits `source_urls` for RLS hardening).
const PUBLIC_READ_BASE_COLUMNS: &str = "id,movie_slug,title,language,original_language,release_date,tmdb_id,poster_url,backdrop_url,cast_summary,budget_cr,india_net_cr,india_gross_cr,overseas_cr,worldwide_gross_cr,verdict,day_count,daily_breakdown,primary_source,variance_flag,manual_override,last_scraped_at";

/// Public-safe columns on `public.ott_releases`.
const OTT_PUBLIC_COLUMNS: &str = "id,slug,title,platform,expected_release_date,language,genre,poster_url,tmdb_id,trailer_url,trailer_youtube_id,last_updated";

pub struct SupabaseClient {
    base_url: String,
    api_key: String,
    can_write: bool,
    client: Client,
    batch_size: usize,
    whitelabel: bool,
}

impl SupabaseClient {
    /// Creates a read-only client (prefers `SUPABASE_ANON_KEY`, safe for mobile clients).
    pub fn for_read(cfg: &AppConfig, whitelabel: bool) -> AppResult<Self> {
        let base_url = cfg
            .supabase_url
            .clone()
            .ok_or_else(|| AppError::Config("SUPABASE_URL is not configured".to_string()))?;
        let api_key = cfg
            .read_key()
            .map(String::from)
            .ok_or_else(|| AppError::Config("SUPABASE_ANON_KEY is not configured".to_string()))?;
        Self::new_inner(
            base_url,
            api_key,
            cfg.can_write_supabase(),
            cfg.supabase_batch_size,
            whitelabel,
        )
    }

    /// Creates a privileged write client (strictly requires `SUPABASE_SERVICE_ROLE_KEY`).
    pub fn for_write(cfg: &AppConfig, whitelabel: bool) -> AppResult<Self> {
        let base_url = cfg
            .supabase_url
            .clone()
            .ok_or_else(|| AppError::Config("SUPABASE_URL is not configured".to_string()))?;
        let api_key = cfg.supabase_service_role_key.clone().ok_or_else(|| {
            AppError::Config("SUPABASE_SERVICE_ROLE_KEY is required for writes".to_string())
        })?;
        Self::new_inner(base_url, api_key, true, cfg.supabase_batch_size, whitelabel)
    }

    fn new_inner(
        base_url: String,
        api_key: String,
        can_write: bool,
        batch_size: usize,
        whitelabel: bool,
    ) -> AppResult<Self> {
        let mut headers = HeaderMap::new();
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        headers.insert(
            CACHE_CONTROL,
            HeaderValue::from_static("no-store, no-cache, must-revalidate"),
        );
        headers.insert(PRAGMA, HeaderValue::from_static("no-cache"));

        let client =
            build_http_client(headers, Duration::from_secs(12), Duration::from_secs(30), 4)?;

        Ok(Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key,
            can_write,
            client,
            batch_size,
            whitelabel,
        })
    }

    fn rest_url(&self, table: &str) -> String {
        format!("{}/rest/v1/{table}", self.base_url)
    }

    fn auth_request(&self, builder: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        builder
            .header("apikey", &self.api_key)
            .bearer_auth(&self.api_key)
    }

    fn detect_missing_optional_col(body: &str) -> Option<&'static str> {
        let low = body.to_lowercase();
        let is_missing_or_ungranted_col = low.contains("pgrst204")
            || low.contains("42703")
            || low.contains("42501")
            || low.contains("does not exist")
            || low.contains("permission denied")
            || low.contains("schema cache");
        if !is_missing_or_ungranted_col {
            return None;
        }
        OPTIONAL_COLUMNS
            .iter()
            .copied()
            .find(|col| low.contains(col))
    }

    /// Fetch latest stored movies from Supabase PostgREST using public-safe columns,
    /// `no-store` cache headers, automatic optional-column fallback, and max 2 retries
    /// with exponential backoff on transient network / 429 / 5xx failures.
    pub async fn fetch_movies(&self, limit: usize) -> AppResult<Vec<MovieRecord>> {
        let mut omitted: HashSet<String> = HashSet::new();
        let max_retries: usize = 2;

        loop {
            let mut cols = PUBLIC_READ_BASE_COLUMNS.to_string();
            for opt in OPTIONAL_COLUMNS {
                if !omitted.contains(*opt) {
                    cols.push(',');
                    cols.push_str(opt);
                }
            }

            let mut attempt: usize = 0;
            let resp = loop {
                match self
                    .auth_request(self.client.get(self.rest_url("movies")))
                    .header(CACHE_CONTROL, "no-store, no-cache")
                    .header(PRAGMA, "no-cache")
                    .query(&[
                        ("select", cols.as_str()),
                        (
                            "order",
                            "last_scraped_at.desc.nullslast,release_date.desc.nullslast,worldwide_gross_cr.desc.nullslast",
                        ),
                        ("limit", &limit.to_string()),
                    ])
                    .send()
                    .await
                {
                    Ok(r) => {
                        let st = r.status();
                        let transient =
                            st.is_server_error() || st == reqwest::StatusCode::TOO_MANY_REQUESTS;
                        if transient && attempt < max_retries {
                            let delay_ms = 400_u64 * (1_u64 << attempt);
                            attempt += 1;
                            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                            continue;
                        }
                        break r;
                    }
                    Err(err) => {
                        let retryable = err.is_timeout() || err.is_connect() || err.is_request();
                        if retryable && attempt < max_retries {
                            let delay_ms = 400_u64 * (1_u64 << attempt);
                            attempt += 1;
                            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                            continue;
                        }
                        return Err(AppError::Http(err));
                    }
                }
            };

            let status = resp.status();
            if status.is_success() {
                let mut rows = resp.json::<Vec<MovieRecord>>().await?;
                for row in &mut rows {
                    if row.last_updated.is_none() {
                        row.last_updated = Some(row.last_scraped_at.clone());
                    }
                    if row.last_updated_ist.is_none() {
                        row.last_updated_ist =
                            row.last_updated.as_deref().and_then(format_utc_to_ist);
                    }
                }
                return Ok(rows);
            }

            let body = resp.text().await.unwrap_or_default();
            if let Some(missing) = Self::detect_missing_optional_col(&body) {
                if omitted.insert(missing.to_string()) {
                    tracing::warn!(
                        "Omitting unavailable/ungranted column 'movies.{missing}' from read query"
                    );
                    continue;
                }
            }
            return Err(AppError::Supabase {
                status: status.as_u16(),
                message: truncate_error(&body),
            });
        }
    }

    fn is_missing_table_error(status: reqwest::StatusCode, body: &str) -> bool {
        if status == reqwest::StatusCode::NOT_FOUND {
            return true;
        }
        let low = body.to_lowercase();
        low.contains("pgrst205")
            || low.contains("42p01")
            || low.contains("could not find the table")
            || low.contains("does not exist")
    }

    /// Fetch live upcoming/recent OTT releases from `public.ott_releases`.
    /// Returns an empty list cleanly if migration `004_ott_releases.sql` has not been applied yet.
    pub async fn fetch_ott_releases(&self, limit: usize) -> AppResult<Vec<OttRelease>> {
        let max_retries: usize = 2;
        let mut attempt: usize = 0;

        let resp = loop {
            match self
                .auth_request(self.client.get(self.rest_url("ott_releases")))
                .header(CACHE_CONTROL, "no-store, no-cache")
                .header(PRAGMA, "no-cache")
                .query(&[
                    ("select", OTT_PUBLIC_COLUMNS),
                    (
                        "order",
                        "expected_release_date.desc.nullslast,last_updated.desc.nullslast,title.asc",
                    ),
                    ("limit", &limit.to_string()),
                ])
                .send()
                .await
            {
                Ok(r) => {
                    let st = r.status();
                    let transient =
                        st.is_server_error() || st == reqwest::StatusCode::TOO_MANY_REQUESTS;
                    if transient && attempt < max_retries {
                        let delay_ms = 400_u64 * (1_u64 << attempt);
                        attempt += 1;
                        tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                        continue;
                    }
                    break r;
                }
                Err(err) => {
                    let retryable = err.is_timeout() || err.is_connect() || err.is_request();
                    if retryable && attempt < max_retries {
                        let delay_ms = 400_u64 * (1_u64 << attempt);
                        attempt += 1;
                        tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                        continue;
                    }
                    return Err(AppError::Http(err));
                }
            }
        };

        let status = resp.status();
        if status.is_success() {
            let rows = resp.json::<Vec<OttRelease>>().await?;
            return Ok(rows);
        }

        let body = resp.text().await.unwrap_or_default();
        if Self::is_missing_table_error(status, &body) {
            tracing::info!("Table 'public.ott_releases' unavailable yet; returning empty OTT feed");
            return Ok(Vec::new());
        }
        Err(AppError::Supabase {
            status: status.as_u16(),
            message: truncate_error(&body),
        })
    }

    /// Upsert live OTT releases keyed on unique `slug`. Soft-returns `Ok(0)` if the table is absent.
    pub async fn sync_ott_releases(&self, items: &[OttRelease]) -> AppResult<usize> {
        if !self.can_write || items.is_empty() {
            return Ok(0);
        }
        let mut dedup: HashMap<&str, &OttRelease> = HashMap::new();
        for item in items {
            if !item.slug.trim().is_empty() && !item.title.trim().is_empty() {
                dedup.insert(item.slug.as_str(), item);
            }
        }
        let (now_utc, _) = now_utc_and_ist();
        let payloads: Vec<Value> = dedup
            .into_values()
            .map(|it| {
                serde_json::json!({
                    "slug": it.slug,
                    "title": it.title,
                    "platform": it.platform,
                    "expected_release_date": it.expected_release_date,
                    "language": it.language,
                    "genre": it.genre,
                    "poster_url": it.poster_url,
                    "tmdb_id": it.tmdb_id,
                    "trailer_url": it.trailer_url,
                    "trailer_youtube_id": it.trailer_youtube_id,
                    "last_updated": it.last_updated.as_deref().unwrap_or(now_utc.as_str()),
                    "updated_at": now_utc,
                })
            })
            .collect();

        if payloads.is_empty() {
            return Ok(0);
        }

        let resp = self
            .auth_request(self.client.post(self.rest_url("ott_releases")))
            .query(&[("on_conflict", "slug")])
            .header("Prefer", "resolution=merge-duplicates,return=minimal")
            .json(&payloads)
            .send()
            .await?;

        let status = resp.status();
        if status.is_success() {
            return Ok(payloads.len());
        }
        let body = resp.text().await.unwrap_or_default();
        if Self::is_missing_table_error(status, &body) {
            tracing::warn!(
                "Skipping ott_releases upsert: apply supabase/migrations/004_ott_releases.sql first"
            );
            return Ok(0);
        }
        Err(AppError::Supabase {
            status: status.as_u16(),
            message: truncate_error(&body),
        })
    }

    async fn fetch_existing_rows(
        &self,
        slugs: &[String],
        omitted_cols: &mut HashSet<String>,
    ) -> AppResult<HashMap<String, Value>> {
        let mut existing: HashMap<String, Value> = HashMap::new();
        if slugs.is_empty() {
            return Ok(existing);
        }

        for chunk in slugs.chunks(self.batch_size) {
            let filter = format!(
                "in.({})",
                chunk
                    .iter()
                    .map(|s| format!("\"{}\"", s.replace('"', "")))
                    .collect::<Vec<_>>()
                    .join(",")
            );

            loop {
                let select_cols: Vec<&str> = SELECT_BASE_COLUMNS
                    .iter()
                    .copied()
                    .filter(|c| !omitted_cols.contains(*c))
                    .collect();
                let resp = self
                    .auth_request(self.client.get(self.rest_url("movies")))
                    .query(&[
                        ("select", select_cols.join(",")),
                        ("movie_slug", filter.clone()),
                    ])
                    .send()
                    .await?;

                let status = resp.status();
                if status.is_success() {
                    let rows = resp
                        .json::<Vec<Value>>()
                        .await
                        .map_err(|e| AppError::Supabase {
                            status: status.as_u16(),
                            message: format!("Malformed existing-rows response: {e}"),
                        })?;
                    for row in rows {
                        if let Some(slug) = row.get("movie_slug").and_then(Value::as_str) {
                            existing.insert(slug.to_string(), row);
                        }
                    }
                    break;
                }

                let body = resp.text().await.unwrap_or_default();
                if let Some(missing) = Self::detect_missing_optional_col(&body) {
                    if omitted_cols.insert(missing.to_string()) {
                        continue;
                    }
                }
                return Err(AppError::Supabase {
                    status: status.as_u16(),
                    message: truncate_error(&body),
                });
            }
        }

        Ok(existing)
    }

    /// Atomic batch upsert on unique `movie_slug` + `daily_collections`, always stamping
    /// `last_scraped_at`, `last_updated` (UTC), and `last_updated_ist` (IST).
    pub async fn sync_records<FLog>(
        &self,
        records: &[MovieRecord],
        on_log: &FLog,
    ) -> AppResult<SupabaseSyncStats>
    where
        FLog: Fn(&str, &str, String),
    {
        if !self.can_write {
            return Err(AppError::Config(
                "SUPABASE_SERVICE_ROLE_KEY is required to upsert rows".to_string(),
            ));
        }

        let mut stats = SupabaseSyncStats::default();
        if records.is_empty() {
            return Ok(stats);
        }

        // Deduplicate by `movie_slug` within the batch to avoid PostgREST conflict collisions.
        let mut dedup_map: HashMap<&str, &MovieRecord> = HashMap::new();
        for rec in records {
            dedup_map.insert(&rec.movie_slug, rec);
        }
        let deduped: Vec<&MovieRecord> = dedup_map.into_values().collect();

        let (now_utc, now_ist) = now_utc_and_ist();
        let mut omitted_cols: HashSet<String> = HashSet::new();
        let slugs: Vec<String> = deduped.iter().map(|r| r.movie_slug.clone()).collect();

        let existing_by_slug = self.fetch_existing_rows(&slugs, &mut omitted_cols).await?;
        let mut slug_to_id: HashMap<String, String> = existing_by_slug
            .iter()
            .filter_map(|(slug, row)| {
                row.get("id")
                    .and_then(Value::as_str)
                    .map(|id| (slug.clone(), id.to_string()))
            })
            .collect();

        let mut locked_slugs: HashSet<String> = HashSet::new();
        let mut payloads: Vec<Map<String, Value>> = Vec::with_capacity(deduped.len());

        for rec in &deduped {
            let mut obj = movie_to_supabase_map(rec, &now_utc, &now_ist, self.whitelabel);

            if let Some(existing) = existing_by_slug.get(&rec.movie_slug) {
                for media_col in [
                    "poster_url",
                    "backdrop_url",
                    "trailer_youtube_id",
                    "trailer_url",
                ] {
                    let is_empty = obj
                        .get(media_col)
                        .map(|v| v.is_null() || v.as_str() == Some(""))
                        .unwrap_or(true);
                    if is_empty {
                        if let Some(prev) = existing.get(media_col).filter(|v| !v.is_null()) {
                            obj.insert(media_col.to_string(), prev.clone());
                        }
                    }
                }

                if existing
                    .get("manual_override")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                {
                    for field in LOCKED_FINANCIAL_FIELDS {
                        if let Some(val) = existing.get(*field) {
                            obj.insert((*field).to_string(), val.clone());
                        }
                    }
                    obj.insert("manual_override".to_string(), Value::Bool(true));
                    locked_slugs.insert(rec.movie_slug.clone());
                    stats.manual_override_locked += 1;
                    on_log(
                        "info",
                        "supabase",
                        format!(
                            "manual_override locked '{}' — refreshed metadata & timestamps only",
                            rec.movie_slug
                        ),
                    );
                }
            }

            payloads.push(obj);
        }

        for chunk in payloads.chunks(self.batch_size) {
            loop {
                let cleaned_chunk: Vec<Map<String, Value>> = chunk
                    .iter()
                    .map(|row| {
                        let mut c = row.clone();
                        for col in &omitted_cols {
                            c.remove(col);
                        }
                        c
                    })
                    .collect();

                let resp = self
                    .auth_request(self.client.post(self.rest_url("movies")))
                    .query(&[("on_conflict", "movie_slug")])
                    .header(
                        "Prefer",
                        "resolution=merge-duplicates,return=representation",
                    )
                    .json(&cleaned_chunk)
                    .send()
                    .await?;

                let status = resp.status();
                if status.is_success() {
                    let returned = resp.json::<Vec<Value>>().await.unwrap_or_default();
                    for row in returned {
                        if let (Some(slug), Some(id)) = (
                            row.get("movie_slug").and_then(Value::as_str),
                            row.get("id").and_then(Value::as_str),
                        ) {
                            slug_to_id.insert(slug.to_string(), id.to_string());
                        }
                    }
                    stats.upserted += cleaned_chunk.len();
                    break;
                }

                let body = resp.text().await.unwrap_or_default();
                if let Some(missing) = Self::detect_missing_optional_col(&body) {
                    if omitted_cols.insert(missing.to_string()) {
                        on_log(
                            "warn",
                            "supabase",
                            format!(
                                "Column 'movies.{missing}' missing; omitting until supabase/migrations/002_mobile_sync_and_rls.sql is applied"
                            ),
                        );
                        continue;
                    }
                }
                return Err(AppError::Supabase {
                    status: status.as_u16(),
                    message: truncate_error(&body),
                });
            }
        }

        // Sync normalized day-wise rows for non-locked movies (deduplicated per movie/day
        // so PostgREST never hits "ON CONFLICT DO UPDATE cannot affect row a second time").
        let mut daily_rows: Vec<Value> = Vec::new();
        for rec in &deduped {
            if locked_slugs.contains(&rec.movie_slug) {
                continue;
            }
            let Some(movie_id) = slug_to_id.get(&rec.movie_slug) else {
                continue;
            };
            let mut seen_days: HashSet<i32> = HashSet::new();
            for entry in &rec.daily_breakdown {
                if !seen_days.insert(entry.day) {
                    continue;
                }
                daily_rows.push(serde_json::json!({
                    "movie_id": movie_id,
                    "movie_slug": rec.movie_slug,
                    "day_number": entry.day,
                    "collection_date": entry.date,
                    "india_net_cr": entry.india_net_cr,
                    "change_pct": entry.change_pct,
                }));
            }
        }

        for chunk in daily_rows.chunks(self.batch_size * 2) {
            let resp = self
                .auth_request(self.client.post(self.rest_url("daily_collections")))
                .query(&[("on_conflict", "movie_id,day_number")])
                .header("Prefer", "resolution=merge-duplicates,return=minimal")
                .json(chunk)
                .send()
                .await?;
            let status = resp.status();
            if !status.is_success() {
                let body = resp.text().await.unwrap_or_default();
                on_log(
                    "warn",
                    "supabase",
                    format!(
                        "daily_collections batch upsert failed (HTTP {}): {}",
                        status.as_u16(),
                        truncate_error(&body)
                    ),
                );
                break;
            }
            stats.daily_rows_synced += chunk.len();
        }

        stats.optional_columns_missing = omitted_cols.into_iter().collect();
        stats.optional_columns_missing.sort();
        Ok(stats)
    }

    pub async fn record_sync_run(&self, report: &SyncReport) {
        if !self.can_write {
            return;
        }
        let payload = serde_json::json!({
            "started_at": report.started_at,
            "finished_at": report.finished_at,
            "trigger_mode": report.trigger_mode,
            "status": report.status,
            "movies_scraped": report.movies_scraped,
            "movies_upserted": report.sync_stats.upserted,
            "daily_rows_synced": report.sync_stats.daily_rows_synced,
            "manual_locked": report.sync_stats.manual_override_locked,
            "error_count": report.scrape_errors,
            "duration_ms": report.duration_ms as i64,
            "client_version": env!("CARGO_PKG_VERSION"),
            "summary": report.error_message.as_deref().unwrap_or("OK"),
        });

        let _ = self
            .auth_request(self.client.post(self.rest_url("sync_runs")))
            .header("Prefer", "return=minimal")
            .json(&payload)
            .send()
            .await;
    }
}

fn movie_to_supabase_map(
    rec: &MovieRecord,
    now_utc: &str,
    now_ist: &str,
    whitelabel: bool,
) -> Map<String, Value> {
    let mut map = Map::new();
    map.insert("movie_slug".into(), Value::String(rec.movie_slug.clone()));
    map.insert("title".into(), Value::String(rec.title.clone()));
    map.insert("language".into(), Value::String(rec.language.clone()));
    map.insert(
        "original_language".into(),
        serde_json::to_value(&rec.original_language).unwrap_or(Value::Null),
    );
    map.insert(
        "release_date".into(),
        match rec.release_date.as_deref().filter(|s| !s.is_empty()) {
            Some(d) => Value::String(d.to_string()),
            None => Value::Null,
        },
    );
    map.insert(
        "tmdb_id".into(),
        serde_json::to_value(rec.tmdb_id).unwrap_or(Value::Null),
    );
    map.insert(
        "poster_url".into(),
        serde_json::to_value(&rec.poster_url).unwrap_or(Value::Null),
    );
    map.insert(
        "backdrop_url".into(),
        serde_json::to_value(&rec.backdrop_url).unwrap_or(Value::Null),
    );
    map.insert(
        "trailer_youtube_id".into(),
        serde_json::to_value(&rec.trailer_youtube_id).unwrap_or(Value::Null),
    );
    map.insert(
        "trailer_url".into(),
        serde_json::to_value(&rec.trailer_url).unwrap_or(Value::Null),
    );
    map.insert(
        "cast_summary".into(),
        serde_json::to_value(&rec.cast_summary).unwrap_or(Value::Null),
    );
    map.insert(
        "budget_cr".into(),
        serde_json::to_value(rec.budget_cr).unwrap_or(Value::Null),
    );
    map.insert(
        "india_net_cr".into(),
        serde_json::to_value(rec.india_net_cr).unwrap_or(Value::from(0.0)),
    );
    map.insert(
        "india_gross_cr".into(),
        serde_json::to_value(rec.india_gross_cr).unwrap_or(Value::Null),
    );
    map.insert(
        "overseas_cr".into(),
        serde_json::to_value(rec.overseas_cr).unwrap_or(Value::Null),
    );
    map.insert(
        "worldwide_gross_cr".into(),
        serde_json::to_value(rec.worldwide_gross_cr).unwrap_or(Value::Null),
    );
    map.insert(
        "verdict".into(),
        serde_json::to_value(&rec.verdict).unwrap_or(Value::Null),
    );
    map.insert("day_count".into(), Value::from(rec.day_count));
    map.insert(
        "daily_breakdown".into(),
        serde_json::to_value(&rec.daily_breakdown).unwrap_or_else(|_| Value::Array(vec![])),
    );
    map.insert(
        "primary_source".into(),
        Value::String(sanitize_source_name(&rec.primary_source, whitelabel)),
    );
    map.insert(
        "source_urls".into(),
        serde_json::to_value(&rec.source_urls).unwrap_or_else(|_| Value::Array(vec![])),
    );
    map.insert("variance_flag".into(), Value::Bool(rec.variance_flag));
    map.insert("manual_override".into(), Value::Bool(rec.manual_override));
    map.insert(
        "latest_shows".into(),
        serde_json::to_value(rec.latest_shows).unwrap_or(Value::Null),
    );
    map.insert(
        "latest_occupancy_pct".into(),
        serde_json::to_value(rec.latest_occupancy_pct).unwrap_or(Value::Null),
    );
    map.insert("last_scraped_at".into(), Value::String(now_utc.to_string()));
    map.insert("last_updated".into(), Value::String(now_utc.to_string()));
    map.insert(
        "last_updated_ist".into(),
        Value::String(now_ist.to_string()),
    );
    map
}

fn truncate_error(body: &str) -> String {
    let compact = body.trim().replace('\n', " ");
    let mut chars = compact.chars();
    let truncated: String = chars.by_ref().take(260).collect();
    if chars.next().is_some() {
        format!("{truncated}…")
    } else {
        compact
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_postgrest_missing_optional_column() {
        let err = r#"{"code":"PGRST204","message":"Could not find the 'last_updated_ist' column of 'movies' in the schema cache"}"#;
        assert_eq!(
            SupabaseClient::detect_missing_optional_col(err),
            Some("last_updated_ist")
        );
        let denied = r#"{"code":"42501","message":"permission denied for column trailer_url of relation movies"}"#;
        assert_eq!(
            SupabaseClient::detect_missing_optional_col(denied),
            Some("trailer_url")
        );
        let unrelated = r#"{"code":"23505","message":"duplicate key value"}"#;
        assert_eq!(SupabaseClient::detect_missing_optional_col(unrelated), None);
    }

    #[test]
    fn truncates_utf8_errors_safely() {
        let long_rupee = "₹".repeat(300);
        let out = truncate_error(&long_rupee);
        assert!(out.ends_with('…'));
        assert_eq!(out.chars().count(), 261);
    }
}
