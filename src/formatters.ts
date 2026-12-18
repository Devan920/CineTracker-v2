import type { DailyCollectionEntry, MovieRecord } from "./types";

export const LANGUAGE_CHIPS = [
  { id: "All", label: "All" },
  { id: "Malayalam", label: "ML" },
  { id: "Tamil", label: "TA" },
  { id: "Pan-India", label: "Pan-India" },
  { id: "Hindi", label: "HI" },
  { id: "Telugu", label: "TE" },
  { id: "Kannada", label: "KN" },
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

export function shortLanguageTag(lang: string): string {
  switch (lang.trim().toLowerCase()) {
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
    case "pan-india":
      return "Pan-India";
    default:
      return lang;
  }
}

export function formatCrores(
  value: number | null | undefined,
  options: { compact?: boolean; includeSymbol?: boolean } = {}
): string {
  if (value === null || value === undefined || !Number.isFinite(value)) {
    return "—";
  }
  const { compact = false, includeSymbol = true } = options;
  const prefix = includeSymbol ? "₹" : "";
  if (compact && Math.abs(value) < 1 && value > 0) {
    return `${prefix}${(value * 100).toFixed(1)} L`;
  }
  const formatted = new Intl.NumberFormat("en-IN", {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2,
  }).format(value);
  return `${prefix}${formatted} Cr`;
}

export function formatBytesMb(bytes: number | null | undefined): string {
  if (!bytes || !Number.isFinite(bytes)) return "—";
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

export function formatLogTime(iso: string): string {
  const dt = new Date(iso);
  if (Number.isNaN(dt.getTime())) return iso;
  return dt.toLocaleTimeString("en-IN", {
    hour12: false,
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  });
}

export function getLatestDayEntry(movie: MovieRecord): DailyCollectionEntry | null {
  if (!movie.daily_breakdown.length) return null;
  return movie.daily_breakdown[movie.daily_breakdown.length - 1];
}

export function getVerdictBadge(verdict: string | null | undefined): {
  label: string;
  className: string;
} {
  const norm = (verdict ?? "").trim().toLowerCase();
  if (norm.includes("all time blockbuster")) {
    return {
      label: verdict ?? "All Time Blockbuster",
      className: "bg-amber-500/20 text-amber-200 border border-amber-400/50",
    };
  }
  if (norm.includes("blockbuster")) {
    return {
      label: verdict ?? "Blockbuster",
      className: "bg-amber-500/15 text-amber-300 border border-amber-500/40",
    };
  }
  if (norm.includes("super hit")) {
    return {
      label: verdict ?? "Super Hit",
      className: "bg-emerald-500/20 text-emerald-300 border border-emerald-500/40",
    };
  }
  if (norm.includes("hit") || norm.includes("plus")) {
    return {
      label: verdict ?? "Hit",
      className: "bg-emerald-500/15 text-emerald-300 border border-emerald-500/30",
    };
  }
  if (norm.includes("average") && !norm.includes("below")) {
    return {
      label: verdict ?? "Average",
      className: "bg-sky-500/15 text-sky-300 border border-sky-500/30",
    };
  }
  if (norm.includes("below average") || norm.includes("flop") || norm.includes("disaster")) {
    return {
      label: verdict ?? "Flop",
      className: "bg-rose-500/15 text-rose-300 border border-rose-500/30",
    };
  }
  return {
    label: verdict || "In Theatres",
    className: "bg-zinc-800/80 text-zinc-300 border border-zinc-700/80",
  };
}

export function getInitials(title: string): string {
  const words = title.trim().split(/\s+/).filter(Boolean);
  if (!words.length) return "CT";
  if (words.length === 1) return words[0].slice(0, 2).toUpperCase();
  return `${words[0][0]}${words[1][0]}`.toUpperCase();
}
