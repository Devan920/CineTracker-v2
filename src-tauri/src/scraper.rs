use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use chrono::{Datelike, NaiveDate, Utc};
use futures::stream::{self, StreamExt};
use regex::Regex;
use reqwest::header::{
    HeaderMap, HeaderValue, ACCEPT, ACCEPT_LANGUAGE, CACHE_CONTROL, PRAGMA, REFERER, RETRY_AFTER,
    USER_AGENT,
};
use reqwest::{Client, StatusCode};
use scraper::{ElementRef, Html, Selector};
use serde_json::Value;
use tokio::sync::{Mutex, Semaphore};
use url::Url;

use crate::error::{AppError, AppResult};
use crate::models::{DailyCollectionEntry, MovieRecord, OttRelease};
use crate::normalizer::{
    build_youtube_watch_url, canonical_slug, collapse_ws, extract_youtube_video_id,
    humanize_movie_slug, is_blocked_trailer_text, normalize_verdict, now_utc_and_ist,
    parse_date_flexible, parse_inr_to_crores, parse_int, parse_occupancy, parse_percentage,
    round_to, sanitize_source_name, title_case,
};
use crate::tls::build_http_client;

pub const SACNILK_BASE_URL: &str = "https://www.sacnilk.com";

/// Realistic mobile + desktop browser User-Agent rotation pool.
const USER_AGENT_POOL: &[&str] = &[
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36",
    "Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.6998.108 Mobile Safari/537.36",
    "Mozilla/5.0 (iPhone; CPU iPhone OS 18_3 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.3 Mobile/15E148 Safari/604.1",
    "Mozilla/5.0 (X11; Linux x86_64; rv:136.0) Gecko/20100101 Firefox/136.0",
];

// --- Compiled CSS Selectors ---
static SEL_LIVE_TABLE: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("table.boxoffice-table").unwrap());
static SEL_DS_TABLE: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("table.ds-t.ds-bt, table.ds-t").unwrap());
static SEL_DAY_TABLE: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("table.ds-t.ds-ww-t").unwrap());
static SEL_QN_TABLE: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("table.ds-t.ds-dp-t, table.ds-t").unwrap());
static SEL_TR: LazyLock<Selector> = LazyLock::new(|| Selector::parse("tr").unwrap());
static SEL_CELL: LazyLock<Selector> = LazyLock::new(|| Selector::parse("td, th").unwrap());
static SEL_MOVIE_LINK: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("a[href*='/movie/']").unwrap());
static SEL_QN_LINK: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("a[href*='_Box_Office_Collection_Day_']").unwrap());
static SEL_H1: LazyLock<Selector> = LazyLock::new(|| Selector::parse("h1").unwrap());
static SEL_HERO_WW: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse(".ds-hero-fig__v").unwrap());
static SEL_HERO_LBL: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse(".ds-hero-fig__lbl").unwrap());
static SEL_STAT_CARD: LazyLock<Selector> = LazyLock::new(|| Selector::parse(".ds-stat").unwrap());
static SEL_STAT_KEY: LazyLock<Selector> = LazyLock::new(|| Selector::parse(".ds-stat__k").unwrap());
static SEL_STAT_VAL: LazyLock<Selector> = LazyLock::new(|| Selector::parse(".ds-stat__v").unwrap());
static SEL_INFO_CARD: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("div.bg-white.rounded-lg").unwrap());
static SEL_DESC_P: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("p.text-gray-600").unwrap());
static SEL_CAST_HEADING: LazyLock<Selector> = LazyLock::new(|| Selector::parse("h2, h3").unwrap());
static SEL_CAST_TOKENS: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("a, span, div").unwrap());
static SEL_META: LazyLock<Selector> = LazyLock::new(|| Selector::parse("meta").unwrap());
static SEL_IMG_MOVIE: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse("img[src*='/image/movie/'], img[data-src*='/image/movie/'], img.max-w-xs, img")
        .unwrap()
});
static SEL_YOUTUBE_EMBED: LazyLock<Selector> = LazyLock::new(|| {
    Selector::parse(
        "iframe[src*='youtube'], iframe[data-src*='youtube'], a[href*='youtube.com/watch'], a[href*='youtu.be/'], a[href*='youtube.com/embed/']",
    )
    .unwrap()
});
static SEL_TITLE: LazyLock<Selector> = LazyLock::new(|| Selector::parse("title").unwrap());
static SEL_OTT_CARD: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("a[href*='/movie/'][data-platforms]").unwrap());
static SEL_IMG: LazyLock<Selector> = LazyLock::new(|| Selector::parse("img").unwrap());
static SEL_LD_JSON: LazyLock<Selector> =
    LazyLock::new(|| Selector::parse("script[type='application/ld+json']").unwrap());

// --- Compiled Regexes (RE2-compatible, no lookarounds) ---
static LANG_META_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(Malayalam|Tamil|Hindi|Telugu|Kannada|English|Marathi|Bengali|Punjabi|Gujarati|Assamese)\b\s*·",
    )
    .unwrap()
});
static ANY_LANG_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(Malayalam|Tamil|Hindi|Telugu|Kannada|English|Marathi|Bengali|Punjabi|Gujarati|Assamese)\b",
    )
    .unwrap()
});
static MOVIE_DESC_LANG_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(Malayalam|Tamil|Hindi|Telugu|Kannada|English|Marathi|Bengali|Punjabi|Gujarati|Assamese)\s+movie\b",
    )
    .unwrap()
});
static INDUSTRY_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(Bollywood|Mollywood|Kollywood|Tollywood|Sandalwood|Hollywood)\b").unwrap()
});
static STRIP_INDUSTRY_TAIL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\s+(?:Bollywood|Mollywood|Kollywood|Tollywood|Sandalwood|Hollywood)\s*•.*$")
        .unwrap()
});
static RELEASED_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)released\s+(\d{1,2}\s+[A-Za-z]{3,9}(?:\s+\d{4})?)").unwrap());
static THEATRICAL_RELEASE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)Theatrical Release:\s*(\d{1,2}\s+[A-Za-z]{3,9}\s+\d{4}|\d{4}-\d{2}-\d{2})")
        .unwrap()
});
static LANGUAGES_FIELD_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)Languages:\s*([A-Za-z,\s]+)").unwrap());
static RECENT_DATE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b((?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)[a-z]*\s+\d{1,2},\s+\d{4}|\d{1,2}\s+(?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)\s+\d{4})\b",
    )
    .unwrap()
});
static DAY_NUM_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bDay\s+(\d+)\b").unwrap());
static TOTAL_DAYS_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:Total\s*·\s*|Worldwide gross\s*·\s*)(\d+)\s*days?").unwrap()
});
static YEAR_IN_TITLE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(20\d{2}|19\d{2})\b").unwrap());
static QUICKNEWS_DAY_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)/quicknews/(?P<slug>[A-Za-z0-9_]+?)_Box_Office_Collection_Day_(?P<day>\d+)")
        .unwrap()
});
static LIVE_CARD_SKIP_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?:advance\s+booking|releases\s+(?:mon|tue|wed|thu|fri|sat|sun)|\bOTT\b|\b\d+\s+DAYS\s+\d{1,2}\s+(?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec))",
    )
    .unwrap()
});
static CARD_TITLE_SPLIT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\s+(?:Release\s+week|Day\s+\d+|Running)\b").unwrap());

#[derive(Debug, Clone)]
pub struct ListingCandidate {
    pub source_url: String,
    pub detail_url: String,
    pub quicknews_url: Option<String>,
    pub title: String,
    pub language: String,
    pub original_language: Option<String>,
    pub release_date: Option<String>,
    pub india_net_cr: Option<f64>,
    pub india_gross_cr: Option<f64>,
    pub overseas_cr: Option<f64>,
    pub worldwide_gross_cr: Option<f64>,
    pub verdict: Option<String>,
    pub day_count: i32,
    pub is_live_priority: bool,
}

#[derive(Debug, Default)]
struct ColumnMap {
    film: Option<usize>,
    india_net: Option<usize>,
    india_gross: Option<usize>,
    overseas: Option<usize>,
    worldwide: Option<usize>,
}

#[derive(Debug, Clone)]
struct ParsedQuicknews {
    daily_breakdown: Vec<DailyCollectionEntry>,
    india_net_cr: Option<f64>,
    india_gross_cr: Option<f64>,
    max_day_seen: i32,
    detected_language: Option<String>,
    release_date: Option<String>,
}

#[derive(Debug, Clone)]
struct ParsedMovieDetail {
    title: String,
    language: String,
    original_language: Option<String>,
    release_date: Option<String>,
    release_year: Option<i32>,
    budget_cr: Option<f64>,
    india_net_cr: f64,
    india_gross_cr: Option<f64>,
    overseas_cr: Option<f64>,
    worldwide_gross_cr: Option<f64>,
    verdict: Option<String>,
    day_count: i32,
    max_day_seen: i32,
    daily_breakdown: Vec<DailyCollectionEntry>,
    cast_summary: Option<String>,
    poster_url: Option<String>,
    trailer_youtube_id: Option<String>,
    trailer_url: Option<String>,
    quicknews_url: Option<String>,
    detail_url: String,
}

#[derive(Debug, Clone, Default)]
pub struct ScrapeOutcome {
    pub movies: Vec<MovieRecord>,
    pub listings_discovered: usize,
    pub scrape_errors: usize,
    pub warnings: Vec<String>,
}

pub struct SacnilkScraper {
    client: Client,
    max_retries: u32,
    concurrency: usize,
    min_delay: Duration,
    whitelabel: bool,
    ua_cursor: AtomicUsize,
    last_request_at: Mutex<Option<Instant>>,
}

impl SacnilkScraper {
    pub fn new(
        timeout_sec: u64,
        max_retries: u32,
        concurrency: usize,
        min_delay_ms: u64,
        whitelabel: bool,
    ) -> AppResult<Self> {
        let mut headers = HeaderMap::new();
        headers.insert(
            ACCEPT,
            HeaderValue::from_static(
                "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8",
            ),
        );
        headers.insert(
            ACCEPT_LANGUAGE,
            HeaderValue::from_static("en-IN,en-US;q=0.9,en;q=0.8"),
        );
        headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));
        headers.insert(PRAGMA, HeaderValue::from_static("no-cache"));
        headers.insert(
            REFERER,
            HeaderValue::from_static("https://www.sacnilk.com/"),
        );
        headers.insert("upgrade-insecure-requests", HeaderValue::from_static("1"));

        let client = build_http_client(
            headers,
            Duration::from_secs(10),
            Duration::from_secs(timeout_sec),
            6,
        )?;

        Ok(Self {
            client,
            max_retries,
            concurrency: concurrency.clamp(1, 6),
            min_delay: Duration::from_millis(min_delay_ms),
            whitelabel,
            ua_cursor: AtomicUsize::new(0),
            last_request_at: Mutex::new(None),
        })
    }

    fn next_user_agent(&self) -> &'static str {
        let idx = self.ua_cursor.fetch_add(1, Ordering::Relaxed) % USER_AGENT_POOL.len();
        USER_AGENT_POOL[idx]
    }

    async fn wait_rate_limit(&self) {
        if self.min_delay.is_zero() {
            return;
        }
        let sleep_dur = {
            let mut guard = self.last_request_at.lock().await;
            let now = Instant::now();
            let wait = guard
                .and_then(|prev| {
                    let elapsed = now.saturating_duration_since(prev);
                    self.min_delay.checked_sub(elapsed)
                })
                .unwrap_or(Duration::ZERO);
            *guard = Some(now + wait);
            wait
        };
        if !sleep_dur.is_zero() {
            tokio::time::sleep(sleep_dur).await;
        }
    }

    pub fn category_urls(languages: &[String]) -> Vec<(String, String)> {
        let year = Utc::now().year();
        let requested: Vec<String> = if languages.is_empty() {
            vec!["Pan-India", "Malayalam", "Tamil"]
                .into_iter()
                .map(String::from)
                .collect()
        } else {
            languages.to_vec()
        };

        let mut urls: Vec<(String, String)> = Vec::new();
        for lang in requested {
            match lang.trim().to_lowercase().as_str() {
                "pan-india" | "all" => {
                    urls.push(("Pan-India".into(), format!("{SACNILK_BASE_URL}/")));
                    urls.push((
                        "Pan-India".into(),
                        format!("{SACNILK_BASE_URL}/entertainmenttopbar/RecentMoviesCollection"),
                    ));
                    urls.push((
                        "Pan-India".into(),
                        format!("{SACNILK_BASE_URL}/entertainmenttopbar/Box_Office_Collection"),
                    ));
                }
                "malayalam" => {
                    urls.push((
                        "Malayalam".into(),
                        format!("{SACNILK_BASE_URL}/entertainmenttopbar/Recent_Movies"),
                    ));
                    urls.push((
                        "Malayalam".into(),
                        format!("{SACNILK_BASE_URL}/latest-boxoffice-collection/malayalam-movies-{year}"),
                    ));
                }
                "tamil" => {
                    urls.push((
                        "Tamil".into(),
                        format!("{SACNILK_BASE_URL}/entertainmenttopbar/Recent_Movies"),
                    ));
                    urls.push((
                        "Tamil".into(),
                        format!(
                            "{SACNILK_BASE_URL}/latest-boxoffice-collection/tamil-movies-{year}"
                        ),
                    ));
                }
                "hindi" => {
                    urls.push((
                        "Hindi".into(),
                        format!("{SACNILK_BASE_URL}/entertainmenttopbar/Recent_Movies"),
                    ));
                    urls.push((
                        "Hindi".into(),
                        format!(
                            "{SACNILK_BASE_URL}/latest-boxoffice-collection/hindi-movies-{year}"
                        ),
                    ));
                }
                "telugu" => {
                    urls.push((
                        "Telugu".into(),
                        format!("{SACNILK_BASE_URL}/entertainmenttopbar/Recent_Movies"),
                    ));
                    urls.push((
                        "Telugu".into(),
                        format!(
                            "{SACNILK_BASE_URL}/latest-boxoffice-collection/telugu-movies-{year}"
                        ),
                    ));
                }
                "kannada" => {
                    urls.push((
                        "Kannada".into(),
                        format!("{SACNILK_BASE_URL}/entertainmenttopbar/Recent_Movies"),
                    ));
                    urls.push((
                        "Kannada".into(),
                        format!(
                            "{SACNILK_BASE_URL}/latest-boxoffice-collection/kannada-movies-{year}"
                        ),
                    ));
                }
                _ => {}
            }
        }
        urls
    }

    async fn fetch_html(&self, url: &str, cancel: &AtomicBool) -> AppResult<String> {
        let mut last_err: Option<AppError> = None;
        let mut next_wait_override: Option<Duration> = None;
        let mut last_status_429 = false;

        for attempt in 0..=self.max_retries {
            if cancel.load(Ordering::Relaxed) {
                return Err(AppError::Cancelled);
            }

            if attempt > 0 {
                let wait = next_wait_override.take().unwrap_or_else(|| {
                    let base = if last_status_429 { 1800_u64 } else { 750_u64 };
                    let exp = base
                        .saturating_mul(1_u64 << (attempt - 1).min(4))
                        .min(12_000);
                    let jitter_ms = (url.len() as u64 * 47 + attempt as u64 * 131) % 380;
                    Duration::from_millis(exp + jitter_ms)
                });
                tokio::time::sleep(wait).await;
            }

            self.wait_rate_limit().await;
            let ua = self.next_user_agent();

            match self.client.get(url).header(USER_AGENT, ua).send().await {
                Ok(resp) => {
                    let status = resp.status();
                    if status.is_success() {
                        match resp.text().await {
                            Ok(body) => return Ok(body),
                            Err(e) => {
                                last_status_429 = false;
                                last_err = Some(AppError::Http(e));
                                continue;
                            }
                        }
                    }

                    // Do not retry non-transient 4xx errors other than 429 Too Many Requests.
                    if status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error() {
                        last_status_429 = status == StatusCode::TOO_MANY_REQUESTS;
                        next_wait_override = resp
                            .headers()
                            .get(RETRY_AFTER)
                            .and_then(|v| v.to_str().ok())
                            .and_then(|s| s.trim().parse::<u64>().ok())
                            .map(|secs| Duration::from_secs(secs.clamp(1, 15)));
                        last_err = Some(AppError::Scraper(format!(
                            "HTTP {} while fetching {}",
                            status.as_u16(),
                            url
                        )));
                        continue;
                    }

                    return Err(AppError::Scraper(format!(
                        "Non-retryable HTTP {} for {}",
                        status.as_u16(),
                        url
                    )));
                }
                Err(e) => {
                    last_status_429 = false;
                    last_err = Some(AppError::Http(e));
                }
            }
        }

        Err(last_err.unwrap_or_else(|| AppError::Scraper(format!("Failed to fetch {url}"))))
    }

    /// Scrapes live upcoming and recent Indian OTT movie releases directly from Sacnilk.
    pub async fn scrape_ott_releases(&self) -> Vec<OttRelease> {
        let cancel = AtomicBool::new(false);
        let urls = [
            format!("{SACNILK_BASE_URL}/ott-movie-releases?type=upcoming"),
            format!("{SACNILK_BASE_URL}/ott-movie-releases"),
        ];
        let (now_utc, _) = now_utc_and_ist();
        let mut by_slug: HashMap<String, OttRelease> = HashMap::new();

        for url in urls {
            match self.fetch_html(&url, &cancel).await {
                Ok(html) => {
                    for item in parse_ott_releases_html(&html, &now_utc) {
                        by_slug.entry(item.slug.clone()).or_insert(item);
                    }
                }
                Err(err) => {
                    tracing::warn!("Sacnilk OTT feed skipped for {url}: {err}");
                }
            }
        }

        let mut items: Vec<OttRelease> = by_slug.into_values().collect();
        items.sort_by(|a, b| {
            let ad = a.expected_release_date.as_deref().unwrap_or("");
            let bd = b.expected_release_date.as_deref().unwrap_or("");
            bd.cmp(ad).then_with(|| a.title.cmp(&b.title))
        });
        items
    }

    /// Run a complete async Sacnilk scrape across configured languages and enrich top live releases.
    pub async fn scrape<FLog, FProg>(
        &self,
        languages: &[String],
        max_movies: usize,
        cancel: Arc<AtomicBool>,
        on_log: FLog,
        on_progress: FProg,
    ) -> AppResult<ScrapeOutcome>
    where
        FLog: Fn(&str, &str, String) + Send + Sync + 'static,
        FProg: Fn(&str, &str, usize, usize, u8) + Send + Sync + 'static,
    {
        let on_log = Arc::new(on_log);
        let on_progress = Arc::new(on_progress);
        let category_targets = Self::category_urls(languages);
        let mut outcome = ScrapeOutcome::default();

        // Cache fetched HTML by URL so shared pages like Recent_Movies are requested only once.
        let mut html_cache: HashMap<String, String> = HashMap::new();
        let mut candidates_by_url: HashMap<String, ListingCandidate> = HashMap::new();

        let total_cats = category_targets.len().max(1);
        for (idx, (cat_lang, url)) in category_targets.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                return Err(AppError::Cancelled);
            }

            let pct = 5 + ((idx * 25) / total_cats) as u8;
            on_progress(
                "listings",
                &format!("Scanning {cat_lang} listings ({}/{})…", idx + 1, total_cats),
                idx + 1,
                total_cats,
                pct,
            );

            let html = if let Some(cached) = html_cache.get(url) {
                cached.clone()
            } else {
                on_log(
                    "info",
                    "listings",
                    format!("Fetching {cat_lang} listing page"),
                );
                match self.fetch_html(url, &cancel).await {
                    Ok(body) => {
                        html_cache.insert(url.clone(), body.clone());
                        body
                    }
                    Err(AppError::Cancelled) => return Err(AppError::Cancelled),
                    Err(err) => {
                        outcome.scrape_errors += 1;
                        let msg = format!("Listing fetch failed ({cat_lang}): {err}");
                        outcome.warnings.push(msg.clone());
                        on_log("warn", "listings", msg);
                        continue;
                    }
                }
            };

            let parsed_items = parse_listings_html(&html, cat_lang, url);
            let added = parsed_items.len();
            for item in parsed_items {
                candidates_by_url
                    .entry(item.detail_url.clone())
                    .and_modify(|existing| merge_listing_candidate(existing, &item))
                    .or_insert(item);
            }
            on_log(
                "info",
                "listings",
                format!("Discovered {added} candidates from {cat_lang} feed"),
            );
        }

        // Prioritize live running movies with quicknews Day N feeds and active collections.
        let mut candidates: Vec<ListingCandidate> = candidates_by_url.into_values().collect();
        candidates.sort_by(|a, b| {
            let a_active = !(a.quicknews_url.is_some()
                || a.day_count > 0
                || (a.is_live_priority && a.india_net_cr.unwrap_or(0.0) > 0.0));
            let b_active = !(b.quicknews_url.is_some()
                || b.day_count > 0
                || (b.is_live_priority && b.india_net_cr.unwrap_or(0.0) > 0.0));
            a_active
                .cmp(&b_active)
                .then_with(|| (!a.is_live_priority).cmp(&(!b.is_live_priority)))
                .then_with(|| b.day_count.cmp(&a.day_count))
                .then_with(|| {
                    b.india_net_cr
                        .unwrap_or(0.0)
                        .total_cmp(&a.india_net_cr.unwrap_or(0.0))
                })
        });

        candidates.truncate(max_movies.max(1));
        outcome.listings_discovered = candidates.len();

        if candidates.is_empty() {
            on_log(
                "warn",
                "listings",
                "No live box office listings discovered from source pages".to_string(),
            );
            return Ok(outcome);
        }

        on_log(
            "info",
            "details",
            format!(
                "Enriching top {} live releases (concurrency={})…",
                candidates.len(),
                self.concurrency
            ),
        );

        let sem = Arc::new(Semaphore::new(self.concurrency));
        let total_details = candidates.len();
        let completed = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (now_iso, now_ist) = now_utc_and_ist();
        let allowed_langs: HashSet<String> =
            languages.iter().map(|l| l.trim().to_lowercase()).collect();
        let include_all = allowed_langs.is_empty()
            || allowed_langs.contains("pan-india")
            || allowed_langs.contains("all");

        let mut futs = stream::FuturesUnordered::new();
        for item in candidates {
            let sem = Arc::clone(&sem);
            let cancel = Arc::clone(&cancel);
            let completed = Arc::clone(&completed);
            let on_log = Arc::clone(&on_log);
            let on_progress = Arc::clone(&on_progress);
            let now_iso = now_iso.clone();
            let now_ist = now_ist.clone();
            let client_self = self;

            futs.push(async move {
                let _permit = match sem.acquire().await {
                    Ok(p) => p,
                    Err(_) => return Err(AppError::Cancelled),
                };

                if cancel.load(Ordering::Relaxed) {
                    return Err(AppError::Cancelled);
                }

                let detail_html = match client_self.fetch_html(&item.detail_url, &cancel).await {
                    Ok(h) => Some(h),
                    Err(AppError::Cancelled) => return Err(AppError::Cancelled),
                    Err(err) => {
                        if item.india_net_cr.unwrap_or(0.0) > 0.0
                            || item.worldwide_gross_cr.is_some()
                        {
                            on_log(
                                "warn",
                                "details",
                                format!(
                                    "Using listing figures for '{}' (detail fetch failed: {err})",
                                    item.title
                                ),
                            );
                            None
                        } else {
                            return Err(err);
                        }
                    }
                };

                let mut detail = if let Some(ref html) = detail_html {
                    parse_movie_detail_html(html, &item)
                } else {
                    detail_from_listing(&item)
                };

                // Enrich with newer live Day N quicknews feed when available.
                if let Some(ref qn_url) = detail.quicknews_url.clone() {
                    let qn_day = QUICKNEWS_DAY_RE
                        .captures(qn_url)
                        .and_then(|c| c.name("day"))
                        .and_then(|m| m.as_str().parse::<i32>().ok())
                        .unwrap_or(0);
                    let needs_qn = detail.india_net_cr <= 0.0
                        || detail.daily_breakdown.is_empty()
                        || qn_day > detail.max_day_seen;
                    if needs_qn {
                        match client_self.fetch_html(qn_url, &cancel).await {
                            Ok(qn_html) => {
                                let qn = parse_quicknews_html(
                                    &qn_html,
                                    detail.release_date.as_deref(),
                                    detail.release_year,
                                );
                                merge_quicknews(&mut detail, &qn, qn_url);
                            }
                            Err(AppError::Cancelled) => return Err(AppError::Cancelled),
                            Err(err) => {
                                on_log(
                                    "warn",
                                    "quicknews",
                                    format!("Quicknews skipped for '{}': {err}", detail.title),
                                );
                            }
                        }
                    }
                }

                let done = completed.fetch_add(1, Ordering::Relaxed) + 1;
                let pct = 32 + ((done * 48) / total_details.max(1)) as u8;
                on_progress(
                    "details",
                    &format!("Parsed '{}' ({done}/{total_details})", detail.title),
                    done,
                    total_details,
                    pct.min(82),
                );

                Ok(detail_to_record(
                    detail,
                    &now_iso,
                    &now_ist,
                    client_self.whitelabel,
                ))
            });
        }

        let mut deduped: HashMap<String, MovieRecord> = HashMap::new();
        while let Some(res) = futs.next().await {
            match res {
                Ok(Some(rec)) => {
                    if !include_all && !allowed_langs.contains(&rec.language.to_lowercase()) {
                        continue;
                    }
                    deduped
                        .entry(rec.movie_slug.clone())
                        .and_modify(|cur| {
                            let replace = rec.india_net_cr > cur.india_net_cr
                                || rec.daily_breakdown.len() > cur.daily_breakdown.len();
                            if replace {
                                *cur = rec.clone();
                            }
                        })
                        .or_insert(rec);
                }
                Ok(None) => {}
                Err(AppError::Cancelled) => return Err(AppError::Cancelled),
                Err(err) => {
                    outcome.scrape_errors += 1;
                    let msg = format!("Movie parse error: {err}");
                    outcome.warnings.push(msg.clone());
                    on_log("warn", "details", msg);
                }
            }
        }

        let mut movies: Vec<MovieRecord> = deduped.into_values().collect();
        movies.sort_by(|a, b| {
            let aw = a.worldwide_gross_cr.unwrap_or(a.india_net_cr);
            let bw = b.worldwide_gross_cr.unwrap_or(b.india_net_cr);
            bw.total_cmp(&aw)
                .then_with(|| b.day_count.cmp(&a.day_count))
        });

        on_log(
            "success",
            "details",
            format!(
                "Normalized {} live movie records ({} skipped/errors)",
                movies.len(),
                outcome.scrape_errors
            ),
        );

        outcome.movies = movies;
        Ok(outcome)
    }
}

fn detail_from_listing(item: &ListingCandidate) -> ParsedMovieDetail {
    ParsedMovieDetail {
        title: item.title.clone(),
        language: item.language.clone(),
        original_language: item.original_language.clone(),
        release_date: item.release_date.clone(),
        release_year: item
            .release_date
            .as_deref()
            .and_then(|d| d.get(0..4))
            .and_then(|y| y.parse::<i32>().ok()),
        budget_cr: None,
        india_net_cr: item.india_net_cr.unwrap_or(0.0),
        india_gross_cr: item.india_gross_cr,
        overseas_cr: item.overseas_cr,
        worldwide_gross_cr: item.worldwide_gross_cr,
        verdict: item.verdict.clone(),
        day_count: item.day_count,
        max_day_seen: item.day_count,
        daily_breakdown: Vec::new(),
        cast_summary: None,
        poster_url: None,
        trailer_youtube_id: None,
        trailer_url: None,
        quicknews_url: item.quicknews_url.clone(),
        detail_url: item.detail_url.clone(),
    }
}

fn detail_to_record(
    d: ParsedMovieDetail,
    now_iso: &str,
    now_ist: &str,
    whitelabel: bool,
) -> Option<MovieRecord> {
    // Skip untracked titles that have zero box office figures anywhere on Sacnilk.
    if d.india_net_cr <= 0.0
        && d.worldwide_gross_cr.is_none()
        && d.india_gross_cr.is_none()
        && d.daily_breakdown.is_empty()
    {
        return None;
    }

    let slug = canonical_slug(
        &d.title,
        None,
        d.title.contains(':') || d.title.contains(" - "),
    );
    let latest_entry = d.daily_breakdown.iter().rev().next();
    let latest_shows = d
        .daily_breakdown
        .iter()
        .rev()
        .find_map(|e| e.shows)
        .or_else(|| latest_entry.and_then(|e| e.shows));
    let latest_occupancy_pct = d
        .daily_breakdown
        .iter()
        .rev()
        .find_map(|e| e.occupancy_pct)
        .or_else(|| latest_entry.and_then(|e| e.occupancy_pct));

    let mut source_urls = vec![d.detail_url];
    if let Some(qn) = d.quicknews_url {
        source_urls.push(qn);
    }

    let day_count = d
        .day_count
        .max(d.daily_breakdown.iter().filter(|e| e.day >= 1).count() as i32);

    Some(MovieRecord {
        id: None,
        movie_slug: slug,
        title: d.title,
        language: d.language,
        original_language: d.original_language,
        release_date: d.release_date,
        tmdb_id: None,
        poster_url: d.poster_url,
        backdrop_url: None,
        trailer_youtube_id: d.trailer_youtube_id,
        trailer_url: d.trailer_url,
        director: None,
        synopsis: None,
        cast_summary: d.cast_summary,
        budget_cr: d.budget_cr,
        india_net_cr: round_to(d.india_net_cr.max(0.0), 4),
        india_gross_cr: d.india_gross_cr.map(|v| round_to(v.max(0.0), 4)),
        overseas_cr: d.overseas_cr.map(|v| round_to(v.max(0.0), 4)),
        worldwide_gross_cr: d.worldwide_gross_cr.map(|v| round_to(v.max(0.0), 4)),
        verdict: normalize_verdict(d.verdict.as_deref()),
        day_count,
        daily_breakdown: d.daily_breakdown,
        primary_source: sanitize_source_name("sacnilk", whitelabel),
        source_urls,
        variance_flag: false,
        manual_override: false,
        latest_shows,
        latest_occupancy_pct,
        last_scraped_at: now_iso.to_string(),
        last_updated: Some(now_iso.to_string()),
        last_updated_ist: Some(now_ist.to_string()),
    })
}

fn merge_listing_candidate(existing: &mut ListingCandidate, incoming: &ListingCandidate) {
    if existing.quicknews_url.is_none() {
        existing.quicknews_url = incoming.quicknews_url.clone();
    }
    if existing.original_language.is_none() {
        existing.original_language = incoming.original_language.clone();
    }
    if existing.release_date.is_none() {
        existing.release_date = incoming.release_date.clone();
    }
    if existing.india_net_cr.is_none() {
        existing.india_net_cr = incoming.india_net_cr;
    }
    if existing.india_gross_cr.is_none() {
        existing.india_gross_cr = incoming.india_gross_cr;
    }
    if existing.overseas_cr.is_none() {
        existing.overseas_cr = incoming.overseas_cr;
    }
    if existing.worldwide_gross_cr.is_none() {
        existing.worldwide_gross_cr = incoming.worldwide_gross_cr;
    }
    if existing.verdict.is_none() {
        existing.verdict = incoming.verdict.clone();
    }
    if incoming.day_count > existing.day_count {
        existing.day_count = incoming.day_count;
    }
    if incoming.is_live_priority {
        existing.is_live_priority = true;
    }
}

fn text_of(el: ElementRef<'_>) -> String {
    collapse_ws(&el.text().collect::<Vec<_>>().join(" "))
}

fn resolve_url(base_url: &str, href: &str) -> Option<String> {
    let trimmed = href.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return Some(trimmed.to_string());
    }
    Url::parse(base_url)
        .or_else(|_| Url::parse(SACNILK_BASE_URL))
        .ok()?
        .join(trimmed)
        .ok()
        .map(|u| u.to_string())
}

fn slug_from_movie_url(url: &str) -> String {
    url.trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("")
        .split('?')
        .next()
        .unwrap_or("")
        .to_string()
}

fn extract_language_from_text(text: &str) -> Option<String> {
    if let Some(c) = LANG_META_RE.captures(text) {
        return Some(title_case(&c[1]));
    }
    if let Some(c) = INDUSTRY_RE.captures(text) {
        let lang = match c[1].to_lowercase().as_str() {
            "bollywood" => "Hindi",
            "mollywood" => "Malayalam",
            "kollywood" => "Tamil",
            "tollywood" => "Telugu",
            "sandalwood" => "Kannada",
            "hollywood" => "English",
            _ => return None,
        };
        return Some(lang.to_string());
    }
    None
}

fn is_inside_table(el: ElementRef<'_>) -> bool {
    el.ancestors().skip(1).any(|node| {
        ElementRef::wrap(node)
            .map(|p| p.value().name() == "table")
            .unwrap_or(false)
    })
}

fn extract_quicknews_index(doc: &Html, base_url: &str) -> HashMap<String, (i32, String)> {
    let mut best: HashMap<String, (i32, String)> = HashMap::new();
    for a in doc.select(&SEL_QN_LINK) {
        let Some(href) = a.value().attr("href") else {
            continue;
        };
        let Some(caps) = QUICKNEWS_DAY_RE.captures(href) else {
            continue;
        };
        let slug = caps["slug"].to_string();
        let Ok(day_num) = caps["day"].parse::<i32>() else {
            continue;
        };
        let Some(full_url) = resolve_url(base_url, href) else {
            continue;
        };
        best.entry(slug)
            .and_modify(|cur| {
                if day_num > cur.0 {
                    *cur = (day_num, full_url.clone());
                }
            })
            .or_insert((day_num, full_url));
    }
    best
}

fn map_listing_columns(table: ElementRef<'_>) -> ColumnMap {
    let mut map = ColumnMap::default();
    let Some(header_row) = table.select(&SEL_TR).next() else {
        return map;
    };
    for (idx, cell) in header_row.select(&SEL_CELL).enumerate() {
        let hdr = text_of(cell).to_lowercase();
        if hdr.contains("film") || hdr.contains("movie") {
            map.film = Some(idx);
        } else if hdr.contains("india net")
            || (hdr.contains("day") && hdr.chars().any(|c| c.is_ascii_digit()))
        {
            map.india_net = Some(idx);
        } else if hdr.contains("india gross") {
            map.india_gross = Some(idx);
        } else if hdr.contains("overseas") {
            map.overseas = Some(idx);
        } else if hdr.contains("worldwide") {
            map.worldwide = Some(idx);
        }
    }
    map
}

fn lang_allowed(requested_lang: &str, is_pan_india: bool, detected: Option<&str>) -> bool {
    if requested_lang.is_empty() || is_pan_india || requested_lang.eq_ignore_ascii_case("all") {
        return true;
    }
    match detected {
        Some(d) => d.eq_ignore_ascii_case(requested_lang),
        None => true,
    }
}

fn parse_listings_html(html: &str, requested_lang: &str, base_url: &str) -> Vec<ListingCandidate> {
    let doc = Html::parse_document(html);
    let is_pan_india = requested_lang.eq_ignore_ascii_case("pan-india");
    let qn_index = extract_quicknews_index(&doc, base_url);
    let today_iso = Utc::now().format("%Y-%m-%d").to_string();
    let cutoff_iso = (Utc::now() - chrono::Duration::days(24))
        .format("%Y-%m-%d")
        .to_string();
    let is_recent_page = base_url.to_lowercase().contains("recent_movies");

    let mut candidates: Vec<ListingCandidate> = Vec::new();
    let mut seen_urls: HashSet<String> = HashSet::new();

    let push_candidate = |list: &mut Vec<ListingCandidate>,
                          seen: &mut HashSet<String>,
                          detail_url: String,
                          title: String,
                          detected_lang: Option<String>,
                          release_date: Option<String>,
                          india_net: Option<f64>,
                          india_gross: Option<f64>,
                          overseas: Option<f64>,
                          worldwide: Option<f64>,
                          verdict: Option<String>,
                          day_hint: i32,
                          is_live_priority: bool| {
        if detail_url.is_empty() || seen.contains(&detail_url) {
            return;
        }
        if !lang_allowed(requested_lang, is_pan_india, detected_lang.as_deref()) {
            return;
        }
        let slug = slug_from_movie_url(&detail_url);
        let qn = qn_index.get(&slug);
        let effective_lang = if is_pan_india {
            "Pan-India".to_string()
        } else {
            detected_lang
                .clone()
                .or_else(|| {
                    if !requested_lang.is_empty() && !requested_lang.eq_ignore_ascii_case("all") {
                        Some(requested_lang.to_string())
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| "Hindi".to_string())
        };
        seen.insert(detail_url.clone());
        list.push(ListingCandidate {
            source_url: base_url.to_string(),
            detail_url,
            quicknews_url: qn.map(|(_, u)| u.clone()),
            title,
            language: effective_lang,
            original_language: detected_lang,
            release_date,
            india_net_cr: india_net,
            india_gross_cr: india_gross,
            overseas_cr: overseas,
            worldwide_gross_cr: worldwide,
            verdict,
            day_count: day_hint.max(qn.map(|(d, _)| *d).unwrap_or(0)),
            is_live_priority,
        });
    };

    // 1. Homepage live boxoffice-table.
    for table in doc.select(&SEL_LIVE_TABLE) {
        let cols = map_listing_columns(table);
        for tr in table.select(&SEL_TR).skip(1) {
            let Some(link) = tr.select(&SEL_MOVIE_LINK).next() else {
                continue;
            };
            let Some(href) = link.value().attr("href") else {
                continue;
            };
            let Some(detail_url) = resolve_url(base_url, href) else {
                continue;
            };
            let cells: Vec<ElementRef<'_>> = tr.select(&SEL_CELL).collect();
            let row_txt = cells.first().map(|c| text_of(*c)).unwrap_or_default();
            let mut clean_title = STRIP_INDUSTRY_TAIL_RE
                .replace(&row_txt, "")
                .trim()
                .to_string();
            if clean_title.is_empty() || clean_title.eq_ignore_ascii_case("details") {
                clean_title = humanize_movie_slug(&slug_from_movie_url(&detail_url));
            }
            let detected_lang = extract_language_from_text(&row_txt);
            let net_idx = cols.india_net.unwrap_or(1);
            let ww_idx = cols.worldwide.unwrap_or(2);
            let india_net = cells
                .get(net_idx)
                .and_then(|c| parse_inr_to_crores(&text_of(*c)));
            let worldwide = cells
                .get(ww_idx)
                .and_then(|c| parse_inr_to_crores(&text_of(*c)));

            push_candidate(
                &mut candidates,
                &mut seen_urls,
                detail_url,
                clean_title,
                detected_lang,
                None,
                india_net,
                None,
                None,
                worldwide,
                None,
                0,
                true,
            );
        }
    }

    // 2. Non-table live running cards and recent theatrical release cards.
    for a in doc.select(&SEL_MOVIE_LINK) {
        if is_inside_table(a) {
            continue;
        }
        let Some(href) = a.value().attr("href") else {
            continue;
        };
        let Some(detail_url) = resolve_url(base_url, href) else {
            continue;
        };
        if seen_urls.contains(&detail_url) {
            continue;
        }
        let anchor_txt = text_of(a);
        let parent_txt = a
            .parent()
            .and_then(ElementRef::wrap)
            .map(text_of)
            .unwrap_or_else(|| anchor_txt.clone());
        let card_txt = if is_recent_page {
            anchor_txt.as_str()
        } else if !parent_txt.is_empty() {
            parent_txt.as_str()
        } else {
            anchor_txt.as_str()
        };

        if LIVE_CARD_SKIP_RE.is_match(card_txt) {
            continue;
        }

        let day_match = DAY_NUM_RE
            .captures(card_txt)
            .and_then(|c| c.get(1))
            .and_then(|m| m.as_str().parse::<i32>().ok());
        let rel_date = RECENT_DATE_RE
            .find(card_txt)
            .and_then(|m| parse_date_flexible(m.as_str(), None));
        let card_low = card_txt.to_lowercase();
        let has_live_marker = card_low.contains("release week")
            || card_low.contains("running")
            || card_low.contains("live estimate")
            || card_low.contains("day 1, estimate");

        if !(day_match.is_some() || has_live_marker || (is_recent_page && rel_date.is_some())) {
            continue;
        }
        if let Some(ref rd) = rel_date {
            if rd > &today_iso {
                continue;
            }
            if is_recent_page && rd < &cutoff_iso {
                continue;
            }
        }

        let slug = slug_from_movie_url(&detail_url);
        let title = if !anchor_txt.is_empty()
            && !anchor_txt.eq_ignore_ascii_case("details")
            && !anchor_txt.eq_ignore_ascii_case("box office")
            && !is_recent_page
        {
            anchor_txt.clone()
        } else if is_recent_page && rel_date.is_some() {
            let after_date = RECENT_DATE_RE
                .split(&anchor_txt)
                .nth(1)
                .unwrap_or("")
                .trim();
            let before_lang = ANY_LANG_RE.split(after_date).next().unwrap_or("").trim();
            if !before_lang.is_empty() {
                before_lang.to_string()
            } else {
                humanize_movie_slug(&slug)
            }
        } else {
            let head = CARD_TITLE_SPLIT_RE
                .split(card_txt)
                .next()
                .unwrap_or("")
                .trim();
            if head.is_empty() || head.len() > 65 {
                humanize_movie_slug(&slug)
            } else {
                head.to_string()
            }
        };

        let detected_lang = ANY_LANG_RE
            .find(card_txt)
            .map(|m| title_case(m.as_str()))
            .or_else(|| extract_language_from_text(card_txt));

        push_candidate(
            &mut candidates,
            &mut seen_urls,
            detail_url,
            title,
            detected_lang,
            rel_date,
            None,
            None,
            None,
            None,
            None,
            day_match.unwrap_or(0),
            true,
        );
    }

    // 3. Any quicknews Day N feed movie not yet discovered via cards (for Pan-India runs).
    if requested_lang.is_empty() || is_pan_india || requested_lang.eq_ignore_ascii_case("all") {
        for (slug, (day_num, _)) in &qn_index {
            if let Some(detail_url) = resolve_url(base_url, &format!("/movie/{slug}")) {
                if !seen_urls.contains(&detail_url) {
                    push_candidate(
                        &mut candidates,
                        &mut seen_urls,
                        detail_url,
                        humanize_movie_slug(slug),
                        None,
                        None,
                        None,
                        None,
                        None,
                        None,
                        None,
                        *day_num,
                        true,
                    );
                }
            }
        }
    }

    // 4. Leaderboard / yearly regional chart tables (`table.ds-t.ds-bt, table.ds-t`).
    let mut shared_cols: Option<ColumnMap> = None;
    for table in doc.select(&SEL_DS_TABLE) {
        if table.value().classes().any(|c| c == "boxoffice-table") {
            continue;
        }
        let cols = map_listing_columns(table);
        let has_cols = cols.film.is_some() || cols.india_net.is_some() || cols.worldwide.is_some();
        if has_cols {
            shared_cols = Some(cols);
        }
        let eff = shared_cols.as_ref();

        if let Some(first_row) = table.select(&SEL_TR).next() {
            let hdr_txt = text_of(first_row).to_lowercase();
            if hdr_txt.contains("share") && hdr_txt.contains("language") {
                continue;
            }
        }

        for row in table.select(&SEL_TR) {
            let Some(link) = row.select(&SEL_MOVIE_LINK).next() else {
                continue;
            };
            let Some(href) = link.value().attr("href") else {
                continue;
            };
            let Some(detail_url) = resolve_url(base_url, href) else {
                continue;
            };
            if seen_urls.contains(&detail_url) {
                continue;
            }
            let cells: Vec<ElementRef<'_>> = row.select(&SEL_CELL).collect();
            let film_idx = eff.and_then(|c| c.film).unwrap_or(1);
            let Some(film_cell) = cells.get(film_idx) else {
                continue;
            };
            let film_txt = text_of(*film_cell);
            let title = text_of(link);
            if title.is_empty() || film_txt.to_lowercase().contains("total,") {
                continue;
            }
            let detected_lang = extract_language_from_text(&film_txt);
            if !lang_allowed(requested_lang, is_pan_india, detected_lang.as_deref()) {
                continue;
            }

            let release_date = RELEASED_RE
                .captures(&film_txt)
                .and_then(|c| c.get(1))
                .and_then(|m| parse_date_flexible(m.as_str(), None));
            let verdict = normalize_verdict(Some(&film_txt));

            let fallback_net = if cells.len() == 6 { 2 } else { 3 };
            let cell_cr = |idx_opt: Option<usize>, fallback: usize| -> Option<f64> {
                let idx = idx_opt.unwrap_or(fallback);
                cells
                    .get(idx)
                    .and_then(|c| parse_inr_to_crores(&text_of(*c)))
            };

            let india_net = cell_cr(eff.and_then(|c| c.india_net), fallback_net);
            let india_gross = cell_cr(eff.and_then(|c| c.india_gross), fallback_net + 1);
            let overseas = cell_cr(eff.and_then(|c| c.overseas), fallback_net + 2);
            let worldwide = cell_cr(eff.and_then(|c| c.worldwide), fallback_net + 3);

            push_candidate(
                &mut candidates,
                &mut seen_urls,
                detail_url,
                title,
                detected_lang,
                release_date,
                india_net,
                india_gross,
                overseas,
                worldwide,
                verdict,
                0,
                false,
            );
        }
    }

    candidates
}

fn select_primary_day_table<'a>(tables: &[ElementRef<'a>]) -> Option<ElementRef<'a>> {
    if tables.is_empty() {
        return None;
    }
    for tbl in tables {
        if let Some(hdr) = tbl.select(&SEL_TR).next() {
            if text_of(hdr).to_lowercase().contains("india net") {
                return Some(*tbl);
            }
        }
    }
    Some(tables[0])
}

fn parse_day_table(
    table: Option<ElementRef<'_>>,
    release_date: Option<&str>,
    fallback_year: Option<i32>,
) -> (Vec<DailyCollectionEntry>, Option<f64>, Option<f64>, i32) {
    let Some(tbl) = table else {
        return (Vec::new(), None, None, 0);
    };
    let rows: Vec<ElementRef<'_>> = tbl.select(&SEL_TR).collect();
    if rows.len() <= 1 {
        return (Vec::new(), None, None, 0);
    }

    let mut net_col: usize = 1;
    let mut gross_col: Option<usize> = None;
    let mut pct_col: Option<usize> = Some(3);
    let mut shows_col: Option<usize> = None;
    let mut occ_col: Option<usize> = None;

    for (idx, c) in rows[0].select(&SEL_CELL).enumerate() {
        let h = text_of(c).to_lowercase();
        if h.contains("net") {
            net_col = idx;
        } else if h.contains("gross") {
            gross_col = Some(idx);
        } else if h.contains("vs day") || h.contains("change") {
            pct_col = Some(idx);
        } else if h.contains("show") {
            shows_col = Some(idx);
        } else if h.contains("occ") {
            occ_col = Some(idx);
        }
    }

    let release_dt = release_date.and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok());
    let mut base_year = release_dt
        .map(|d| d.year())
        .or(fallback_year)
        .unwrap_or_else(|| Utc::now().year());
    let mut prev_month: Option<u32> = None;

    let mut entries = Vec::new();
    let mut total_net_cr: Option<f64> = None;
    let mut total_gross_cr: Option<f64> = None;
    let mut max_day_seen = 0;

    for tr in &rows[1..] {
        let cells: Vec<ElementRef<'_>> = tr.select(&SEL_CELL).collect();
        if cells.len() <= net_col {
            continue;
        }
        let col0 = text_of(cells[0]);
        if col0.is_empty() {
            continue;
        }
        let col0_low = col0.to_lowercase();
        if col0_low.starts_with("total") {
            total_net_cr = parse_inr_to_crores(&text_of(cells[net_col]));
            if let Some(g_idx) = gross_col {
                if g_idx < cells.len() {
                    total_gross_cr = parse_inr_to_crores(&text_of(cells[g_idx]));
                }
            }
            if let Some(d) = TOTAL_DAYS_RE
                .captures(&col0)
                .and_then(|c| c.get(1))
                .and_then(|m| m.as_str().parse::<i32>().ok())
            {
                max_day_seen = max_day_seen.max(d);
            }
            continue;
        }
        if col0_low.starts_with("week") {
            continue;
        }

        let Some(day_num) = DAY_NUM_RE
            .captures(&col0)
            .and_then(|c| c.get(1))
            .and_then(|m| m.as_str().parse::<i32>().ok())
        else {
            continue;
        };

        let net_txt = text_of(cells[net_col]);
        let Some(net_val) = parse_inr_to_crores(&net_txt) else {
            continue;
        };

        let mut change_val = pct_col
            .and_then(|idx| cells.get(idx))
            .and_then(|c| parse_percentage(&text_of(*c)));
        if change_val.is_none() && net_txt.contains('%') {
            change_val = parse_percentage(&net_txt);
        }

        let shows = shows_col
            .and_then(|idx| cells.get(idx))
            .and_then(|c| parse_int(&text_of(*c)));
        let occupancy_pct = occ_col
            .and_then(|idx| cells.get(idx))
            .and_then(|c| parse_occupancy(&text_of(*c)));

        let mut parsed_date = parse_date_flexible(&col0, Some(base_year));
        if let Some(ref d_str) = parsed_date {
            if let Ok(dt) = NaiveDate::parse_from_str(d_str, "%Y-%m-%d") {
                if let Some(pm) = prev_month {
                    if dt.month() < pm && pm >= 11 {
                        base_year += 1;
                        if let Some(rolled) =
                            NaiveDate::from_ymd_opt(base_year, dt.month(), dt.day())
                        {
                            parsed_date = Some(rolled.format("%Y-%m-%d").to_string());
                        }
                    }
                }
                prev_month = Some(dt.month());
            }
        } else if let Some(rel) = release_dt {
            if day_num >= 1 {
                parsed_date = Some(
                    (rel + chrono::Duration::days((day_num - 1) as i64))
                        .format("%Y-%m-%d")
                        .to_string(),
                );
            }
        }

        max_day_seen = max_day_seen.max(day_num);
        entries.push(DailyCollectionEntry {
            day: day_num,
            date: parsed_date,
            india_net_cr: net_val,
            change_pct: change_val,
            shows,
            occupancy_pct,
        });
    }

    entries.sort_by_key(|e| e.day);
    (entries, total_net_cr, total_gross_cr, max_day_seen)
}

fn is_valid_poster_url(url: &str) -> bool {
    let low = url.trim().to_lowercase();
    if !(low.starts_with("http://") || low.starts_with("https://") || low.starts_with('/')) {
        return false;
    }
    const BAD_TOKENS: &[&str] = &[
        "sacnilknewlogo",
        "/logo",
        "logo.",
        "favicon",
        ".svg",
        "sprite",
        "placeholder",
        "blank.",
        "/news300/",
    ];
    !BAD_TOKENS.iter().any(|tok| low.contains(tok))
}

fn extract_poster_url(doc: &Html, base_url: &str) -> Option<String> {
    for meta in doc.select(&SEL_META) {
        let prop = meta.value().attr("property").unwrap_or("");
        let name = meta.value().attr("name").unwrap_or("");
        if prop == "og:image" || name == "twitter:image" || prop == "twitter:image" {
            if let Some(content) = meta.value().attr("content") {
                if let Some(resolved) = resolve_url(base_url, content) {
                    if is_valid_poster_url(&resolved) {
                        return Some(resolved);
                    }
                }
            }
        }
    }

    for img in doc.select(&SEL_IMG_MOVIE) {
        let raw = img
            .value()
            .attr("src")
            .or_else(|| img.value().attr("data-src"))
            .unwrap_or("");
        if let Some(resolved) = resolve_url(base_url, raw) {
            if is_valid_poster_url(&resolved) {
                return Some(resolved);
            }
        }
    }
    None
}

/// Only extracts genuine movie trailers from HTML, explicitly rejecting Sacnilk box-office,
/// collection, review, and reaction embeds that Sacnilk pages routinely show.
fn extract_trailer_from_html(doc: &Html) -> (Option<String>, Option<String>) {
    for el in doc.select(&SEL_YOUTUBE_EMBED) {
        let val = el.value();
        let candidate = val
            .attr("src")
            .or_else(|| val.attr("data-src"))
            .or_else(|| val.attr("href"));
        let Some(raw) = candidate else {
            continue;
        };

        let meta_text = format!(
            "{} {} {} {}",
            raw,
            val.attr("title").unwrap_or(""),
            val.attr("aria-label").unwrap_or(""),
            text_of(el)
        );
        if is_blocked_trailer_text(&meta_text) {
            continue;
        }
        // Require explicit "trailer" label so unrelated embedded videos are never picked up.
        if !meta_text.to_lowercase().contains("trailer") {
            continue;
        }
        if let Some(video_id) = extract_youtube_video_id(raw) {
            let watch_url = build_youtube_watch_url(&video_id);
            return (Some(video_id), Some(watch_url));
        }
    }
    (None, None)
}

fn parse_movie_detail_html(html: &str, listing: &ListingCandidate) -> ParsedMovieDetail {
    let doc = Html::parse_document(html);

    let title = doc
        .select(&SEL_H1)
        .next()
        .map(text_of)
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| listing.title.clone());

    let hero_ww = doc
        .select(&SEL_HERO_WW)
        .next()
        .and_then(|el| parse_inr_to_crores(&text_of(el)));

    let hero_days = doc
        .select(&SEL_HERO_LBL)
        .next()
        .and_then(|el| {
            let txt = text_of(el);
            TOTAL_DAYS_RE
                .captures(&txt)
                .and_then(|c| c.get(1))
                .and_then(|m| m.as_str().parse::<i32>().ok())
        })
        .unwrap_or(0);

    let mut india_net = listing.india_net_cr;
    let mut india_gross = listing.india_gross_cr;
    let mut overseas = listing.overseas_cr;
    let mut budget = None;
    let mut verdict = listing.verdict.clone();

    for card in doc.select(&SEL_STAT_CARD) {
        let (Some(k_el), Some(v_el)) = (
            card.select(&SEL_STAT_KEY).next(),
            card.select(&SEL_STAT_VAL).next(),
        ) else {
            continue;
        };
        let key_txt = text_of(k_el).to_lowercase();
        let val_txt = text_of(v_el);
        if key_txt.contains("india net") {
            if let Some(v) = parse_inr_to_crores(&val_txt) {
                india_net = Some(v);
            }
        } else if key_txt.contains("india gross") {
            if let Some(v) = parse_inr_to_crores(&val_txt) {
                india_gross = Some(v);
            }
        } else if key_txt.contains("overseas") {
            if let Some(v) = parse_inr_to_crores(&val_txt) {
                overseas = Some(v);
            }
        } else if key_txt.contains("budget") {
            if let Some(v) = parse_inr_to_crores(&val_txt) {
                budget = Some(v);
            }
        } else if key_txt.contains("verdict") {
            if let Some(v) = normalize_verdict(Some(&val_txt)) {
                verdict = Some(v);
            }
        }
    }

    let mut release_date = listing.release_date.clone();
    let mut detected_lang = listing.original_language.clone();

    for card in doc.select(&SEL_INFO_CARD) {
        let txt = text_of(card);
        if txt.contains("Theatrical Release:") {
            if let Some(m) = THEATRICAL_RELEASE_RE.captures(&txt).and_then(|c| c.get(1)) {
                if let Some(d) = parse_date_flexible(m.as_str(), None) {
                    release_date = Some(d);
                }
            }
        }
        if detected_lang.is_none()
            && txt.contains("Languages:")
            && !txt.contains("Theatrical Release")
        {
            if let Some(m) = LANGUAGES_FIELD_RE.captures(&txt).and_then(|c| c.get(1)) {
                if let Some(lang_m) = ANY_LANG_RE.find(m.as_str()) {
                    detected_lang = Some(title_case(lang_m.as_str()));
                }
            }
        }
    }

    if detected_lang.is_none() {
        for p in doc.select(&SEL_DESC_P) {
            if let Some(c) = MOVIE_DESC_LANG_RE.captures(&text_of(p)) {
                detected_lang = Some(title_case(&c[1]));
                break;
            }
        }
    }

    // Cast summary extraction.
    let mut cast_summary: Option<String> = None;
    for h in doc.select(&SEL_CAST_HEADING) {
        if !text_of(h).to_lowercase().contains("cast") {
            continue;
        }
        if let Some(parent) = h.parent().and_then(ElementRef::wrap) {
            let noise = [
                "cast",
                "crew",
                "cast & crew",
                "director",
                "music director",
                "cinematographer",
                "editor",
                "production",
                "distribution",
            ];
            let mut names: Vec<String> = Vec::new();
            for el in parent.select(&SEL_CAST_TOKENS) {
                let raw = text_of(el);
                let clean = raw
                    .trim_matches(|c: char| !c.is_alphanumeric())
                    .trim()
                    .to_string();
                let low = clean.to_lowercase();
                if (2..=40).contains(&clean.len())
                    && !raw.contains(':')
                    && !raw.contains('+')
                    && !clean.chars().any(|c| c.is_ascii_digit())
                    && !noise.iter().any(|n| low == *n)
                    && !low.contains("cast")
                    && !low.contains("crew")
                    && !names.contains(&clean)
                {
                    names.push(clean);
                    if names.len() >= 5 {
                        break;
                    }
                }
            }
            if !names.is_empty() {
                cast_summary = Some(names.join(", "));
                break;
            }
        }
    }

    let fallback_year = release_date
        .as_deref()
        .and_then(|d| d.get(0..4))
        .and_then(|y| y.parse::<i32>().ok())
        .or_else(|| {
            doc.select(&SEL_TITLE).next().and_then(|t| {
                let txt = text_of(t);
                YEAR_IN_TITLE_RE
                    .find(&txt)
                    .and_then(|m| m.as_str().parse::<i32>().ok())
            })
        });

    let day_tables: Vec<ElementRef<'_>> = doc.select(&SEL_DAY_TABLE).collect();
    let primary_tbl = select_primary_day_table(&day_tables);
    let (daily_breakdown, table_net, table_gross, max_day_seen) =
        parse_day_table(primary_tbl, release_date.as_deref(), fallback_year);

    if india_net.is_none() {
        india_net = table_net;
    }
    if india_net.is_none() && !daily_breakdown.is_empty() {
        let sum: f64 = daily_breakdown.iter().map(|d| d.india_net_cr).sum();
        india_net = Some(round_to(sum, 4));
    }
    if india_gross.is_none() {
        india_gross = table_gross;
    }

    let mut worldwide = hero_ww.or(listing.worldwide_gross_cr);
    if worldwide.is_none() {
        if let (Some(ig), Some(ov)) = (india_gross, overseas) {
            worldwide = Some(round_to(ig + ov, 4));
        }
    }

    let theatrical_days = daily_breakdown.iter().filter(|d| d.day >= 1).count() as i32;
    let day_count = max_day_seen
        .max(hero_days)
        .max(theatrical_days)
        .max(listing.day_count);

    // Discover strictly matching quicknews Day N link on detail page if missing.
    let movie_slug = slug_from_movie_url(&listing.detail_url);
    let mut quicknews_url = listing.quicknews_url.clone();
    if !movie_slug.is_empty() && quicknews_url.is_none() {
        let mut best_day = 0;
        for a in doc.select(&SEL_QN_LINK) {
            let Some(href) = a.value().attr("href") else {
                continue;
            };
            if let Some(caps) = QUICKNEWS_DAY_RE.captures(href) {
                if caps["slug"].eq_ignore_ascii_case(&movie_slug) {
                    if let Ok(d_num) = caps["day"].parse::<i32>() {
                        if d_num > best_day {
                            best_day = d_num;
                            quicknews_url = resolve_url(&listing.detail_url, href);
                        }
                    }
                }
            }
        }
    }

    let effective_lang = if let Some(ref lang) = detected_lang {
        lang.clone()
    } else {
        listing.language.clone()
    };

    let poster_url = extract_poster_url(&doc, &listing.detail_url);
    let (trailer_youtube_id, trailer_url) = extract_trailer_from_html(&doc);

    ParsedMovieDetail {
        title,
        language: effective_lang,
        original_language: detected_lang,
        release_date,
        release_year: fallback_year,
        budget_cr: budget,
        india_net_cr: india_net.unwrap_or(0.0),
        india_gross_cr: india_gross,
        overseas_cr: overseas,
        worldwide_gross_cr: worldwide,
        verdict,
        day_count,
        max_day_seen,
        daily_breakdown,
        cast_summary,
        poster_url,
        trailer_youtube_id,
        trailer_url,
        quicknews_url,
        detail_url: listing.detail_url.clone(),
    }
}

fn parse_quicknews_html(
    html: &str,
    release_date: Option<&str>,
    fallback_year: Option<i32>,
) -> ParsedQuicknews {
    let doc = Html::parse_document(html);
    let tables: Vec<ElementRef<'_>> = doc.select(&SEL_QN_TABLE).collect();
    let primary_tbl = select_primary_day_table(&tables);
    let (daily_breakdown, india_net_cr, india_gross_cr, max_day_seen) =
        parse_day_table(primary_tbl, release_date, fallback_year);

    let mut detected_language: Option<String> = None;
    let mut detected_release: Option<String> = release_date.map(String::from);

    for card in doc.select(&SEL_INFO_CARD) {
        let txt = text_of(card);
        if detected_language.is_none() && txt.contains("Languages:") {
            if let Some(m) = LANGUAGES_FIELD_RE.captures(&txt).and_then(|c| c.get(1)) {
                if let Some(lang_m) = ANY_LANG_RE.find(m.as_str()) {
                    detected_language = Some(title_case(lang_m.as_str()));
                }
            }
        }
        if detected_release.is_none() && txt.contains("Theatrical Release:") {
            if let Some(m) = THEATRICAL_RELEASE_RE.captures(&txt).and_then(|c| c.get(1)) {
                detected_release = parse_date_flexible(m.as_str(), None);
            }
        }
    }

    ParsedQuicknews {
        daily_breakdown,
        india_net_cr,
        india_gross_cr,
        max_day_seen,
        detected_language,
        release_date: detected_release,
    }
}

fn merge_quicknews(detail: &mut ParsedMovieDetail, qn: &ParsedQuicknews, qn_url: &str) {
    let mut by_day: HashMap<i32, DailyCollectionEntry> = detail
        .daily_breakdown
        .drain(..)
        .map(|e| (e.day, e))
        .collect();

    for entry in &qn.daily_breakdown {
        by_day
            .entry(entry.day)
            .and_modify(|cur| {
                if cur.india_net_cr <= 0.0 && entry.india_net_cr > 0.0 {
                    cur.india_net_cr = entry.india_net_cr;
                }
                if cur.shows.is_none() {
                    cur.shows = entry.shows;
                }
                if cur.occupancy_pct.is_none() {
                    cur.occupancy_pct = entry.occupancy_pct;
                }
                if cur.change_pct.is_none() {
                    cur.change_pct = entry.change_pct;
                }
                if cur.date.is_none() {
                    cur.date = entry.date.clone();
                }
            })
            .or_insert_with(|| entry.clone());
    }

    let mut merged: Vec<DailyCollectionEntry> = by_day.into_values().collect();
    merged.sort_by_key(|e| e.day);

    if let Some(qn_net) = qn.india_net_cr {
        if qn_net > detail.india_net_cr {
            detail.india_net_cr = qn_net;
        }
    } else if !merged.is_empty() {
        let sum: f64 = merged.iter().map(|e| e.india_net_cr).sum();
        if sum > detail.india_net_cr {
            detail.india_net_cr = round_to(sum, 4);
        }
    }

    if let Some(qn_gross) = qn.india_gross_cr {
        if detail.india_gross_cr.map(|g| qn_gross > g).unwrap_or(true) {
            detail.india_gross_cr = Some(qn_gross);
        }
    }
    if let Some(ig) = detail.india_gross_cr {
        let derived_ww = round_to(ig + detail.overseas_cr.unwrap_or(0.0), 4);
        if detail
            .worldwide_gross_cr
            .map(|w| derived_ww > w)
            .unwrap_or(true)
        {
            detail.worldwide_gross_cr = Some(derived_ww);
        }
    }

    if detail.release_date.is_none() {
        detail.release_date = qn.release_date.clone();
    }
    if detail.original_language.is_none() {
        if let Some(ref lang) = qn.detected_language {
            detail.original_language = Some(lang.clone());
            detail.language = lang.clone();
        }
    }

    detail.day_count = detail
        .day_count
        .max(qn.max_day_seen)
        .max(merged.iter().filter(|e| e.day >= 1).count() as i32);
    detail.max_day_seen = detail.max_day_seen.max(qn.max_day_seen);
    detail.daily_breakdown = merged;
    detail.quicknews_url = Some(qn_url.to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_live_homepage_table() {
        let html = r#"
        <html><body>
          <table class="boxoffice-table">
            <tr><th>Film</th><th>India Net</th><th>Worldwide</th></tr>
            <tr>
              <td><a href="/movie/Aadu_3_2026">Aadu 3 Mollywood • 2026</a></td>
              <td>₹ 18.40 Cr</td>
              <td>₹ 42.10 Cr</td>
            </tr>
          </table>
          <a href="/quicknews/Aadu_3_2026_Box_Office_Collection_Day_4">Day 4 live</a>
        </body></html>
        "#;
        let items = parse_listings_html(html, "Pan-India", SACNILK_BASE_URL);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "Aadu 3");
        assert_eq!(items[0].india_net_cr, Some(18.4));
        assert_eq!(items[0].worldwide_gross_cr, Some(42.1));
        assert_eq!(items[0].day_count, 4);
        assert!(items[0].quicknews_url.is_some());
    }

    #[test]
    fn parses_movie_detail_and_day_table() {
        let html = r#"
        <html>
          <head><meta property="og:image" content="https://img.example.com/poster.jpg" /></head>
          <body>
            <h1>Aadu 3</h1>
            <div class="ds-hero-fig__v">₹ 42.10 Cr</div>
            <div class="ds-hero-fig__lbl">Worldwide gross · 4 days</div>
            <div class="ds-stat"><span class="ds-stat__k">India Net</span><span class="ds-stat__v">₹ 18.40 Cr</span></div>
            <div class="ds-stat"><span class="ds-stat__k">Verdict</span><span class="ds-stat__v">Super Hit</span></div>
            <div class="bg-white rounded-lg">Theatrical Release: 15 Dec 2026</div>
            <div class="bg-white rounded-lg">Languages: Malayalam, Tamil</div>
            <table class="ds-t ds-ww-t">
              <tr><th>Day</th><th>India Net</th><th>Gross</th><th>vs Day</th><th>Shows</th><th>Occ %</th></tr>
              <tr><td>Day 1 · 15 Dec</td><td>₹ 5.20 Cr</td><td>₹ 6.10 Cr</td><td>-</td><td>2,100</td><td>62.5%</td></tr>
              <tr><td>Day 2 · 16 Dec</td><td>₹ 4.80 Cr</td><td>₹ 5.60 Cr</td><td>down ▼ 7.7%</td><td>2,050</td><td>54.2%</td></tr>
              <tr><td>Total · 2 days</td><td>₹ 10.00 Cr</td><td>₹ 11.70 Cr</td><td></td><td></td><td></td></tr>
            </table>
          </body>
        </html>
        "#;
        let listing = ListingCandidate {
            source_url: SACNILK_BASE_URL.into(),
            detail_url: format!("{SACNILK_BASE_URL}/movie/Aadu_3_2026"),
            quicknews_url: None,
            title: "Aadu 3".into(),
            language: "Pan-India".into(),
            original_language: None,
            release_date: None,
            india_net_cr: None,
            india_gross_cr: None,
            overseas_cr: None,
            worldwide_gross_cr: None,
            verdict: None,
            day_count: 0,
            is_live_priority: true,
        };
        let detail = parse_movie_detail_html(html, &listing);
        assert_eq!(detail.language, "Malayalam");
        assert_eq!(detail.verdict.as_deref(), Some("Super Hit"));
        assert_eq!(detail.daily_breakdown.len(), 2);
        assert_eq!(detail.daily_breakdown[1].change_pct, Some(-7.7));
        assert_eq!(detail.daily_breakdown[1].shows, Some(2050));
        assert_eq!(detail.daily_breakdown[1].occupancy_pct, Some(54.2));
        assert_eq!(
            detail.poster_url.as_deref(),
            Some("https://img.example.com/poster.jpg")
        );
    }

    #[test]
    fn merges_quicknews_without_losing_higher_totals() {
        let mut detail = ParsedMovieDetail {
            title: "Test Film".into(),
            language: "Malayalam".into(),
            original_language: Some("Malayalam".into()),
            release_date: Some("2026-12-10".into()),
            release_year: Some(2026),
            budget_cr: None,
            india_net_cr: 12.0,
            india_gross_cr: Some(14.0),
            overseas_cr: Some(5.0),
            worldwide_gross_cr: Some(19.0),
            verdict: None,
            day_count: 1,
            max_day_seen: 1,
            daily_breakdown: vec![DailyCollectionEntry {
                day: 1,
                date: Some("2026-12-10".into()),
                india_net_cr: 12.0,
                change_pct: None,
                shows: None,
                occupancy_pct: None,
            }],
            cast_summary: None,
            poster_url: None,
            trailer_youtube_id: None,
            trailer_url: None,
            quicknews_url: None,
            detail_url: format!("{SACNILK_BASE_URL}/movie/Test_Film"),
        };
        let qn = ParsedQuicknews {
            daily_breakdown: vec![
                DailyCollectionEntry {
                    day: 1,
                    date: Some("2026-12-10".into()),
                    india_net_cr: 10.0, // Lower stale value must not overwrite 12.0
                    change_pct: None,
                    shows: Some(1200),
                    occupancy_pct: Some(55.0),
                },
                DailyCollectionEntry {
                    day: 2,
                    date: Some("2026-12-11".into()),
                    india_net_cr: 4.5,
                    change_pct: Some(-62.5),
                    shows: Some(1150),
                    occupancy_pct: Some(41.2),
                },
            ],
            india_net_cr: Some(16.5),
            india_gross_cr: Some(19.2),
            max_day_seen: 2,
            detected_language: Some("Malayalam".into()),
            release_date: None,
        };
        merge_quicknews(
            &mut detail,
            &qn,
            "https://www.sacnilk.com/quicknews/Test_Film_Day_2",
        );
        assert_eq!(detail.india_net_cr, 16.5);
        assert_eq!(detail.worldwide_gross_cr, Some(24.2));
        assert_eq!(detail.day_count, 2);
        assert_eq!(detail.daily_breakdown.len(), 2);
        assert_eq!(detail.daily_breakdown[0].india_net_cr, 12.0);
        assert_eq!(detail.daily_breakdown[0].occupancy_pct, Some(55.0));
        assert_eq!(detail.daily_breakdown[1].shows, Some(1150));
    }

    #[test]
    fn handles_malformed_or_empty_html_gracefully() {
        assert!(parse_listings_html("", "Pan-India", SACNILK_BASE_URL).is_empty());
        assert!(
            parse_listings_html("<html><body><div>broken", "Malayalam", SACNILK_BASE_URL)
                .is_empty()
        );
        let qn = parse_quicknews_html("not valid html at all", None, None);
        assert!(qn.daily_breakdown.is_empty());
        assert_eq!(qn.max_day_seen, 0);
    }

    #[test]
    fn extracts_official_youtube_trailer_when_present() {
        let html = r#"<html><body>
            <iframe title="Sacnilk Box Office Collection Analysis" src="https://www.youtube.com/embed/11111111111?rel=0"></iframe>
            <iframe title="Official Theatrical Trailer" src="https://www.youtube.com/embed/AbCdEfGhI12?rel=0"></iframe>
        </body></html>"#;
        let doc = Html::parse_document(html);
        let (yt_id, url) = extract_trailer_from_html(&doc);
        assert_eq!(yt_id.as_deref(), Some("AbCdEfGhI12"));
        assert_eq!(
            url.as_deref(),
            Some("https://www.youtube.com/watch?v=AbCdEfGhI12")
        );

        let only_sacnilk = r#"<html><body>
            <iframe title="Day 1 Box Office Collection - Sacnilk" src="https://www.youtube.com/embed/11111111111"></iframe>
            <iframe src="https://www.youtube.com/embed/22222222222"></iframe>
        </body></html>"#;
        let doc2 = Html::parse_document(only_sacnilk);
        assert_eq!(extract_trailer_from_html(&doc2), (None, None));
    }

    #[test]
    fn parses_sacnilk_ott_release_cards_cleanly() {
        let html = r#"<html><head>
          <script type="application/ld+json">
          {"@context":"https://schema.org","@graph":[
            {"@type":"Movie","name":"Ramayana","url":"https://www.sacnilk.com/movie/ramayana_part_1_2026","datePublished":"2026-12-17","genre":["Entertainment","Historical","Drama"]}
          ]}
          </script>
        </head><body>
          <a href="/movie/ramayana_part_1_2026" data-platforms="JioHotstar" data-languages="Hindi, Kannada, Malayalam, Tamil, Telugu">
            <img src="https://cdn.sacnilk.com/image/movie/2026/9986.jpg?v=211" alt="Ramayana">
            <div>Dec 17, 2026</div>
            <div>Ramayana</div>
          </a>
          <a href="/movie/Killer_2026" data-platforms="Amazon Prime Video" data-languages="Tamil, Telugu">
            <img src="https://cdn.sacnilk.com/image/placeholder/poster-v1.jpg" alt="Killer">
            <div>Dec 18, 2026</div>
          </a>
          <a href="/movie/Aaram_2026" data-platforms="Sonyliv" data-languages="Malayalam">
            <img src="https://cdn.sacnilk.com/image/movie/2026/14217.jpg" alt="Aaram">
            <div>Dec 11, 2026</div>
          </a>
          <a href="/movie/Missing_Meghana_2026" data-platforms="aha" data-languages="Telugu">
            <img src="https://cdn.sacnilk.com/image/movie/2026/14179.jpg" alt="Missing Meghana">
            <div>Dec 11, 2026</div>
          </a>
          <a href="/movie/Ayogya_2_2026" data-platforms="Zee5" data-languages="Kannada">
            <img src="https://cdn.sacnilk.com/image/movie/2026/14016.jpg" alt="Ayogya 2">
            <div>Dec 18, 2026</div>
          </a>
        </body></html>"#;

        let items = parse_ott_releases_html(html, "2026-12-21T14:00:00Z");
        assert_eq!(items.len(), 5);
        let ram = items.iter().find(|x| x.title == "Ramayana").unwrap();
        assert_eq!(ram.platform, "JioHotstar");
        assert_eq!(ram.expected_release_date.as_deref(), Some("2026-12-17"));
        assert_eq!(ram.language.as_deref(), Some("Pan-India"));
        assert_eq!(ram.genre.as_deref(), Some("Historical"));
        let killer = items.iter().find(|x| x.title == "Killer").unwrap();
        assert_eq!(killer.platform, "Prime Video");
        assert!(killer.poster_url.is_none()); // placeholder image rejected
        assert_eq!(
            items.iter().find(|x| x.title == "Aaram").unwrap().platform,
            "SonyLIV"
        );
        assert_eq!(
            items
                .iter()
                .find(|x| x.title == "Missing Meghana")
                .unwrap()
                .platform,
            "Aha"
        );
        assert_eq!(
            items
                .iter()
                .find(|x| x.title == "Ayogya 2")
                .unwrap()
                .platform,
            "ZEE5"
        );
    }
}

fn normalize_ott_platform_label(raw: &str) -> String {
    let parts: Vec<String> = raw
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|p| match p.to_lowercase().as_str() {
            "amazon prime video" | "prime video" => "Prime Video".to_string(),
            "disney plus hotstar" | "disney+ hotstar" | "hotstar" | "jiohotstar" => {
                "JioHotstar".to_string()
            }
            "jio cinema" | "jiocinema" => "JioCinema".to_string(),
            "sonyliv" | "sony liv" => "SonyLIV".to_string(),
            "zee5" => "ZEE5".to_string(),
            "aha" => "Aha".to_string(),
            "netflix" => "Netflix".to_string(),
            "manoramamax" => "ManoramaMAX".to_string(),
            "sun nxt" | "sunnxt" => "Sun NXT".to_string(),
            "kableone" | "kable one" => "KableOne".to_string(),
            other => title_case(other),
        })
        .collect();
    if parts.is_empty() {
        "OTT".to_string()
    } else {
        parts.join(", ")
    }
}

fn summarize_ott_languages(raw: &str) -> Option<String> {
    let langs: Vec<&str> = raw
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if langs.is_empty() {
        None
    } else if langs.len() >= 4 {
        Some("Pan-India".to_string())
    } else {
        Some(langs[0].to_string())
    }
}

fn extract_ott_ld_json_map(doc: &Html) -> HashMap<String, (Option<String>, Option<String>)> {
    let mut out: HashMap<String, (Option<String>, Option<String>)> = HashMap::new();
    let walk = |node: &Value, map: &mut HashMap<String, (Option<String>, Option<String>)>| {
        let is_movie = node
            .get("@type")
            .and_then(Value::as_str)
            .map(|t| t.eq_ignore_ascii_case("Movie"))
            .unwrap_or(false);
        if !is_movie {
            return;
        }
        let date_pub = node
            .get("datePublished")
            .and_then(Value::as_str)
            .and_then(|d| parse_date_flexible(d, None));
        let genre = node.get("genre").and_then(Value::as_array).and_then(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .find(|g| {
                    let low = g.to_lowercase();
                    !low.is_empty()
                        && low != "entertainment"
                        && !low.ends_with("cinema")
                        && low != "bollywood"
                        && low != "hollywood"
                        && low != "tollywood"
                        && low != "kollywood"
                        && low != "mollywood"
                        && low != "sandalwood"
                })
                .map(String::from)
        });
        if let Some(url) = node.get("url").and_then(Value::as_str) {
            map.insert(url.trim().to_lowercase(), (date_pub.clone(), genre.clone()));
        }
        if let Some(name) = node.get("name").and_then(Value::as_str) {
            map.insert(name.trim().to_lowercase(), (date_pub, genre));
        }
    };

    for script in doc.select(&SEL_LD_JSON) {
        let raw = script.text().collect::<String>();
        let Ok(parsed) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        if let Some(graph) = parsed.get("@graph").and_then(Value::as_array) {
            for item in graph {
                walk(item, &mut out);
            }
        } else if let Some(arr) = parsed.as_array() {
            for item in arr {
                walk(item, &mut out);
            }
        } else {
            walk(&parsed, &mut out);
        }
    }
    out
}

/// Parses Sacnilk `/ott-movie-releases` HTML cards into normalized `OttRelease` records.
pub fn parse_ott_releases_html(html: &str, now_utc: &str) -> Vec<OttRelease> {
    if html.trim().is_empty() {
        return Vec::new();
    }
    let doc = Html::parse_document(html);
    let ld_map = extract_ott_ld_json_map(&doc);
    let mut seen_slugs: HashSet<String> = HashSet::new();
    let mut items: Vec<OttRelease> = Vec::new();

    for card in doc.select(&SEL_OTT_CARD) {
        let Some(href) = card.value().attr("href").map(str::trim) else {
            continue;
        };
        let plat_raw = card.value().attr("data-platforms").unwrap_or("").trim();
        let lang_raw = card.value().attr("data-languages").unwrap_or("").trim();

        let img = card.select(&SEL_IMG).next();
        let title_from_alt = img
            .and_then(|el| el.value().attr("alt"))
            .map(collapse_ws)
            .filter(|s| !s.is_empty());
        let title = title_from_alt.unwrap_or_else(|| {
            let raw_slug = href.rsplit('/').next().unwrap_or("").trim_end_matches('/');
            humanize_movie_slug(raw_slug)
        });
        if title.is_empty() {
            continue;
        }

        let poster_url = img
            .and_then(|el| {
                el.value()
                    .attr("src")
                    .or_else(|| el.value().attr("data-src"))
            })
            .map(str::trim)
            .filter(|u| u.starts_with("https://") && !u.to_lowercase().contains("placeholder"))
            .map(String::from);

        let full_url_key = if href.starts_with("http") {
            href.to_lowercase()
        } else {
            format!("{SACNILK_BASE_URL}{href}").to_lowercase()
        };
        let ld_info = ld_map
            .get(&full_url_key)
            .or_else(|| ld_map.get(&title.to_lowercase()));

        let text = collapse_ws(&card.text().collect::<Vec<_>>().join(" "));
        let expected_release_date = RECENT_DATE_RE
            .find(&text)
            .and_then(|m| parse_date_flexible(m.as_str(), None))
            .or_else(|| ld_info.and_then(|(d, _)| d.clone()));
        let genre = ld_info.and_then(|(_, g)| g.clone());
        let language = summarize_ott_languages(lang_raw);
        let slug = canonical_slug(&title, language.as_deref(), true);
        if !seen_slugs.insert(slug.clone()) {
            continue;
        }

        items.push(OttRelease {
            id: None,
            slug,
            title,
            platform: normalize_ott_platform_label(plat_raw),
            expected_release_date,
            language,
            genre,
            poster_url,
            tmdb_id: None,
            trailer_url: None,
            trailer_youtube_id: None,
            last_updated: Some(now_utc.to_string()),
        });
    }

    items
}
