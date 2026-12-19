import type { DailyCollectionEntry, MovieRecord } from "./types";

export const LANGUAGE_CHIPS = [
  { id: "All", label: "All" },
  { id: "Malayalam", label: "Malayalam" },
  { id: "Tamil", label: "Tamil" },
  { id: "Pan-India", label: "Pan-India" },
  { id: "Hindi", label: "Hindi" },
  { id: "Telugu", label: "Telugu" },
  { id: "Kannada", label: "Kannada" },
] as const;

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

export type SortOptionId = "worldwide" | "india_net" | "latest_day" | "occupancy";

export const SORT_OPTIONS: readonly { id: SortOptionId; label: string }[] = [
  { id: "worldwide", label: "Worldwide" },
  { id: "india_net", label: "India Net" },
  { id: "latest_day", label: "Latest Day" },
  { id: "occupancy", label: "Occupancy" },
] as const;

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
      return "English";
    default:
      return cleaned;
  }
}

export function getLanguageBadgeClass(lang: string | null | undefined): string {
  switch (fullLanguageLabel(lang).toLowerCase()) {
    case "malayalam":
      return "border-teal-500/35 bg-teal-500/12 text-teal-200";
    case "tamil":
      return "border-orange-500/35 bg-orange-500/12 text-orange-200";
    case "pan-india":
      return "border-violet-500/35 bg-violet-500/12 text-violet-200";
    case "hindi":
      return "border-sky-500/35 bg-sky-500/12 text-sky-200";
    case "telugu":
      return "border-fuchsia-500/35 bg-fuchsia-500/12 text-fuchsia-200";
    case "kannada":
      return "border-lime-500/35 bg-lime-500/12 text-lime-200";
    default:
      return "border-white/15 bg-white/[0.06] text-zinc-200";
  }
}

export function formatCrores(
  value: number | null | undefined,
  options: { compact?: boolean; includeSymbol?: boolean } = {}
): string {
  if (value === null || value === undefined || !Number.isFinite(value) || value < 0) {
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
  if (!iso) return "Never";
  const dt = new Date(iso);
  if (Number.isNaN(dt.getTime())) return "Unknown";
  const diffSec = Math.max(0, Math.floor((Date.now() - dt.getTime()) / 1000));
  if (diffSec < 15) return "just now";
  if (diffSec < 60) return `${diffSec}s ago`;
  const diffMin = Math.floor(diffSec / 60);
  if (diffMin < 60) return `${diffMin}m ago`;
  const diffHr = Math.floor(diffMin / 60);
  if (diffHr < 24) return `${diffHr}h ago`;
  return `${Math.floor(diffHr / 24)}d ago`;
}

export function dedupeAndSortBreakdown(
  entries: DailyCollectionEntry[] | null | undefined
): DailyCollectionEntry[] {
  if (!Array.isArray(entries) || entries.length === 0) return [];
  const byDay = new Map<number, DailyCollectionEntry>();

  for (const entry of entries) {
    if (!entry || !Number.isFinite(entry.day) || entry.day < 0) continue;
    const net = Number.isFinite(entry.india_net_cr) ? Math.max(0, entry.india_net_cr) : 0;
    const normalized: DailyCollectionEntry = {
      day: entry.day,
      date: entry.date ?? null,
      india_net_cr: net,
      change_pct:
        entry.change_pct !== null && entry.change_pct !== undefined && Number.isFinite(entry.change_pct)
          ? entry.change_pct
          : null,
      shows:
        entry.shows !== null && entry.shows !== undefined && Number.isFinite(entry.shows)
          ? entry.shows
          : null,
      occupancy_pct:
        entry.occupancy_pct !== null &&
        entry.occupancy_pct !== undefined &&
        Number.isFinite(entry.occupancy_pct) &&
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
  const safeDayCount = Number.isFinite(movie.day_count) && movie.day_count > 0 ? movie.day_count : 0;
  const entryDay = latestDay?.day && latestDay.day > 0 ? latestDay.day : 0;
  return Math.max(safeDayCount, entryDay);
}

export function getMovieOccupancy(movie: MovieRecord, latestDay?: DailyCollectionEntry | null): number | null {
  const candidate = movie.latest_occupancy_pct ?? latestDay?.occupancy_pct ?? null;
  if (candidate === null || !Number.isFinite(candidate) || candidate < 0 || candidate > 100) {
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

  if (norm.includes("all time blockbuster") || norm.includes("all-time blockbuster")) {
    return {
      label: raw || "All Time Blockbuster",
      className: "border border-amber-400/55 bg-amber-500/20 text-amber-200",
    };
  }
  if (norm.includes("blockbuster")) {
    return {
      label: raw || "Blockbuster",
      className: "border border-amber-500/45 bg-amber-500/15 text-amber-300",
    };
  }
  if (norm.includes("super hit") || norm.includes("super-hit")) {
    return {
      label: raw || "Super Hit",
      className: "border border-emerald-400/45 bg-emerald-500/20 text-emerald-200",
    };
  }
  if (norm.includes("semi-hit") || norm.includes("semi hit")) {
    return {
      label: raw || "Semi-Hit",
      className: "border border-emerald-500/35 bg-emerald-500/12 text-emerald-300",
    };
  }
  if (norm.includes("hit")) {
    return {
      label: raw || "Hit",
      className: "border border-emerald-500/35 bg-emerald-500/15 text-emerald-300",
    };
  }
  if (norm.includes("plus")) {
    return {
      label: raw || "Plus",
      className: "border border-teal-500/35 bg-teal-500/15 text-teal-200",
    };
  }
  if (norm.includes("below average") || norm.includes("below-average")) {
    return {
      label: raw || "Below Average",
      className: "border border-orange-500/35 bg-orange-500/15 text-orange-200",
    };
  }
  if (norm.includes("average")) {
    return {
      label: raw || "Average",
      className: "border border-sky-500/35 bg-sky-500/15 text-sky-200",
    };
  }
  if (norm.includes("disaster")) {
    return {
      label: raw || "Disaster",
      className: "border border-red-500/40 bg-red-500/20 text-red-200",
    };
  }
  if (norm.includes("flop")) {
    return {
      label: raw || "Flop",
      className: "border border-rose-500/35 bg-rose-500/15 text-rose-200",
    };
  }
  return {
    label: raw || "In Theatres",
    className: "border border-zinc-700/80 bg-zinc-800/80 text-zinc-200",
  };
}

export function getInitials(title: string): string {
  const words = title.trim().split(/\s+/).filter(Boolean);
  if (!words.length) return "CT";
  if (words.length === 1) return words[0].slice(0, 2).toUpperCase();
  return `${words[0][0]}${words[1][0]}`.toUpperCase();
}
