use std::sync::LazyLock;

use chrono::{Datelike, FixedOffset, NaiveDate, Utc};
use regex::Regex;
use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

static FOREIGN_CURRENCY_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:\$|usd|€|eur|£|gbp|million|billion|\bmn\b|\bbn\b)").unwrap()
});
static INR_INDICATOR_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(?:₹|inr|rs\.?|cr|lakh|lac)").unwrap());
static PAREN_ANNOTATION_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\([^)]*\)").unwrap());
static CURRENCY_NOISE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:₹|\brs\.?|\binr\b|\bre\.?|\bapprox\.?|\best\.?|~|\*|\+)").unwrap()
});
static NUMERIC_UNIT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?P<sign>-)?\s*(?P<num>\d+(?:,\d{2,3})+(?:\.\d+)?|\d+(?:\.\d+)?)\s*(?P<unit>crores?|crs?\.?|cr\.?|lakhs?|lacs?|l\.?|thousands?|k)?",
    )
    .unwrap()
});
static PCT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?P<sign>[+-])?\s*(?P<num>\d+(?:\.\d+)?)\s*%").unwrap());
static WS_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());
static DATE_CLEAN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(?:mon|tue|wed|thu|fri|sat|sun)(?:day)?\b[,\s]*").unwrap());
static DATE_SEPT_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bsept\b").unwrap());
static DATE_EXTRACT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(\d{4}-\d{2}-\d{2}|\d{1,2}\s+(?:jan|feb|mar|apr|may|jun|jul|aug|sep|sept|oct|nov|dec)[a-z]*(?:\s+\d{4})?|(?:jan|feb|mar|apr|may|jun|jul|aug|sep|sept|oct|nov|dec)[a-z]*\s+\d{1,2},?\s+\d{4}|\d{1,2}[/-]\d{1,2}[/-]\d{4})",
    )
    .unwrap()
});
static PARENS_TAG_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)[\(\[]\s*(?:hindi|malayalam|tamil|telugu|kannada|english|marathi|punjabi|bengali|pan[- ]india|dubbed|3d|imax|20\d{2}|19\d{2})\s*[\)\]]",
    )
    .unwrap()
});
static TRAILING_YEAR_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s+(?:20\d{2}|19\d{2})$").unwrap());
static SUBTITLE_SPLIT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s*(?::|—|–|\s-\s)\s*").unwrap());
static PART_WORD_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(?:part|chapter|vol\.?|volume)\s+(\d+|ii|iii|iv|v|vi|vii|viii|ix|x)\b")
        .unwrap()
});
static TRAILING_ROMAN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b(ii|iii|iv|v|vi|vii|viii|ix|x)$").unwrap());
static YOUTUBE_ID_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:youtu\.be/|youtube(?:-nocookie)?\.com/(?:watch\?.*?v=|embed/|live/))([A-Za-z0-9_-]{11})").unwrap()
});
static BLOCKED_TRAILER_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:sacnilk|box\s*office|boxoffice|collection|review|reaction|breakdown|explained|prediction|roast|spoof|parody|fan[\s\-]*made|fan[\s\-]*edit|status\s*edit|whatsapp\s*status|jukebox|shorts)\b|@sacnilk|/shorts/|#shorts",
    )
    .unwrap()
});
static BARE_YOUTUBE_ID_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_-]{11}$").unwrap());
static NON_ALNUM_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^a-z0-9\s]").unwrap());
static MULTI_DASH_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"-{2,}").unwrap());
static DIGITS_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d").unwrap());

static VERDICT_PATTERNS: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    vec![
        (
            Regex::new(r"(?i)\ball[\s\-]*time[\s\-]*blockbuster\b").unwrap(),
            "All Time Blockbuster",
        ),
        (
            Regex::new(r"(?i)\bmega[\s\-]*blockbuster\b").unwrap(),
            "Blockbuster",
        ),
        (Regex::new(r"(?i)\bblockbuster\b").unwrap(), "Blockbuster"),
        (
            Regex::new(r"(?i)\bsuper[\s\-]*duper[\s\-]*hit\b").unwrap(),
            "Super Hit",
        ),
        (Regex::new(r"(?i)\bsuper[\s\-]*hit\b").unwrap(), "Super Hit"),
        (Regex::new(r"(?i)\bsemi[\s\-]*hit\b").unwrap(), "Semi-Hit"),
        (Regex::new(r"(?i)\bhit\b").unwrap(), "Hit"),
        (Regex::new(r"(?i)\bplus\b").unwrap(), "Plus"),
        (
            Regex::new(r"(?i)\bbelow[\s\-]*average\b").unwrap(),
            "Below Average",
        ),
        (Regex::new(r"(?i)\baverage\b").unwrap(), "Average"),
        (Regex::new(r"(?i)\bdisaster\b").unwrap(), "Disaster"),
        (Regex::new(r"(?i)\bflop\b").unwrap(), "Flop"),
    ]
});

const NULL_TOKENS: &[&str] = &[
    "",
    "-",
    "--",
    "---",
    "—",
    "–",
    "tba",
    "tbd",
    "n/a",
    "na",
    "nil",
    "none",
    "null",
    "awaited",
    "updating",
    "yet to be updated",
    "not available",
    "?",
];

pub fn round_to(val: f64, decimals: i32) -> f64 {
    let factor = 10_f64.powi(decimals);
    (val * factor).round() / factor
}

pub fn collapse_ws(input: &str) -> String {
    WS_RE.replace_all(input.trim(), " ").into_owned()
}

/// Convert messy Indian box office currency strings into standardized Crores (4 decimal places).
///
/// Examples:
/// - `"₹ 12.45 Cr"` -> `Some(12.45)`
/// - `"₹1,149.30 Cr"` -> `Some(1149.3)`
/// - `"45.2 Lakhs"` -> `Some(0.452)`
/// - `"₹45 L"` -> `Some(0.45)`
/// - `"1803.1*"` -> `Some(1803.1)`
/// - `"242 (4-day)"` -> `Some(242.0)`
/// - `"$500M"` / `"TBA"` / `"-"` -> `None`
pub fn parse_inr_to_crores(raw: &str) -> Option<f64> {
    let text = raw.trim();
    if text.is_empty() {
        return None;
    }

    if FOREIGN_CURRENCY_RE.is_match(text) && !INR_INDICATOR_RE.is_match(text) {
        return None;
    }

    let without_parens = PAREN_ANNOTATION_RE.replace_all(text, " ");
    let cleaned = CURRENCY_NOISE_RE.replace_all(&without_parens, " ");
    let cleaned = collapse_ws(&cleaned);

    let lowered = cleaned.to_lowercase();
    if NULL_TOKENS.contains(&lowered.as_str()) || !DIGITS_RE.is_match(&cleaned) {
        return None;
    }

    let caps = NUMERIC_UNIT_RE.captures(&cleaned)?;
    let num_str = caps.name("num")?.as_str().replace(',', "");
    let mut numeric_val = num_str.parse::<f64>().ok()?;
    if !numeric_val.is_finite() {
        return None;
    }
    if caps.name("sign").is_some() {
        numeric_val = -numeric_val;
    }
    if numeric_val < 0.0 {
        return None;
    }

    let unit = caps
        .name("unit")
        .map(|m| m.as_str().to_lowercase().trim_end_matches('.').to_string())
        .unwrap_or_default();

    let crores = match unit.as_str() {
        "cr" | "crs" | "crore" | "crores" => numeric_val,
        "l" | "lakh" | "lakhs" | "lac" | "lacs" => numeric_val / 100.0,
        "k" | "thousand" | "thousands" => numeric_val / 10_000.0,
        _ => {
            // Heuristic guard: raw rupee figures >= 100,000 (e.g., "50,00,000") are not Crores.
            if numeric_val.abs() >= 100_000.0 {
                numeric_val / 10_000_000.0
            } else {
                numeric_val
            }
        }
    };

    Some(round_to(crores, 4))
}

/// Parse percentage strings such as `"down ▼ 12.4%"`, `"up ▲ 45.3%"`, or `"+10.2%"`.
pub fn parse_percentage(raw: &str) -> Option<f64> {
    let text = raw.trim();
    if text.is_empty() || NULL_TOKENS.contains(&text.to_lowercase().as_str()) {
        return None;
    }
    let caps = PCT_RE.captures(text)?;
    let mut val = caps.name("num")?.as_str().parse::<f64>().ok()?;
    if !val.is_finite() {
        return None;
    }
    let sign = caps.name("sign").map(|m| m.as_str());
    let lowered = text.to_lowercase();
    if sign == Some("-")
        || lowered.contains("down")
        || text.contains('▼')
        || lowered.contains("drop")
    {
        val = -val.abs();
    } else if sign == Some("+") || lowered.contains("up") || text.contains('▲') {
        val = val.abs();
    }
    Some(round_to(val, 2))
}

/// Parse occupancy percentages clamped strictly to `[0.0, 100.0]`.
pub fn parse_occupancy(raw: &str) -> Option<f64> {
    let val = parse_percentage(raw)?;
    if (0.0..=100.0).contains(&val) {
        Some(val)
    } else {
        None
    }
}

/// Parse non-negative integer counts (e.g., shows: `"12,480"` -> `Some(12480)`).
pub fn parse_int(raw: &str) -> Option<i32> {
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse::<i32>().ok()
    }
}

/// Normalize diverse date strings into ISO `YYYY-MM-DD`.
pub fn parse_date_flexible(raw: &str, default_year: Option<i32>) -> Option<String> {
    let text = DATE_CLEAN_RE.replace_all(raw, " ");
    let text = DATE_SEPT_RE.replace_all(&text, "Sep");
    let m = DATE_EXTRACT_RE.find(&text)?;
    let candidate = collapse_ws(&m.as_str().replace(',', " "));
    let year = default_year.unwrap_or_else(|| Utc::now().year());

    let formats_with_year = [
        "%Y-%m-%d", "%d %b %Y", "%d %B %Y", "%b %d %Y", "%B %d %Y", "%d-%m-%Y", "%d/%m/%Y",
    ];
    for fmt in formats_with_year {
        if let Ok(dt) = NaiveDate::parse_from_str(&candidate, fmt) {
            return Some(dt.format("%Y-%m-%d").to_string());
        }
    }

    let with_year = format!("{} {}", candidate, year);
    for fmt in ["%d %b %Y", "%d %B %Y", "%b %d %Y", "%B %d %Y"] {
        if let Ok(dt) = NaiveDate::parse_from_str(&with_year, fmt) {
            return Some(dt.format("%Y-%m-%d").to_string());
        }
    }

    None
}

/// Normalize box office verdicts into canonical CineTracker labels.
pub fn normalize_verdict(raw: Option<&str>) -> Option<String> {
    let cleaned = collapse_ws(raw?);
    if cleaned.is_empty() || NULL_TOKENS.contains(&cleaned.to_lowercase().as_str()) {
        return None;
    }
    for (re, label) in VERDICT_PATTERNS.iter() {
        if re.is_match(&cleaned) {
            return Some((*label).to_string());
        }
    }
    if cleaned.len() <= 40 {
        Some(title_case(&cleaned))
    } else {
        None
    }
}

pub fn title_case(s: &str) -> String {
    s.split_whitespace()
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => {
                    first.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase()
                }
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn roman_to_digit(tok: &str) -> &str {
    match tok.to_lowercase().as_str() {
        "ii" => "2",
        "iii" => "3",
        "iv" => "4",
        "v" => "5",
        "vi" => "6",
        "vii" => "7",
        "viii" => "8",
        "ix" => "9",
        "x" => "10",
        _ => tok,
    }
}

/// Normalize a movie title consistently with CineTracker's Python `title_matcher.py`.
pub fn normalize_title(title: &str, strip_subtitle: bool) -> String {
    if title.trim().is_empty() {
        return String::new();
    }
    let ascii_text: String = title.nfkd().filter(|c| !is_combining_mark(*c)).collect();
    let mut cleaned = PARENS_TAG_RE
        .replace_all(ascii_text.trim(), "")
        .into_owned();
    cleaned = TRAILING_YEAR_RE.replace_all(&cleaned, "").into_owned();
    cleaned = cleaned.replace('&', " and ");

    if strip_subtitle {
        if let Some(first) = SUBTITLE_SPLIT_RE.split(&cleaned).next() {
            let trimmed = first.trim();
            if trimmed.len() >= 2 {
                cleaned = trimmed.to_string();
            }
        }
    }

    let lowered = cleaned.to_lowercase();
    let replaced_part = PART_WORD_RE.replace_all(&lowered, |caps: &regex::Captures| {
        roman_to_digit(&caps[1]).to_string()
    });
    let replaced_roman = TRAILING_ROMAN_RE.replace_all(&replaced_part, |caps: &regex::Captures| {
        roman_to_digit(&caps[1]).to_string()
    });
    let alnum = NON_ALNUM_RE.replace_all(&replaced_roman, " ");
    collapse_ws(&alnum)
}

/// Produce a deterministic URL-safe canonical `movie_slug` matching CineTracker's DB unique key.
pub fn canonical_slug(title: &str, language: Option<&str>, strip_subtitle: bool) -> String {
    let norm = normalize_title(title, strip_subtitle);
    let mut slug = MULTI_DASH_RE
        .replace_all(&norm.replace(' ', "-"), "-")
        .trim_matches('-')
        .to_string();
    if slug.is_empty() {
        slug = "untitled-movie".to_string();
    }
    if let Some(lang) = language {
        let lang_slug = NON_ALNUM_RE
            .replace_all(&lang.to_lowercase(), "-")
            .trim_matches('-')
            .replace(' ', "-");
        let lang_slug = MULTI_DASH_RE
            .replace_all(&lang_slug, "-")
            .trim_matches('-')
            .to_string();
        if !lang_slug.is_empty() && !slug.ends_with(&format!("-{}", lang_slug)) {
            slug = format!("{}-{}", slug, lang_slug);
        }
    }
    slug
}

/// Sanitize `primary_source` to match CineTracker's white-label RLS schema convention.
pub fn sanitize_source_name(source: &str, whitelabel: bool) -> String {
    if !whitelabel {
        return source.trim().to_lowercase();
    }
    let key = source.trim().to_lowercase();
    if key.is_empty() || key == "sacnilk" || key.contains("sacnilk") {
        "cinetracker_bo".to_string()
    } else if key.contains("koimoi") {
        "cinetracker_trade".to_string()
    } else if key == "x" || key == "twitter" || key.contains("x_tracker") {
        "cinetracker_pulse".to_string()
    } else {
        key
    }
}

/// Returns `(utc_rfc3339, ist_formatted)` for consistent dual-zone `last_updated` stamps.
pub fn now_utc_and_ist() -> (String, String) {
    let now_utc = Utc::now();
    let utc_iso = now_utc.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let ist_offset = FixedOffset::east_opt(5 * 3600 + 30 * 60).expect("valid IST offset");
    let ist_str = now_utc
        .with_timezone(&ist_offset)
        .format("%d %b %Y, %I:%M %p IST")
        .to_string();
    (utc_iso, ist_str)
}

/// Convert a UTC RFC3339 timestamp string into readable IST (`Asia/Kolkata`, UTC+05:30).
pub fn format_utc_to_ist(utc_iso: &str) -> Option<String> {
    let parsed = chrono::DateTime::parse_from_rfc3339(utc_iso).ok()?;
    let ist_offset = FixedOffset::east_opt(5 * 3600 + 30 * 60)?;
    Some(
        parsed
            .with_timezone(&ist_offset)
            .format("%d %b %Y, %I:%M %p IST")
            .to_string(),
    )
}

/// Returns true when text references box-office / Sacnilk / review / reaction / shorts /
/// fan-edit noise that must never be mistaken for an official movie trailer.
pub fn is_blocked_trailer_text(text: &str) -> bool {
    BLOCKED_TRAILER_RE.is_match(text)
}

/// Extract a canonical 11-character YouTube video ID from a raw ID or YouTube URL.
pub fn extract_youtube_video_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || is_blocked_trailer_text(trimmed) {
        return None;
    }
    if BARE_YOUTUBE_ID_RE.is_match(trimmed) {
        return Some(trimmed.to_string());
    }
    YOUTUBE_ID_RE
        .captures(trimmed)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
}

/// Build a canonical YouTube watch URL from an 11-character video ID.
pub fn build_youtube_watch_url(video_id: &str) -> String {
    format!("https://www.youtube.com/watch?v={video_id}")
}

/// Build a strictly filtered YouTube trailer search URL that excludes Sacnilk/box-office/review clips.
pub fn build_youtube_search_url(title: &str, release_year: Option<&str>) -> String {
    let clean_title = collapse_ws(title);
    let valid_year = release_year
        .map(str::trim)
        .filter(|y| y.len() == 4 && y.chars().all(|c| c.is_ascii_digit()));
    let query = match valid_year {
        Some(yr) => {
            format!("{clean_title} {yr} official trailer -sacnilk -collection -boxoffice -review -reaction -shorts")
        }
        None => {
            format!(
                "{clean_title} official trailer -sacnilk -collection -boxoffice -review -reaction -shorts"
            )
        }
    };
    let encoded: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
    format!("https://www.youtube.com/results?search_query={encoded}")
}

/// Humanize a Sacnilk URL slug such as `"Aadu_3_2026"` -> `"Aadu 3"`.
pub fn humanize_movie_slug(raw_slug: &str) -> String {
    static TRAILING_YR: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"_(?:20\d{2}|19\d{2})$").unwrap());
    let cleaned = TRAILING_YR.replace(raw_slug, "");
    collapse_ws(&cleaned.replace('_', " "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_crores_and_lakhs_cleanly() {
        assert_eq!(parse_inr_to_crores("₹ 12.45 Cr"), Some(12.45));
        assert_eq!(parse_inr_to_crores("₹1,149.30 Cr"), Some(1149.3));
        assert_eq!(parse_inr_to_crores("45.2 Lakhs"), Some(0.452));
        assert_eq!(parse_inr_to_crores("₹45 L"), Some(0.45));
        assert_eq!(parse_inr_to_crores("1.20 Crore"), Some(1.2));
        assert_eq!(parse_inr_to_crores("1803.1*"), Some(1803.1));
        assert_eq!(parse_inr_to_crores("242 (4-day)"), Some(242.0));
        assert_eq!(parse_inr_to_crores("50,00,000"), Some(0.5));
        assert_eq!(parse_inr_to_crores("$500M"), None);
        assert_eq!(parse_inr_to_crores("TBA"), None);
        assert_eq!(parse_inr_to_crores("-"), None);
    }

    #[test]
    fn parses_percentages_and_verdicts() {
        assert_eq!(parse_percentage("down ▼ 12.4%"), Some(-12.4));
        assert_eq!(parse_percentage("up ▲ 45.3%"), Some(45.3));
        assert_eq!(parse_occupancy("34.5%"), Some(34.5));
        assert_eq!(parse_occupancy("145%"), None);
        assert_eq!(
            normalize_verdict(Some("ALL-TIME BLOCKBUSTER!")),
            Some("All Time Blockbuster".to_string())
        );
        assert_eq!(
            normalize_verdict(Some("Super-Hit")),
            Some("Super Hit".to_string())
        );
        assert_eq!(normalize_verdict(Some("TBA")), None);
    }

    #[test]
    fn parses_flexible_dates() {
        assert_eq!(
            parse_date_flexible("Fri, 18 Dec 2026", None),
            Some("2026-12-18".to_string())
        );
        assert_eq!(
            parse_date_flexible("Dec 04, 2026", None),
            Some("2026-12-04".to_string())
        );
        assert_eq!(
            parse_date_flexible("Day 3 · 20 Nov", Some(2026)),
            Some("2026-11-20".to_string())
        );
    }

    #[test]
    fn generates_canonical_slugs_with_roman_numerals() {
        assert_eq!(
            canonical_slug("Drishyam Part III (Malayalam)", None, true),
            "drishyam-3"
        );
        assert_eq!(
            canonical_slug("Aadu 3: One Last Ride", None, true),
            "aadu-3"
        );
        assert_eq!(
            canonical_slug("Vikram & Vedha", Some("Tamil"), false),
            "vikram-and-vedha-tamil"
        );
    }

    #[test]
    fn formats_utc_to_ist_accurately() {
        assert_eq!(
            format_utc_to_ist("2026-12-18T18:00:00Z"),
            Some("18 Dec 2026, 11:30 PM IST".to_string())
        );
        assert_eq!(
            format_utc_to_ist("2026-12-18T20:15:00Z"),
            Some("19 Dec 2026, 01:45 AM IST".to_string())
        );
        assert_eq!(format_utc_to_ist("invalid-date"), None);
    }

    #[test]
    fn extracts_youtube_ids_and_builds_trailer_urls() {
        assert_eq!(
            extract_youtube_video_id("dQw4w9WgXcQ"),
            Some("dQw4w9WgXcQ".to_string())
        );
        assert_eq!(
            extract_youtube_video_id("https://www.youtube.com/watch?v=AbCdEfGhI12&t=15s"),
            Some("AbCdEfGhI12".to_string())
        );
        assert_eq!(
            extract_youtube_video_id("https://youtu.be/XyZ98765432?si=abc"),
            Some("XyZ98765432".to_string())
        );
        assert_eq!(
            extract_youtube_video_id("https://www.youtube-nocookie.com/embed/1234567890a"),
            Some("1234567890a".to_string())
        );
        assert_eq!(
            extract_youtube_video_id("https://www.youtube.com/results?search_query=test"),
            None
        );
        assert_eq!(
            extract_youtube_video_id("https://www.youtube.com/shorts/1234567890a"),
            None
        );
        assert_eq!(
            extract_youtube_video_id("https://www.youtube.com/@sacnilk"),
            None
        );
        assert_eq!(
            build_youtube_search_url("Aadu 3", Some("2026")),
            "https://www.youtube.com/results?search_query=Aadu+3+2026+official+trailer+-sacnilk+-collection+-boxoffice+-review+-reaction+-shorts"
        );
        assert_eq!(
            build_youtube_search_url("Kalki 2898 AD", None),
            "https://www.youtube.com/results?search_query=Kalki+2898+AD+official+trailer+-sacnilk+-collection+-boxoffice+-review+-reaction+-shorts"
        );
        assert!(is_blocked_trailer_text(
            "Sacnilk Box Office Collection Day 2"
        ));
        assert!(is_blocked_trailer_text("Fan Edit #shorts"));
        assert!(is_blocked_trailer_text("@sacnilk update"));
        assert!(!is_blocked_trailer_text("Official Theatrical Trailer"));
    }
}
