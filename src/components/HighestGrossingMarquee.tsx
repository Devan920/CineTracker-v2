import { useMemo, useState } from "react";
import { TrendingUp } from "lucide-react";
import { formatCrores, isActiveRelease, isFiniteNumber, parseDateMs } from "../formatters";
import type { MovieRecord } from "../types";

interface HighestGrossingMarqueeProps {
  movies: MovieRecord[];
  onSelect: (movie: MovieRecord) => void;
}

export function HighestGrossingMarquee({ movies, onSelect }: HighestGrossingMarqueeProps) {
  const [paused, setPaused] = useState(false);

  const topMovies = useMemo(() => {
    const newestScrapedMs = movies.reduce(
      (max, m) => Math.max(max, parseDateMs(m?.last_scraped_at ?? m?.last_updated)),
      0
    );
    const active = movies.filter((m) => isActiveRelease(m, newestScrapedMs));
    const pool = active.length > 0 ? active : movies;
    return [...pool]
      .filter((m) => {
        const ww = m?.worldwide_gross_cr ?? m?.india_gross_cr ?? m?.india_net_cr;
        if (!isFiniteNumber(ww) || ww <= 0) return false;
        // Skip corrupt un-dated mega-outliers (e.g. raw ticket count misparsed as Cr).
        if (!m.release_date && ww > 10000) return false;
        return true;
      })
      .sort((a, b) => {
        const aw = a.worldwide_gross_cr ?? a.india_gross_cr ?? a.india_net_cr ?? 0;
        const bw = b.worldwide_gross_cr ?? b.india_gross_cr ?? b.india_net_cr ?? 0;
        return bw - aw;
      })
      .slice(0, 12);
  }, [movies]);

  if (topMovies.length === 0) return null;

  // Scale duration smoothly with item count so scroll speed feels consistent.
  const durationSec = Math.max(22, topMovies.length * 4.2);

  const renderGroup = (suffix: string, duplicate = false) => (
    <div
      key={suffix}
      aria-hidden={duplicate || undefined}
      className={`flex shrink-0 items-center gap-2 pr-2 ${duplicate ? "marquee-duplicate" : ""}`}
    >
      {topMovies.map((movie, idx) => {
        const total = movie.worldwide_gross_cr ?? movie.india_gross_cr ?? movie.india_net_cr;
        return (
          <button
            key={`${suffix}-${movie.movie_slug}`}
            type="button"
            tabIndex={duplicate ? -1 : 0}
            onClick={() => onSelect(movie)}
            className="inline-flex shrink-0 items-center gap-2 rounded-full border border-white/[0.08] bg-white/[0.045] px-3 py-1.5 text-left transition hover:border-white/[0.16] hover:bg-white/[0.08] active:scale-[0.97]"
          >
            <span className="text-[10px] font-bold text-[#10B981] tabular-nums">
              #{idx + 1}
            </span>
            <span className="max-w-[148px] truncate text-[12px] font-semibold text-[#F4F4F5]">
              {movie.title}
            </span>
            <span className="text-[11px] font-semibold text-[#A1A1AA] tabular-nums">
              {formatCrores(total, { compact: true })}
            </span>
          </button>
        );
      })}
    </div>
  );

  return (
    <section
      aria-label="Highest grossing movies ticker"
      className="liquid-glass overflow-hidden rounded-2xl py-2"
    >
      <div className="mb-1.5 flex items-center justify-between px-3.5">
        <span className="inline-flex items-center gap-1.5 text-[10px] font-semibold uppercase tracking-[0.06em] text-[#A1A1AA]">
          <TrendingUp className="h-3 w-3 text-[#10B981]" />
          Highest Grossing Live
        </span>
        <span className="text-[10px] text-zinc-500">
          {paused ? "Paused" : "Hold to pause"}
        </span>
      </div>

      <div
        className="marquee-viewport no-scrollbar overflow-hidden"
        onPointerDown={() => setPaused(true)}
        onPointerUp={() => setPaused(false)}
        onPointerCancel={() => setPaused(false)}
        onPointerLeave={() => setPaused(false)}
        onTouchStart={() => setPaused(true)}
        onTouchEnd={() => setPaused(false)}
        onTouchCancel={() => setPaused(false)}
      >
        <div
          className={`marquee-track ${paused ? "is-paused" : ""}`}
          style={{ ["--marquee-duration" as string]: `${durationSec}s` }}
        >
          {renderGroup("a", false)}
          {renderGroup("b", true)}
        </div>
      </div>
    </section>
  );
}
