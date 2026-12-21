import { useEffect, useMemo, useState } from "react";
import { ArrowDownRight, ArrowUpRight, ChevronRight } from "lucide-react";
import {
  compactLanguageTag,
  dedupeAndSortBreakdown,
  formatCrores,
  getInitials,
  getMovieOccupancy,
  getMovieRunDay,
  getVerdictBadge,
  isFiniteNumber,
  sanitizeHttpsUrl,
} from "../formatters";
import type { DailyCollectionEntry, MovieRecord } from "../types";

interface MovieCardProps {
  movie: MovieRecord;
  onSelect: (movie: MovieRecord) => void;
}

function MiniSparkline({ entries }: { entries: DailyCollectionEntry[] }) {
  if (!Array.isArray(entries) || entries.length < 2) {
    return (
      <span className="text-[11px] text-[#A1A1AA]">
        {Array.isArray(entries) && entries.length === 1 ? "Opening day" : "Tracking"}
      </span>
    );
  }
  const slice = entries.slice(-10);
  const maxVal = Math.max(
    0.01,
    ...slice.map((d) => (isFiniteNumber(d?.india_net_cr) ? d.india_net_cr : 0))
  );
  const w = 58;
  const h = 18;
  const pts = slice
    .map((d, i) => {
      const val = isFiniteNumber(d?.india_net_cr) ? Math.max(0, d.india_net_cr) : 0;
      const x = (i / (slice.length - 1)) * w;
      const y = h - 2 - (val / maxVal) * (h - 4);
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(" ");
  const lastVal = isFiniteNumber(slice[slice.length - 1]?.india_net_cr)
    ? slice[slice.length - 1].india_net_cr
    : 0;
  const prevVal = isFiniteNumber(slice[slice.length - 2]?.india_net_cr)
    ? slice[slice.length - 2].india_net_cr
    : 0;
  const rising = lastVal >= prevVal;

  return (
    <svg viewBox={`0 0 ${w} ${h}`} className="h-[18px] w-[58px] shrink-0" aria-hidden="true">
      <polyline
        fill="none"
        stroke={rising ? "#10B981" : "#F59E0B"}
        strokeWidth="1.75"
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
  const langTag = compactLanguageTag(movie.language);
  const worldwideValue = movie.worldwide_gross_cr ?? movie.india_gross_cr;
  const safePosterUrl = sanitizeHttpsUrl(movie.poster_url);

  return (
    <button
      type="button"
      onClick={() => onSelect(movie)}
      className="liquid-glass-card group flex w-full flex-col overflow-hidden rounded-2xl text-left transition duration-150 hover:border-white/[0.15] active:scale-[0.985] focus:outline-none focus:ring-2 focus:ring-[#10B981]/40"
    >
      {/* Top Row: Poster + Title + Meta + Verdict Pill aligned right */}
      <div className="flex items-start gap-3 p-4 pb-3.5">
        <div className="relative h-[52px] w-[38px] shrink-0 overflow-hidden rounded-lg border border-white/[0.1] bg-[#1C1C21]">
          {safePosterUrl && !imgFailed ? (
            <img
              src={safePosterUrl}
              alt={movie.title}
              loading="lazy"
              onError={() => setImgFailed(true)}
              className="h-full w-full object-cover"
            />
          ) : (
            <div className="flex h-full w-full items-center justify-center bg-gradient-to-br from-[#232329] to-[#121216] text-[11px] font-semibold tracking-tight text-zinc-300">
              {getInitials(movie.title)}
            </div>
          )}
        </div>

        <div className="min-w-0 flex-1">
          <div className="flex items-start justify-between gap-2">
            <h3 className="min-w-0 flex-1 line-clamp-2 text-[15px] font-semibold leading-snug tracking-[-0.015em] text-[#F4F4F5]">
              {movie.title}
            </h3>
            <span
              className={`mt-0.5 max-w-[118px] shrink-0 truncate rounded-full px-2.5 py-0.5 text-[10px] font-semibold tracking-[0.01em] ${verdict.className}`}
            >
              {verdict.label}
            </span>
          </div>

          <div className="mt-1.5 flex flex-wrap items-center gap-1.5">
            <span className="rounded-md border border-white/[0.08] bg-white/[0.05] px-1.5 py-0.5 text-[10px] font-medium text-zinc-200">
              {langTag}
            </span>
            {runDay > 0 && (
              <span className="rounded-md border border-white/[0.06] bg-white/[0.03] px-1.5 py-0.5 text-[10px] font-medium text-[#A1A1AA] tabular-nums">
                Day {runDay}
              </span>
            )}
            {isFiniteNumber(occ) && (
              <span className="text-[10px] font-medium text-[#A1A1AA] tabular-nums">
                · {occ.toFixed(0)}% occ
              </span>
            )}
          </div>
        </div>
      </div>

      {/* 3-Column Numbers Grid (tabular-nums) */}
      <div className="mx-4 mb-3.5 grid grid-cols-3 gap-2 rounded-xl border border-white/[0.06] bg-black/25 px-3 py-2.5">
        <div className="min-w-0">
          <p className="truncate text-[10px] font-medium text-[#A1A1AA]">Worldwide</p>
          <p className="mt-0.5 truncate text-[14px] font-semibold tracking-[-0.01em] text-[#F4F4F5] tabular-nums">
            {formatCrores(worldwideValue, { compact: true })}
          </p>
        </div>

        <div className="min-w-0 border-l border-white/[0.07] pl-2.5">
          <p className="truncate text-[10px] font-medium text-[#A1A1AA]">India Net</p>
          <p className="mt-0.5 truncate text-[14px] font-semibold tracking-[-0.01em] text-[#F4F4F5] tabular-nums">
            {formatCrores(movie.india_net_cr, { compact: true })}
          </p>
        </div>

        <div className="min-w-0 border-l border-white/[0.07] pl-2.5">
          <div className="flex items-center justify-between gap-1">
            <p className="truncate text-[10px] font-medium text-[#A1A1AA]">
              {latestDay ? (latestDay.day === 0 ? "Preview" : `Day ${latestDay.day}`) : "Latest Day"}
            </p>
            {isFiniteNumber(latestDay?.change_pct) && (
              <span
                className={`inline-flex shrink-0 items-center text-[9px] font-semibold tabular-nums ${
                  latestDay.change_pct >= 0 ? "text-emerald-400" : "text-amber-400"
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
          <p className="mt-0.5 truncate text-[14px] font-semibold tracking-[-0.01em] text-emerald-300 tabular-nums">
            {latestDay ? formatCrores(latestDay.india_net_cr, { compact: true }) : "—"}
          </p>
        </div>
      </div>

      {/* Subtle Tap-for-Details Footer */}
      <div className="flex items-center justify-between gap-2 border-t border-white/[0.06] px-4 py-2.5">
        <MiniSparkline entries={sortedBreakdown} />
        <span className="inline-flex shrink-0 items-center gap-0.5 text-[11px] font-medium text-[#A1A1AA] transition-colors group-hover:text-[#F4F4F5]">
          View breakdown
          <ChevronRight className="h-3.5 w-3.5 transition-transform group-hover:translate-x-0.5" />
        </span>
      </div>
    </button>
  );
}
