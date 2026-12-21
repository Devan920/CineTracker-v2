import { useEffect, useMemo, useState } from "react";
import { Tv } from "lucide-react";
import {
  buildTrailerSearchUrl,
  compactLanguageTag,
  getInitials,
  isBlockedTrailerText,
  parseDateMs,
  sanitizeHttpsUrl,
} from "../formatters";
import { openExternalUrl } from "../tauriClient";
import type { OttRelease } from "../types";

interface OttReleasesSectionProps {
  releases: OttRelease[];
  loading: boolean;
}

function formatOttDate(raw: string | null | undefined): string | null {
  const trimmed = (raw ?? "").trim();
  if (!trimmed) return null;
  const parsed = new Date(`${trimmed.length === 10 ? `${trimmed}T00:00:00` : trimmed}`);
  if (Number.isNaN(parsed.getTime())) return trimmed;
  return parsed.toLocaleDateString("en-IN", {
    day: "numeric",
    month: "short",
    year: "numeric",
  });
}

function getPlatformBadgeClass(platform: string): string {
  const low = platform.toLowerCase();
  if (low.includes("netflix")) {
    return "border-rose-500/35 bg-rose-500/[0.15] text-rose-200";
  }
  if (low.includes("prime")) {
    return "border-sky-400/35 bg-sky-400/[0.15] text-sky-200";
  }
  if (low.includes("hotstar") || low.includes("jio")) {
    return "border-blue-400/35 bg-blue-500/[0.15] text-blue-200";
  }
  if (low.includes("sonyliv") || low.includes("sony")) {
    return "border-indigo-400/35 bg-indigo-500/[0.15] text-indigo-200";
  }
  if (low.includes("zee")) {
    return "border-purple-400/35 bg-purple-500/[0.15] text-purple-200";
  }
  if (low.includes("aha") || low.includes("manorama") || low.includes("sun nxt") || low.includes("kable")) {
    return "border-amber-400/35 bg-amber-400/[0.14] text-amber-200";
  }
  if (low.includes("simply south")) {
    return "border-emerald-400/35 bg-emerald-400/[0.14] text-emerald-200";
  }
  return "border-white/[0.14] bg-white/[0.08] text-zinc-200";
}

function OttCard({ item }: { item: OttRelease }) {
  const [imgFailed, setImgFailed] = useState(false);

  useEffect(() => {
    setImgFailed(false);
  }, [item.poster_url]);

  const safePoster = sanitizeHttpsUrl(item.poster_url);
  const dateLabel = formatOttDate(item.expected_release_date);
  const metaParts: string[] = [];
  if (item.language) metaParts.push(compactLanguageTag(item.language));
  if (item.genre) metaParts.push(item.genre);

  const handleOpenTrailer = () => {
    const safeStored =
      item.trailer_url && !isBlockedTrailerText(item.trailer_url)
        ? sanitizeHttpsUrl(item.trailer_url)
        : null;
    const target = safeStored ?? buildTrailerSearchUrl(item.title, item.expected_release_date);
    void openExternalUrl(target).catch(() => {
      // Ignore blocked/unavailable external intent cleanly without crashing feed.
    });
  };

  return (
    <button
      type="button"
      onClick={handleOpenTrailer}
      aria-label={`${item.title} on ${item.platform}`}
      className="liquid-glass-card group flex w-[148px] shrink-0 snap-start flex-col overflow-hidden rounded-2xl text-left transition duration-150 hover:border-white/[0.15] active:scale-[0.98]"
    >
      <div className="relative aspect-[2/3] w-full overflow-hidden bg-[#18181D]">
        {safePoster && !imgFailed ? (
          <img
            src={safePoster}
            alt={item.title}
            loading="lazy"
            onError={() => setImgFailed(true)}
            className="h-full w-full object-cover transition-transform duration-300 group-hover:scale-[1.03]"
          />
        ) : (
          <div className="flex h-full w-full flex-col items-center justify-center gap-1.5 bg-gradient-to-br from-[#23232A] to-[#111115] px-2 text-center">
            <Tv className="h-5 w-5 text-zinc-500" />
            <span className="text-[12px] font-semibold tracking-tight text-zinc-300">
              {getInitials(item.title)}
            </span>
          </div>
        )}
        <div className="pointer-events-none absolute inset-x-0 bottom-0 h-14 bg-gradient-to-t from-black/80 via-black/30 to-transparent" />
        <span
          className={`absolute left-2 top-2 max-w-[calc(100%-16px)] truncate rounded-full border px-2 py-0.5 text-[9px] font-semibold backdrop-blur-md ${getPlatformBadgeClass(item.platform)}`}
        >
          {item.platform || "OTT"}
        </span>
      </div>

      <div className="flex flex-1 flex-col justify-between gap-1.5 p-2.5">
        <h3 className="line-clamp-2 text-[12px] font-semibold leading-snug text-[#F4F4F5]">
          {item.title}
        </h3>
        <div className="space-y-0.5">
          {dateLabel && (
            <p className="truncate text-[10px] font-medium text-emerald-300 tabular-nums">
              {dateLabel}
            </p>
          )}
          {metaParts.length > 0 && (
            <p className="truncate text-[10px] text-[#A1A1AA]">{metaParts.join(" · ")}</p>
          )}
        </div>
      </div>
    </button>
  );
}

export function OttReleasesSection({ releases, loading }: OttReleasesSectionProps) {
  const sortedReleases = useMemo(() => {
    if (!Array.isArray(releases)) return [];
    return [...releases].sort((a, b) => {
      const bd = parseDateMs(b?.expected_release_date);
      const ad = parseDateMs(a?.expected_release_date);
      if (bd !== ad) return bd - ad;
      const bu = parseDateMs(b?.last_updated);
      const au = parseDateMs(a?.last_updated);
      if (bu !== au) return bu - au;
      return String(a?.title ?? "").localeCompare(String(b?.title ?? ""));
    });
  }, [releases]);

  return (
    <section aria-label="Coming Soon OTT" className="space-y-2.5">
      <div className="flex items-center justify-between px-0.5">
        <h2 className="text-[13px] font-semibold tracking-[-0.01em] text-[#F4F4F5]">
          Coming Soon OTT
        </h2>
        <span className="inline-flex items-center rounded-full border border-sky-400/25 bg-sky-400/[0.10] px-2.5 py-0.5 text-[10px] font-semibold text-sky-300 tabular-nums">
          {sortedReleases.length > 0 ? `${sortedReleases.length} live` : "Streaming"}
        </span>
      </div>

      {loading ? (
        <div className="no-scrollbar flex gap-3 overflow-x-auto pb-1">
          {Array.from({ length: 3 }).map((_, idx) => (
            <div
              key={idx}
              className="liquid-glass-card h-[252px] w-[148px] shrink-0 animate-pulse rounded-2xl"
            />
          ))}
        </div>
      ) : sortedReleases.length === 0 ? (
        <div className="liquid-glass-card flex items-center gap-3.5 rounded-2xl px-4 py-3.5">
          <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl border border-sky-400/20 bg-sky-400/[0.09] text-sky-300">
            <Tv className="h-5 w-5" />
          </div>
          <div className="min-w-0">
            <p className="text-[13px] font-semibold text-[#F4F4F5]">No OTT releases yet</p>
            <p className="mt-0.5 text-[11px] leading-snug text-[#A1A1AA]">
              Upcoming digital releases appear here once synced.
            </p>
          </div>
        </div>
      ) : (
        <div className="no-scrollbar flex snap-x snap-mandatory gap-3 overflow-x-auto pb-1">
          {sortedReleases.map((item) => (
            <OttCard key={item.slug || item.title} item={item} />
          ))}
        </div>
      )}
    </section>
  );
}
