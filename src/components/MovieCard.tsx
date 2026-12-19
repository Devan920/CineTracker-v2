import { useEffect, useMemo, useState } from "react";
import { ArrowDownRight, ArrowUpRight, ChevronRight, Lock } from "lucide-react";
import {
  dedupeAndSortBreakdown,
  formatCrores,
  fullLanguageLabel,
  getInitials,
  getLanguageBadgeClass,
  getMovieOccupancy,
  getMovieRunDay,
  getVerdictBadge,
} from "../formatters";
import type { DailyCollectionEntry, MovieRecord } from "../types";

interface MovieCardProps {
  movie: MovieRecord;
  onSelect: (movie: MovieRecord) => void;
}

function MiniTrendSparkline({ entries }: { entries: DailyCollectionEntry[] }) {
  if (entries.length < 2) {
    return (
      <span className="font-mono text-[10px] text-zinc-400">
        {entries.length === 1 ? "Opening day" : "Tracking live"}
      </span>
    );
  }
  const slice = entries.slice(-10);
  const maxVal = Math.max(0.01, ...slice.map((d) => d.india_net_cr));
  const w = 64;
  const h = 20;
  const pts = slice
    .map((d, i) => {
      const x = (i / (slice.length - 1)) * w;
      const y = h - 2 - (Math.max(0, d.india_net_cr) / maxVal) * (h - 4);
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(" ");
  const rising = slice[slice.length - 1].india_net_cr >= slice[slice.length - 2].india_net_cr;
  const stroke = rising ? "#34D399" : "#F59E0B";

  return (
    <svg viewBox={`0 0 ${w} ${h}`} className="h-[20px] w-[64px] shrink-0" aria-hidden="true">
      <polyline
        fill="none"
        stroke={stroke}
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
        points={pts}
      />
    </svg>
  );
}

export function MovieCard({ movie, onSelect }: MovieCardProps) {
  const [imgFailed, setImgFailed] = useState(false);

  useEffect(() => {
    setImgFailed(false);
  }, [movie.poster_url]);

  const sortedBreakdown = useMemo(
    () => dedupeAndSortBreakdown(movie.daily_breakdown),
    [movie.daily_breakdown]
  );

  const latestDay = sortedBreakdown.length > 0 ? sortedBreakdown[sortedBreakdown.length - 1] : null;
  const runDay = getMovieRunDay(movie, latestDay);
  const verdict = getVerdictBadge(movie.verdict);
  const occ = getMovieOccupancy(movie, latestDay);
  const language = fullLanguageLabel(movie.language);
  const langBadgeClass = getLanguageBadgeClass(movie.language);
  const worldwideValue = movie.worldwide_gross_cr ?? movie.india_gross_cr;

  return (
    <button
      type="button"
      onClick={() => onSelect(movie)}
      className="group flex w-full flex-col overflow-hidden rounded-2xl border border-white/[0.08] bg-[#0E1119] text-left transition duration-150 hover:border-amber-500/30 active:scale-[0.99] focus:outline-none focus:ring-2 focus:ring-amber-500/45"
    >
      {/* Top Row: Poster + Title + Badges */}
      <div className="flex items-start gap-3 p-3.5 pb-3">
        <div className="relative h-[78px] w-[54px] shrink-0 overflow-hidden rounded-xl border border-white/10 bg-[#171C2B]">
          {movie.poster_url && !imgFailed ? (
            <img
              src={movie.poster_url}
              alt={movie.title}
              loading="lazy"
              onError={() => setImgFailed(true)}
              className="h-full w-full object-cover"
            />
          ) : (
            <div className="flex h-full w-full items-center justify-center bg-gradient-to-br from-[#1C2338] to-[#0D101A] font-display text-sm font-bold text-amber-400/90">
              {getInitials(movie.title)}
            </div>
          )}
          {movie.manual_override && (
            <div
              className="absolute bottom-1 right-1 rounded bg-black/80 p-0.5 text-amber-300"
              title="Verified manual override"
            >
              <Lock className="h-2.5 w-2.5" />
            </div>
          )}
        </div>

        <div className="flex min-w-0 flex-1 flex-col gap-2">
          <h3 className="line-clamp-2 font-display text-[15px] font-bold leading-snug text-zinc-50">
            {movie.title}
          </h3>

          <div className="flex flex-wrap items-center gap-1.5">
            <span className={`rounded-md border px-2 py-0.5 text-[10px] font-semibold ${langBadgeClass}`}>
              {language}
            </span>
            {runDay > 0 && (
              <span className="rounded-md border border-amber-500/30 bg-amber-500/10 px-2 py-0.5 font-mono text-[10px] font-semibold text-amber-200 tabular-nums">
                Day {runDay}
              </span>
            )}
            <span className={`rounded-full px-2 py-0.5 text-[10px] font-semibold ${verdict.className}`}>
              {verdict.label}
            </span>
          </div>
        </div>
      </div>

      {/* 3-Column Key Numbers Grid */}
      <div className="mx-3.5 mb-3 grid grid-cols-3 gap-1.5 rounded-xl border border-white/[0.06] bg-[#090C13] p-2.5">
        <div className="min-w-0">
          <p className="truncate text-[9px] font-semibold uppercase tracking-wider text-zinc-400">
            Worldwide
          </p>
          <p className="mt-0.5 truncate font-mono text-[13px] font-bold text-amber-300 tabular-nums sm:text-[14px]">
            {formatCrores(worldwideValue, { compact: true })}
          </p>
        </div>

        <div className="min-w-0 border-l border-white/[0.06] pl-2">
          <p className="truncate text-[9px] font-semibold uppercase tracking-wider text-zinc-400">
            India Net
          </p>
          <p className="mt-0.5 truncate font-mono text-[13px] font-bold text-zinc-50 tabular-nums sm:text-[14px]">
            {formatCrores(movie.india_net_cr, { compact: true })}
          </p>
        </div>

        <div className="min-w-0 border-l border-white/[0.06] pl-2">
          <div className="flex items-center justify-between gap-1">
            <p className="truncate text-[9px] font-semibold uppercase tracking-wider text-zinc-400">
              {latestDay ? (latestDay.day === 0 ? "Pre" : `Day ${latestDay.day}`) : "Latest Day"}
            </p>
            {latestDay?.change_pct !== null && latestDay?.change_pct !== undefined && (
              <span
                className={`inline-flex shrink-0 items-center font-mono text-[9px] font-semibold tabular-nums ${
                  latestDay.change_pct >= 0 ? "text-emerald-400" : "text-rose-400"
                }`}
              >
                {latestDay.change_pct >= 0 ? (
                  <ArrowUpRight className="h-2.5 w-2.5" />
                ) : (
                  <ArrowDownRight className="h-2.5 w-2.5" />
                )}
                {Math.abs(latestDay.change_pct).toFixed(0)}%
              </span>
            )}
          </div>
          <p className="mt-0.5 truncate font-mono text-[13px] font-bold text-emerald-300 tabular-nums sm:text-[14px]">
            {latestDay ? formatCrores(latestDay.india_net_cr, { compact: true }) : "—"}
          </p>
        </div>
      </div>

      {/* Bottom Trend, Occupancy & Clear Tap Affordance */}
      <div className="flex items-center justify-between gap-2 border-t border-white/[0.05] bg-[#0B0D14]/90 px-3.5 py-2">
        <div className="flex min-w-0 items-center gap-2.5">
          <MiniTrendSparkline entries={sortedBreakdown} />
          {occ !== null && (
            <div className="flex shrink-0 items-center gap-1.5">
              <div className="h-1.5 w-9 overflow-hidden rounded-full bg-zinc-800">
                <div
                  className="h-full rounded-full bg-gradient-to-r from-emerald-500 to-amber-400"
                  style={{ width: `${Math.min(100, Math.max(5, occ))}%` }}
                />
              </div>
              <span className="font-mono text-[10px] font-semibold text-emerald-300 tabular-nums">
                {occ.toFixed(0)}% occ
              </span>
            </div>
          )}
        </div>

        <span className="inline-flex shrink-0 items-center gap-0.5 text-[11px] font-semibold text-zinc-300 transition-colors group-hover:text-amber-300">
          Breakdown
          <ChevronRight className="h-3.5 w-3.5 text-amber-400/90 transition-transform group-hover:translate-x-0.5" />
        </span>
      </div>
    </button>
  );
}
