"""Dedicated Sacnilk OTT movie releases scraper (`public.ott_releases`)."""

from __future__ import annotations

import html as htmllib
import json
import re
import time
from datetime import datetime, timezone
from typing import Any

import httpx

from utils.logger import get_logger

logger = get_logger("scrapers.sacnilk_ott")

SACNILK_BASE_URL = "https://www.sacnilk.com"
OTT_URLS = (
    f"{SACNILK_BASE_URL}/ott-movie-releases?type=upcoming",
    f"{SACNILK_BASE_URL}/ott-movie-releases",
)
_USER_AGENT = (
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) "
    "AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36"
)

_CARD_RE = re.compile(
    r'<a\b[^>]*href="(/movie/[^"]+)"[^>]*data-platforms="([^"]*)"[^>]*data-languages="([^"]*)"[^>]*>(.*?)</a>',
    re.DOTALL | re.IGNORECASE,
)
_IMG_RE = re.compile(r'<img\b[^>]*>', re.IGNORECASE)
_SRC_RE = re.compile(r'(?:src|data-src)="([^"]+)"', re.IGNORECASE)
_ALT_RE = re.compile(r'alt="([^"]*)"', re.IGNORECASE)
_DATE_RE = re.compile(
    r"\b((?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Sept|Oct|Nov|Dec)[a-z]*\s+\d{1,2},\s+\d{4}|\d{4}-\d{2}-\d{2})\b",
    re.IGNORECASE,
)
_LD_JSON_RE = re.compile(
    r'<script[^>]*type="application/ld\+json"[^>]*>(.*?)</script>',
    re.DOTALL | re.IGNORECASE,
)
_SKIP_GENRES = {
    "entertainment",
    "bollywood",
    "hollywood",
    "tollywood",
    "kollywood",
    "mollywood",
    "sandalwood",
}
_GENRE_ID_MAP = {
    28: "Action",
    12: "Adventure",
    16: "Animation",
    35: "Comedy",
    80: "Crime",
    99: "Documentary",
    18: "Drama",
    10751: "Family",
    14: "Fantasy",
    36: "History",
    27: "Horror",
    10402: "Music",
    9648: "Mystery",
    10749: "Romance",
    878: "Sci-Fi",
    53: "Thriller",
    10752: "War",
}


def normalize_platform_label(raw: str) -> str:
    parts: list[str] = []
    for piece in (raw or "").split(","):
        cleaned = piece.strip()
        if not cleaned:
            continue
        low = cleaned.lower()
        if low in {"amazon prime video", "prime video"}:
            parts.append("Prime Video")
        elif low in {"disney plus hotstar", "disney+ hotstar", "hotstar", "jiohotstar"}:
            parts.append("JioHotstar")
        elif low in {"jio cinema", "jiocinema"}:
            parts.append("JioCinema")
        elif low in {"sonyliv", "sony liv"}:
            parts.append("SonyLIV")
        elif low == "zee5":
            parts.append("ZEE5")
        elif low == "aha":
            parts.append("Aha")
        elif low == "netflix":
            parts.append("Netflix")
        elif low == "manoramamax":
            parts.append("ManoramaMAX")
        elif low in {"sun nxt", "sunnxt"}:
            parts.append("Sun NXT")
        elif low in {"kableone", "kable one"}:
            parts.append("KableOne")
        else:
            parts.append(cleaned.title())
    return ", ".join(parts) if parts else "OTT"


def summarize_language(raw: str) -> str | None:
    langs = [p.strip() for p in (raw or "").split(",") if p.strip()]
    if not langs:
        return None
    if len(langs) >= 4:
        return "Pan-India"
    return langs[0]


def _parse_iso_date(raw: str | None) -> str | None:
    if not raw:
        return None
    cleaned = re.sub(r"\bSept\b", "Sep", raw.strip(), flags=re.IGNORECASE)
    for fmt in ("%Y-%m-%d", "%b %d, %Y", "%B %d, %Y", "%d %b %Y", "%d %B %Y"):
        try:
            return datetime.strptime(cleaned, fmt).strftime("%Y-%m-%d")
        except ValueError:
            continue
    return None


def _canonical_slug(title: str, language: str | None) -> str:
    base = re.sub(r"[^a-z0-9\s]", " ", title.lower()).strip()
    base = re.sub(r"\s+", "-", base)
    base = re.sub(r"-{2,}", "-", base).strip("-") or "ott-release"
    if language:
        lang_slug = re.sub(r"[^a-z0-9]+", "-", language.lower()).strip("-")
        if lang_slug and not base.endswith(f"-{lang_slug}"):
            base = f"{base}-{lang_slug}"
    return base


def _extract_ld_map(html_text: str) -> dict[str, tuple[str | None, str | None]]:
    out: dict[str, tuple[str | None, str | None]] = {}

    def _visit(node: Any) -> None:
        if not isinstance(node, dict) or str(node.get("@type") or "").lower() != "movie":
            return
        date_pub = _parse_iso_date(str(node.get("datePublished") or ""))
        genre: str | None = None
        genres = node.get("genre")
        if isinstance(genres, list):
            for g in genres:
                gs = str(g or "").strip()
                low = gs.lower()
                if gs and low not in _SKIP_GENRES and not low.endswith("cinema"):
                    genre = gs
                    break
        url = str(node.get("url") or "").strip().lower()
        name = str(node.get("name") or "").strip().lower()
        if url:
            out[url] = (date_pub, genre)
        if name:
            out[name] = (date_pub, genre)

    for raw_json in _LD_JSON_RE.findall(html_text):
        try:
            parsed = json.loads(raw_json)
        except Exception:
            continue
        if isinstance(parsed, dict) and isinstance(parsed.get("@graph"), list):
            for item in parsed["@graph"]:
                _visit(item)
        elif isinstance(parsed, list):
            for item in parsed:
                _visit(item)
        else:
            _visit(parsed)
    return out


def parse_ott_releases_html(html_text: str, now_iso: str | None = None) -> list[dict[str, Any]]:
    """Parse Sacnilk `/ott-movie-releases` cards into `public.ott_releases` dicts."""
    if not html_text:
        return []
    stamp = now_iso or datetime.now(timezone.utc).isoformat()
    ld_map = _extract_ld_map(html_text)
    seen: set[str] = set()
    items: list[dict[str, Any]] = []

    for href, plat_raw, lang_raw, inner in _CARD_RE.findall(html_text):
        img_m = _IMG_RE.search(inner)
        img_tag = img_m.group(0) if img_m else ""
        alt_m = _ALT_RE.search(img_tag)
        src_m = _SRC_RE.search(img_tag)

        title = htmllib.unescape(alt_m.group(1)).strip() if alt_m else ""
        if not title:
            slug_part = href.rstrip("/").rsplit("/", 1)[-1]
            slug_part = re.sub(r"_(?:20\d{2}|19\d{2})$", "", slug_part)
            title = re.sub(r"\s+", " ", slug_part.replace("_", " ")).strip()
        if not title:
            continue

        poster_url: str | None = None
        if src_m:
            cand = htmllib.unescape(src_m.group(1)).strip()
            if cand.startswith("https://") and "placeholder" not in cand.lower():
                poster_url = cand

        full_url = f"{SACNILK_BASE_URL}{href}".lower() if href.startswith("/") else href.lower()
        ld_date, ld_genre = ld_map.get(full_url) or ld_map.get(title.lower()) or (None, None)

        text_plain = re.sub(r"<[^>]+>", " ", inner)
        text_plain = re.sub(r"\s+", " ", htmllib.unescape(text_plain))
        date_m = _DATE_RE.search(text_plain)
        expected_date = _parse_iso_date(date_m.group(1)) if date_m else None
        if not expected_date:
            expected_date = ld_date

        language = summarize_language(lang_raw)
        slug = _canonical_slug(title, language)
        if slug in seen:
            continue
        seen.add(slug)

        items.append(
            {
                "slug": slug,
                "title": title,
                "platform": normalize_platform_label(plat_raw),
                "expected_release_date": expected_date,
                "language": language,
                "genre": ld_genre,
                "poster_url": poster_url,
                "tmdb_id": None,
                "trailer_url": None,
                "trailer_youtube_id": None,
                "last_updated": stamp,
                "updated_at": stamp,
            }
        )
    return items


def _fetch_with_retries(client: httpx.Client, url: str) -> str | None:
    for attempt in range(3):
        try:
            resp = client.get(url)
            if resp.status_code == 200:
                return resp.text
            if resp.status_code == 429 or resp.status_code >= 500:
                retry_after = resp.headers.get("Retry-After", "").strip()
                delay = (
                    min(15.0, max(1.0, float(retry_after)))
                    if retry_after.isdigit()
                    else min(12.0, 1.8 * (2**attempt))
                )
                logger.warning("Sacnilk OTT HTTP %d on %s — retrying in %.1fs", resp.status_code, url, delay)
                time.sleep(delay)
                continue
            logger.warning("Sacnilk OTT non-retryable HTTP %d on %s", resp.status_code, url)
            return None
        except Exception as exc:
            if attempt < 2:
                time.sleep(1.5 * (2**attempt))
                continue
            logger.warning("Sacnilk OTT fetch error on %s: %s", url, exc)
    return None


def scrape_sacnilk_ott_releases(
    *,
    tmdb_client: Any | None = None,
    timeout_sec: float = 15.0,
) -> list[dict[str, Any]]:
    """Scrape live upcoming + recent Indian OTT releases from Sacnilk and enrich via TMDB."""
    now_iso = datetime.now(timezone.utc).isoformat()
    by_slug: dict[str, dict[str, Any]] = {}

    with httpx.Client(
        timeout=timeout_sec,
        follow_redirects=True,
        headers={
            "User-Agent": _USER_AGENT,
            "Accept": "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
            "Accept-Language": "en-IN,en-US;q=0.9,en;q=0.8",
            "Referer": f"{SACNILK_BASE_URL}/",
        },
    ) as client:
        for url in OTT_URLS:
            html_text = _fetch_with_retries(client, url)
            if not html_text:
                continue
            for item in parse_ott_releases_html(html_text, now_iso=now_iso):
                by_slug.setdefault(item["slug"], item)

    items = list(by_slug.values())

    if tmdb_client is not None and items and getattr(tmdb_client, "settings", None) and tmdb_client.settings.has_valid_tmdb_key():
        for item in items:
            try:
                year = None
                date_str = item.get("expected_release_date") or ""
                if len(date_str) >= 4 and date_str[:4].isdigit():
                    year = int(date_str[:4])
                meta, _, _ = tmdb_client.lookup(
                    item["title"],
                    release_year=year,
                    language=None if item.get("language") == "Pan-India" else item.get("language"),
                )
                if meta:
                    item["tmdb_id"] = meta.tmdb_id
                    if not item.get("poster_url") and meta.poster_url:
                        item["poster_url"] = meta.poster_url
                    if meta.trailer_youtube_id:
                        item["trailer_youtube_id"] = meta.trailer_youtube_id
                        item["trailer_url"] = f"https://www.youtube.com/watch?v={meta.trailer_youtube_id}"
            except Exception as exc:
                logger.debug("TMDB OTT enrichment skipped for '%s': %s", item.get("title"), exc)

    items.sort(
        key=lambda x: (
            x.get("expected_release_date") or "",
            x.get("last_updated") or "",
            x.get("title") or "",
        ),
        reverse=True,
    )
    return items
