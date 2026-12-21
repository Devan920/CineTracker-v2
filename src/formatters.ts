import type { DailyCollectionEntry, MovieRecord, TrailerInfo } from "./types";

export const PRIMARY_LANGUAGE_CHIPS = [
  { id: "All", label: "All" },
  { id: "Malayalam", label: "Malayalam" },
  { id: "Tamil", label: "Tamil" },
  { id: "Pan-India", label: "Pan-India" },
] as const;

export const EXTRA_LANGUAGE_CHIPS = [
  { id: "Hindi", label: "Hindi" },
  { id: "Telugu", label: "Telugu" },
  { id: "Kannada", label: "Kannada" },
  { id: "English", label: "English" },
] as const;

export const LANGUAGE_CHIPS = [...PRIMARY_LANGUAGE_CHIPS, ...EXTRA_LANGUAGE_CHIPS] as const;

export const TRACKED_LANGUAGES = [
  "Pan-India",
  "Malayalam",
  "Tamil",
  "Hindi",
  "Telugu",
  "Kannada",
] as const;

export const REFRESH_INTERVAL_OPTIONS = [
  { label: "Off", minutes: 0 },
  { label: "30m", minutes: 30 },
  { label: "45m", minutes: 45 },
  { label: "60m", minutes: 60 },
] as const;

export type SortOptionId = "latest" | "worldwide" | "india_net" | "latest_day" | "occupancy";

export const SORT_OPTIONS: readonly { id: SortOptionId; label: string }[] = [
  { id: "latest", label: "Latest" },
  { id: "worldwide", label: "Worldwide" },
  { id: "india_net", label: "India Net" },
  { id: "latest_day", label: "Latest Day" },
  { id: "occupancy", label: "Occupancy" },
] as const;

export function isFiniteNumber(value: unknown): value is number {
  return typeof value === "number" && Number.isFinite(value);
}

/**
 * Safely parses `YYYY-MM-DD` (UTC midnight) and full ISO-8601 timestamps into epoch ms.
 * Returns `0` for null, undefined, or malformed strings (never `NaN`).
 */
export function parseDateMs(raw: string | null | undefined): number {
  if (typeof raw !== "string") return 0;
  const trimmed = raw.trim();
  if (!trimmed) return 0;
  const normalized = /^\d{4}-\d{2}-\d{2}$/.test(trimmed) ? `${trimmed}T00:00:00Z` : trimmed;
  const ms = Date.parse(normalized);
  return Number.isFinite(ms) ? ms : 0;
}

export function formatShowsCount(value: number | null | undefined): string {
  if (!isFiniteNumber(value) || value < 0) return "—";
  return Math.round(value).toLocaleString("en-IN");
}

export function normalizeTitleKey(title: string | null | undefined): string {
  if (typeof title !== "string") return "";
  return title
    .toLowerCase()
    .replace(/[^a-z0-9\s]/g, " ")
    .replace(/\s+/g, " ")
    .trim();
}

/**
 * Returns true for currently playing / recently synced releases so the Home feed
 * prioritizes live theatrical titles instead of stale archive rows.
 */
export function isActiveRelease(movie: MovieRecord, newestScrapedMs: number): boolean {
  const scrapedMs = parseDateMs(movie?.last_scraped_at ?? movie?.last_updated);
  const releaseMs = parseDateMs(movie?.release_date);
  const refMs = newestScrapedMs > 0 ? newestScrapedMs : Date.now();
  const fiveDaysMs = 5 * 24 * 60 * 60 * 1000;
  const sixtyDaysMs = 60 * 24 * 60 * 60 * 1000;
  if (scrapedMs > 0 && refMs - scrapedMs <= fiveDaysMs) return true;
  if (releaseMs > 0 && refMs - releaseMs <= sixtyDaysMs) return true;
  return false;
}

export function fullLanguageLabel(lang: string | null | undefined): string {
  const cleaned = (lang ?? "").trim();
  if (!cleaned) return "Unknown";
  switch (cleaned.toLowerCase()) {
    case "malayalam":
    case "ml":
      return "Malayalam";
    case "tamil":
    case "ta":
      return "Tamil";
    case "hindi":
    case "hi":
      return "Hindi";
    case "telugu":
    case "te":
      return "Telugu";
    case "kannada":
    case "kn":
      return "Kannada";
    case "pan-india":
    case "pan india":
      return "Pan-India";
    case "english":
    case "en":
      return "English";
    default:
      return cleaned;
  }
}

export function compactLanguageTag(lang: string | null | undefined): string {
  switch (fullLanguageLabel(lang).toLowerCase()) {
    case "malayalam":
      return "ML";
    case "tamil":
      return "TA";
    case "hindi":
      return "HI";
    case "telugu":
      return "TE";
    case "kannada":
      return "KN";
    case "english":
      return "EN";
    case "pan-india":
      return "Pan-India";
    default:
      return fullLanguageLabel(lang);
  }
}

export function formatCrores(
  value: number | null | undefined,
  options: { compact?: boolean; includeSymbol?: boolean } = {}
): string {
  if (!isFiniteNumber(value) || value < 0) {
    return "—";
  }
  const { compact = false, includeSymbol = true } = options;
  const prefix = includeSymbol ? "₹" : "";
  // Switch to Cr at 0.995 so values like 0.9999 render as "₹1.00 Cr" instead of "₹100.0 L".
  if (compact && value > 0 && value < 0.995) {
    return `${prefix}${(value * 100).toFixed(1)} L`;
  }
  const formatted = new Intl.NumberFormat("en-IN", {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  }).format(value);
  return `${prefix}${formatted} Cr`;
}

export function formatBytesMb(bytes: number | null | undefined): string {
  if (!bytes || !Number.isFinite(bytes) || bytes < 0) return "—";
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function formatRelativeTime(iso: string | null | undefined): string {
  const ms = parseDateMs(iso);
  if (ms <= 0) return iso ? "Unknown" : "Never";
  const diffSec = Math.max(0, Math.floor((Date.now() - ms) / 1000));
  if (diffSec < 15) return "just now";
  if (diffSec < 60) return `${diffSec}s ago`;
  const diffMin = Math.floor(diffSec / 60);
  if (diffMin < 60) return `${diffMin}m ago`;
  const diffHr = Math.floor(diffMin / 60);
  if (diffHr < 24) return `${diffHr}h ago`;
  return `${Math.floor(diffHr / 24)}d ago`;
}

export function formatUpdatedPill(iso: string | null | undefined, refreshing: boolean): string {
  if (refreshing) return "Updating…";
  if (!iso) return "Awaiting sync";
  const rel = formatRelativeTime(iso);
  if (rel === "Unknown" || rel === "Never") return "Awaiting sync";
  return `Updated ${rel}`;
}

export function dedupeAndSortBreakdown(
  entries: DailyCollectionEntry[] | null | undefined
): DailyCollectionEntry[] {
  if (!Array.isArray(entries) || entries.length === 0) return [];
  const byDay = new Map<number, DailyCollectionEntry>();

  for (const entry of entries) {
    if (!entry || typeof entry !== "object") continue;
    if (!isFiniteNumber(entry.day) || entry.day < 0) continue;
    const net = isFiniteNumber(entry.india_net_cr) ? Math.max(0, entry.india_net_cr) : 0;
    const normalized: DailyCollectionEntry = {
      day: entry.day,
      date: typeof entry.date === "string" && entry.date.trim() ? entry.date.trim() : null,
      india_net_cr: net,
      change_pct: isFiniteNumber(entry.change_pct) ? entry.change_pct : null,
      shows: isFiniteNumber(entry.shows) && entry.shows >= 0 ? entry.shows : null,
      occupancy_pct:
        isFiniteNumber(entry.occupancy_pct) &&
        entry.occupancy_pct >= 0 &&
        entry.occupancy_pct <= 100
          ? entry.occupancy_pct
          : null,
    };

    const existing = byDay.get(normalized.day);
    if (!existing) {
      byDay.set(normalized.day, normalized);
      continue;
    }

    const prefersNew =
      normalized.india_net_cr > existing.india_net_cr ||
      (normalized.india_net_cr === existing.india_net_cr &&
        ((normalized.occupancy_pct !== null && existing.occupancy_pct === null) ||
          (normalized.date !== null && existing.date === null)));
    if (prefersNew) {
      byDay.set(normalized.day, {
        day: normalized.day,
        date: normalized.date ?? existing.date,
        india_net_cr: normalized.india_net_cr,
        change_pct: normalized.change_pct ?? existing.change_pct,
        shows: normalized.shows ?? existing.shows,
        occupancy_pct: normalized.occupancy_pct ?? existing.occupancy_pct,
      });
    }
  }

  return Array.from(byDay.values()).sort((a, b) => a.day - b.day);
}

export function getLatestDayEntry(movie: MovieRecord): DailyCollectionEntry | null {
  const sorted = dedupeAndSortBreakdown(movie.daily_breakdown);
  return sorted.length > 0 ? sorted[sorted.length - 1] : null;
}

export function getMovieRunDay(movie: MovieRecord, latestDay?: DailyCollectionEntry | null): number {
  const safeDayCount = isFiniteNumber(movie?.day_count) && movie.day_count > 0 ? movie.day_count : 0;
  const entryDay = isFiniteNumber(latestDay?.day) && latestDay.day > 0 ? latestDay.day : 0;
  return Math.max(safeDayCount, entryDay);
}

export function getMovieOccupancy(movie: MovieRecord, latestDay?: DailyCollectionEntry | null): number | null {
  const candidate = movie?.latest_occupancy_pct ?? latestDay?.occupancy_pct ?? null;
  if (!isFiniteNumber(candidate) || candidate < 0 || candidate > 100) {
    return null;
  }
  return candidate;
}

export function getVerdictBadge(verdict: string | null | undefined): {
  label: string;
  className: string;
} {
  const raw = (verdict ?? "").trim();
  const norm = raw.toLowerCase();

  // Blockbuster / Super Hit -> Emerald (#10B981) subtle tinted pill
  if (norm.includes("all time blockbuster") || norm.includes("all-time blockbuster")) {
    return {
      label: raw || "All Time Blockbuster",
      className: "border border-[#10B981]/35 bg-[#10B981]/[0.14] text-emerald-300",
    };
  }
  if (norm.includes("blockbuster")) {
    return {
      label: raw || "Blockbuster",
      className: "border border-[#10B981]/30 bg-[#10B981]/[0.12] text-emerald-300",
    };
  }
  if (norm.includes("super hit") || norm.includes("super-hit")) {
    return {
      label: raw || "Super Hit",
      className: "border border-[#10B981]/30 bg-[#10B981]/[0.12] text-emerald-300",
    };
  }
  // Hit / Semi-Hit / Plus / Average -> Amber (#F59E0B) subtle tinted pill
  if (norm.includes("semi-hit") || norm.includes("semi hit")) {
    return {
      label: raw || "Semi-Hit",
      className: "border border-[#F59E0B]/30 bg-[#F59E0B]/[0.12] text-amber-300",
    };
  }
  if (norm.includes("hit")) {
    return {
      label: raw || "Hit",
      className: "border border-[#F59E0B]/30 bg-[#F59E0B]/[0.12] text-amber-300",
    };
  }
  if (norm.includes("plus")) {
    return {
      label: raw || "Plus",
      className: "border border-[#F59E0B]/25 bg-[#F59E0B]/[0.10] text-amber-300",
    };
  }
  if (norm.includes("below average") || norm.includes("below-average")) {
    return {
      label: raw || "Below Average",
      className: "border border-rose-500/25 bg-rose-500/[0.11] text-rose-300",
    };
  }
  if (norm.includes("average")) {
    return {
      label: raw || "Average",
      className: "border border-[#F59E0B]/25 bg-[#F59E0B]/[0.10] text-amber-200",
    };
  }
  if (norm.includes("disaster")) {
    return {
      label: raw || "Disaster",
      className: "border border-rose-500/35 bg-rose-500/[0.14] text-rose-300",
    };
  }
  if (norm.includes("flop")) {
    return {
      label: raw || "Flop",
      className: "border border-rose-500/30 bg-rose-500/[0.12] text-rose-300",
    };
  }
  return {
    label: raw || "In Theatres",
    className: "border border-white/[0.10] bg-white/[0.06] text-zinc-300",
  };
}

export function getInitials(title: string | null | undefined): string {
  if (typeof title !== "string") return "CT";
  const words = title.trim().split(/\s+/).filter(Boolean);
  if (!words.length) return "CT";
  if (words.length === 1) return words[0].slice(0, 2).toUpperCase();
  return `${words[0][0]}${words[1][0]}`.toUpperCase();
}

const BARE_YT_ID_RE = /^[A-Za-z0-9_-]{11}$/;
const YT_URL_ID_RE =
  /(?:youtu\.be\/|youtube(?:-nocookie)?\.com\/(?:watch\?.*?v=|embed\/|live\/))([A-Za-z0-9_-]{11})/i;

export function isValidYoutubeId(raw: unknown): raw is string {
  return typeof raw === "string" && BARE_YT_ID_RE.test(raw.trim());
}

const BLOCKED_TRAILER_RE =
  /\b(?:sacnilk|box\s*office|boxoffice|collection|review|reaction|breakdown|explained|prediction|roast|spoof|parody|fan[\s\-]*made|fan[\s\-]*edit|status\s*edit|whatsapp\s*status|jukebox|shorts)\b|@sacnilk|\/shorts\/|#shorts/i;

/** Strictly permits only valid `https://` URLs for posters, trailers, and external links. */
export function sanitizeHttpsUrl(raw: string | null | undefined): string | null {
  const trimmed = (raw ?? "").trim();
  if (!trimmed) return null;
  try {
    const parsed = new URL(trimmed);
    return parsed.protocol === "https:" ? parsed.toString() : null;
  } catch {
    return null;
  }
}

export function isBlockedTrailerText(text: string | null | undefined): boolean {
  const val = (text ?? "").trim();
  if (!val) return false;
  return BLOCKED_TRAILER_RE.test(val);
}

export function extractYoutubeVideoId(raw: string | null | undefined): string | null {
  if (typeof raw !== "string") return null;
  const trimmed = raw.trim();
  if (!trimmed || isBlockedTrailerText(trimmed)) return null;
  if (BARE_YT_ID_RE.test(trimmed)) return trimmed;
  const match = YT_URL_ID_RE.exec(trimmed);
  return match && BARE_YT_ID_RE.test(match[1]) ? match[1] : null;
}

export function extractReleaseYear(releaseDate: string | null | undefined): string | null {
  if (typeof releaseDate !== "string") return null;
  const match = /\b(19|20)\d{2}\b/.exec(releaseDate.trim());
  return match ? match[0] : null;
}

export function buildTrailerSearchUrl(
  title: string | null | undefined,
  releaseDate?: string | null
): string {
  const cleanTitle = typeof title === "string" ? title.trim().replace(/\s+/g, " ") : "";
  if (!cleanTitle) {
    return "https://www.youtube.com/results?search_query=official+movie+trailer+-sacnilk+-shorts";
  }
  const year = extractReleaseYear(releaseDate);
  const query = year
    ? `${cleanTitle} ${year} official trailer -sacnilk -collection -boxoffice -review -reaction -shorts`
    : `${cleanTitle} official trailer -sacnilk -collection -boxoffice -review -reaction -shorts`;
  return `https://www.youtube.com/results?search_query=${encodeURIComponent(query).replace(/%20/g, "+")}`;
}

export function resolveTrailer(movie: MovieRecord): TrailerInfo {
  const safeStoredUrl =
    typeof movie?.trailer_url === "string" && !isBlockedTrailerText(movie.trailer_url)
      ? sanitizeHttpsUrl(movie.trailer_url)
      : null;

  const candidateId =
    extractYoutubeVideoId(movie?.trailer_youtube_id) ?? extractYoutubeVideoId(safeStoredUrl);
  const youtubeId = isValidYoutubeId(candidateId) ? candidateId.trim() : null;
  const searchUrl = buildTrailerSearchUrl(movie?.title, movie?.release_date);

  if (youtubeId) {
    return {
      youtube_id: youtubeId,
      watch_url: `https://www.youtube.com/watch?v=${youtubeId}`,
      embed_url: `https://www.youtube-nocookie.com/embed/${youtubeId}?rel=0&modestbranding=1&playsinline=1`,
      thumbnail_url: `https://i.ytimg.com/vi/${youtubeId}/hqdefault.jpg`,
      search_url: searchUrl,
      is_direct: true,
    };
  }

  const safeYoutubeWatch =
    safeStoredUrl &&
    (safeStoredUrl.includes("youtube.com/watch") || safeStoredUrl.includes("youtu.be/"))
      ? safeStoredUrl
      : null;

  return {
    youtube_id: null,
    watch_url: safeYoutubeWatch,
    embed_url: null,
    thumbnail_url: null,
    search_url: searchUrl,
    is_direct: false,
  };
}
