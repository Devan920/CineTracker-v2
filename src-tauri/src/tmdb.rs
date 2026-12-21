use std::time::Duration;

use chrono::{Duration as ChronoDuration, Utc};
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT};
use serde::Deserialize;

use crate::models::{MovieRecord, OttRelease};
use crate::normalizer::{
    build_youtube_watch_url, canonical_slug, extract_youtube_video_id, is_blocked_trailer_text,
    normalize_title,
};
use crate::tls::build_http_client;

const TMDB_API_BASE: &str = "https://api.themoviedb.org/3";
const TMDB_POSTER_BASE: &str = "https://image.tmdb.org/t/p/w500";

#[derive(Debug, Deserialize)]
struct TmdbSearchResponse {
    #[serde(default)]
    results: Vec<TmdbSearchMovie>,
}

#[derive(Debug, Deserialize)]
struct TmdbSearchMovie {
    id: i64,
    #[serde(default)]
    release_date: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TmdbVideosResponse {
    #[serde(default)]
    results: Vec<TmdbVideo>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TmdbVideo {
    pub site: String,
    #[serde(rename = "type")]
    pub video_type: String,
    pub key: String,
    #[serde(default)]
    pub official: bool,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub published_at: String,
}

#[derive(Debug, Deserialize)]
struct TmdbDiscoverResponse {
    #[serde(default)]
    results: Vec<TmdbDiscoverMovie>,
}

#[derive(Debug, Deserialize)]
struct TmdbDiscoverMovie {
    id: i64,
    #[serde(default)]
    title: String,
    #[serde(default)]
    original_language: Option<String>,
    #[serde(default)]
    release_date: Option<String>,
    #[serde(default)]
    poster_path: Option<String>,
    #[serde(default)]
    genre_ids: Vec<i32>,
}

#[derive(Debug, Deserialize)]
struct TmdbWatchProvidersResponse {
    #[serde(default)]
    results: std::collections::HashMap<String, TmdbRegionProviders>,
}

#[derive(Debug, Deserialize)]
struct TmdbRegionProviders {
    #[serde(default)]
    flatrate: Vec<TmdbWatchProvider>,
}

#[derive(Debug, Deserialize)]
struct TmdbWatchProvider {
    #[serde(default)]
    provider_name: String,
}

fn title_token_overlap(candidate_name: &str, movie_title: &str) -> usize {
    let norm_movie = normalize_title(movie_title, false);
    if norm_movie.is_empty() {
        return 0;
    }
    let norm_cand = normalize_title(candidate_name, false);
    norm_movie
        .split_whitespace()
        .filter(|tok| tok.len() >= 2 && norm_cand.contains(tok))
        .count()
}

/// Strictly selects the best official YouTube Trailer matching the movie title & year
/// (never teasers, reviews, shorts, fan edits, or Sacnilk clips).
pub fn pick_official_youtube_trailer(
    videos: &[TmdbVideo],
    movie_title: &str,
    release_year: Option<&str>,
) -> Option<String> {
    let mut candidates: Vec<&TmdbVideo> = videos
        .iter()
        .filter(|v| {
            v.site.eq_ignore_ascii_case("YouTube")
                && v.video_type.eq_ignore_ascii_case("Trailer")
                && !is_blocked_trailer_text(&v.name)
                && extract_youtube_video_id(&v.key).is_some()
        })
        .collect();

    candidates.sort_by(|a, b| {
        b.official
            .cmp(&a.official)
            .then_with(|| {
                let a_has_official = a.name.to_lowercase().contains("official");
                let b_has_official = b.name.to_lowercase().contains("official");
                b_has_official.cmp(&a_has_official)
            })
            .then_with(|| {
                let a_hits = title_token_overlap(&a.name, movie_title);
                let b_hits = title_token_overlap(&b.name, movie_title);
                b_hits.cmp(&a_hits)
            })
            .then_with(|| {
                let a_year = release_year.map(|y| a.name.contains(y)).unwrap_or(false);
                let b_year = release_year.map(|y| b.name.contains(y)).unwrap_or(false);
                b_year.cmp(&a_year)
            })
            .then_with(|| b.published_at.cmp(&a.published_at))
    });

    candidates
        .first()
        .and_then(|v| extract_youtube_video_id(&v.key))
}

fn build_tmdb_client() -> Option<reqwest::Client> {
    let mut headers = HeaderMap::new();
    headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
    build_http_client(headers, Duration::from_secs(8), Duration::from_secs(12), 4).ok()
}

/// Fetches the official YouTube trailer video ID via TMDB v3 `/videos` using a runtime API key.
/// Never throws or crashes; returns `None` on network errors or missing matches.
pub async fn fetch_official_trailer_id(
    api_key: &str,
    tmdb_id: Option<i64>,
    title: &str,
    release_year: Option<&str>,
) -> Option<String> {
    let key = api_key.trim();
    if key.is_empty() {
        return None;
    }
    let client = build_tmdb_client()?;

    let resolved_id = match tmdb_id {
        Some(id) if id > 0 => id,
        _ => search_tmdb_movie_id(&client, key, title, release_year).await?,
    };

    let url = format!("{TMDB_API_BASE}/movie/{resolved_id}/videos");
    let resp = client
        .get(url)
        .query(&[("api_key", key)])
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let payload: TmdbVideosResponse = resp.json().await.ok()?;
    pick_official_youtube_trailer(&payload.results, title, release_year)
}

async fn search_tmdb_movie_id(
    client: &reqwest::Client,
    api_key: &str,
    title: &str,
    release_year: Option<&str>,
) -> Option<i64> {
    let clean_title = title.trim();
    if clean_title.is_empty() {
        return None;
    }
    let mut params: Vec<(&str, &str)> = vec![("api_key", api_key), ("query", clean_title)];
    if let Some(year) =
        release_year.filter(|y| y.len() == 4 && y.chars().all(|c| c.is_ascii_digit()))
    {
        params.push(("year", year));
    }
    let resp = client
        .get(format!("{TMDB_API_BASE}/search/movie"))
        .query(&params)
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let payload: TmdbSearchResponse = resp.json().await.ok()?;
    if let Some(year) = release_year {
        if let Some(matched) = payload.results.iter().find(|m| {
            m.release_date
                .as_deref()
                .map(|d| d.starts_with(year))
                .unwrap_or(false)
        }) {
            return Some(matched.id);
        }
    }
    payload.results.first().map(|m| m.id)
}

/// Enriches scraped movies missing a verified official YouTube trailer using TMDB v3.
pub async fn enrich_missing_trailers(movies: &mut [MovieRecord], api_key: &str) -> usize {
    let mut enriched = 0;
    for movie in movies.iter_mut() {
        if movie
            .trailer_youtube_id
            .as_deref()
            .and_then(extract_youtube_video_id)
            .is_some()
        {
            continue;
        }
        let year = movie
            .release_date
            .as_deref()
            .and_then(|d| d.get(0..4))
            .filter(|y| y.chars().all(|c| c.is_ascii_digit()));
        if let Some(yt_id) =
            fetch_official_trailer_id(api_key, movie.tmdb_id, &movie.title, year).await
        {
            movie.trailer_url = Some(build_youtube_watch_url(&yt_id));
            movie.trailer_youtube_id = Some(yt_id);
            enriched += 1;
        }
    }
    enriched
}

fn map_language_code(code: Option<&str>) -> Option<String> {
    let label = match code?.trim().to_lowercase().as_str() {
        "ml" => "Malayalam",
        "ta" => "Tamil",
        "hi" => "Hindi",
        "te" => "Telugu",
        "kn" => "Kannada",
        "en" => "English",
        "bn" => "Bengali",
        "mr" => "Marathi",
        "pa" => "Punjabi",
        _ => return None,
    };
    Some(label.to_string())
}

fn map_genre_id(id: i32) -> Option<String> {
    let label = match id {
        28 => "Action",
        12 => "Adventure",
        16 => "Animation",
        35 => "Comedy",
        80 => "Crime",
        99 => "Documentary",
        18 => "Drama",
        10751 => "Family",
        14 => "Fantasy",
        36 => "History",
        27 => "Horror",
        10402 => "Music",
        9648 => "Mystery",
        10749 => "Romance",
        878 => "Sci-Fi",
        53 => "Thriller",
        10752 => "War",
        _ => return None,
    };
    Some(label.to_string())
}

fn normalize_ott_provider(raw: &str) -> String {
    let trimmed = raw.trim();
    match trimmed.to_lowercase().as_str() {
        "amazon prime video" => "Prime Video".to_string(),
        "disney plus hotstar" | "hotstar" => "JioHotstar".to_string(),
        "netflix standard with ads" => "Netflix".to_string(),
        "apple tv plus" => "Apple TV+".to_string(),
        _ => trimmed.to_string(),
    }
}

/// Fetches live Indian OTT streaming releases via TMDB `/discover/movie` + `/watch/providers`
/// (region `IN`, monetization `flatrate`) using a runtime API key. Never panics on errors.
pub async fn fetch_upcoming_ott_releases(api_key: &str, limit: usize) -> Vec<OttRelease> {
    let key = api_key.trim();
    if key.is_empty() {
        return Vec::new();
    }
    let Some(client) = build_tmdb_client() else {
        return Vec::new();
    };

    let today = Utc::now().date_naive();
    let gte = (today - ChronoDuration::days(120))
        .format("%Y-%m-%d")
        .to_string();
    let lte = (today + ChronoDuration::days(60))
        .format("%Y-%m-%d")
        .to_string();
    let now_iso = Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);

    let resp = match client
        .get(format!("{TMDB_API_BASE}/discover/movie"))
        .query(&[
            ("api_key", key),
            ("watch_region", "IN"),
            ("with_watch_monetization_types", "flatrate"),
            ("with_origin_country", "IN"),
            ("include_adult", "false"),
            ("sort_by", "popularity.desc"),
            ("primary_release_date.gte", gte.as_str()),
            ("primary_release_date.lte", lte.as_str()),
        ])
        .send()
        .await
    {
        Ok(r) if r.status().is_success() => r,
        _ => return Vec::new(),
    };

    let payload: TmdbDiscoverResponse = match resp.json().await {
        Ok(p) => p,
        Err(_) => return Vec::new(),
    };

    let target = limit.clamp(1, 20);
    let mut items = Vec::with_capacity(target);

    for movie in payload.results.into_iter().take(target + 6) {
        if items.len() >= target {
            break;
        }
        let clean_title = movie.title.trim();
        if clean_title.is_empty() {
            continue;
        }

        let providers_resp = match client
            .get(format!(
                "{TMDB_API_BASE}/movie/{}/watch/providers",
                movie.id
            ))
            .query(&[("api_key", key)])
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => r,
            _ => continue,
        };
        let providers: TmdbWatchProvidersResponse = match providers_resp.json().await {
            Ok(p) => p,
            Err(_) => continue,
        };
        let Some(platform_raw) = providers
            .results
            .get("IN")
            .and_then(|in_region| in_region.flatrate.first())
            .map(|p| p.provider_name.trim())
            .filter(|s| !s.is_empty())
        else {
            continue;
        };

        let language = map_language_code(movie.original_language.as_deref());
        let genre = movie.genre_ids.first().copied().and_then(map_genre_id);
        let poster_url = movie
            .poster_path
            .as_deref()
            .map(str::trim)
            .filter(|p| p.starts_with('/'))
            .map(|p| format!("{TMDB_POSTER_BASE}{p}"));

        items.push(OttRelease {
            id: None,
            slug: canonical_slug(clean_title, language.as_deref(), true),
            title: clean_title.to_string(),
            platform: normalize_ott_provider(platform_raw),
            expected_release_date: movie.release_date.filter(|d| !d.trim().is_empty()),
            language,
            genre,
            poster_url,
            tmdb_id: Some(movie.id),
            trailer_url: None,
            trailer_youtube_id: None,
            last_updated: Some(now_iso.clone()),
        });
    }

    items
}

/// Enriches scraped Sacnilk OTT releases with TMDB ID, missing poster/genre, and official YouTube trailer.
pub async fn enrich_ott_releases(items: &mut [OttRelease], api_key: &str) -> usize {
    let key = api_key.trim();
    if key.is_empty() || items.is_empty() {
        return 0;
    }
    let Some(client) = build_tmdb_client() else {
        return 0;
    };

    let mut enriched = 0;
    for item in items.iter_mut() {
        let year = item
            .expected_release_date
            .as_deref()
            .and_then(|d| d.get(0..4))
            .filter(|y| y.chars().all(|c| c.is_ascii_digit()));

        let mut params: Vec<(&str, &str)> = vec![("api_key", key), ("query", item.title.trim())];
        if let Some(yr) = year {
            params.push(("year", yr));
        }

        let matched = match client
            .get(format!("{TMDB_API_BASE}/search/movie"))
            .query(&params)
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => r
                .json::<TmdbDiscoverResponse>()
                .await
                .ok()
                .and_then(|p| p.results.into_iter().next()),
            _ => None,
        };

        let Some(hit) = matched else {
            continue;
        };

        let mut changed = false;
        if item.tmdb_id.is_none() {
            item.tmdb_id = Some(hit.id);
            changed = true;
        }
        if item.poster_url.is_none() {
            if let Some(path) = hit.poster_path.as_deref().filter(|p| p.starts_with('/')) {
                item.poster_url = Some(format!("{TMDB_POSTER_BASE}{path}"));
                changed = true;
            }
        }
        if item.genre.is_none() {
            if let Some(g) = hit.genre_ids.first().copied().and_then(map_genre_id) {
                item.genre = Some(g);
                changed = true;
            }
        }
        if item.trailer_youtube_id.is_none() {
            if let Ok(v_resp) = client
                .get(format!("{TMDB_API_BASE}/movie/{}/videos", hit.id))
                .query(&[("api_key", key)])
                .send()
                .await
            {
                if v_resp.status().is_success() {
                    if let Ok(v_payload) = v_resp.json::<TmdbVideosResponse>().await {
                        if let Some(yt_id) =
                            pick_official_youtube_trailer(&v_payload.results, &item.title, year)
                        {
                            item.trailer_url = Some(build_youtube_watch_url(&yt_id));
                            item.trailer_youtube_id = Some(yt_id);
                            changed = true;
                        }
                    }
                }
            }
        }
        if changed {
            enriched += 1;
        }
    }

    enriched
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_official_youtube_trailer_and_blocks_sacnilk() {
        let videos = vec![
            TmdbVideo {
                site: "YouTube".into(),
                video_type: "Trailer".into(),
                key: "11111111111".into(),
                official: true,
                name: "Sacnilk Box Office Collection Analysis".into(),
                published_at: "2026-12-10T00:00:00Z".into(),
            },
            TmdbVideo {
                site: "Vimeo".into(),
                video_type: "Trailer".into(),
                key: "22222222222".into(),
                official: true,
                name: "Official Trailer".into(),
                published_at: "2026-12-12T00:00:00Z".into(),
            },
            TmdbVideo {
                site: "YouTube".into(),
                video_type: "Teaser".into(),
                key: "33333333333".into(),
                official: true,
                name: "Official Teaser".into(),
                published_at: "2026-12-15T00:00:00Z".into(),
            },
            TmdbVideo {
                site: "YouTube".into(),
                video_type: "Trailer".into(),
                key: "44444444444".into(),
                official: false,
                name: "Fan Trailer".into(),
                published_at: "2026-12-11T00:00:00Z".into(),
            },
            TmdbVideo {
                site: "YouTube".into(),
                video_type: "Trailer".into(),
                key: "55555555555".into(),
                official: true,
                name: "Aadu 3 Official Theatrical Trailer 2026".into(),
                published_at: "2026-12-09T00:00:00Z".into(),
            },
        ];
        assert_eq!(
            pick_official_youtube_trailer(&videos, "Aadu 3", Some("2026")),
            Some("55555555555".to_string())
        );
    }
}
