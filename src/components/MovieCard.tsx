import { useState } from "react";
import { ArrowDownRight, ArrowUpRight, Lock } from "lucide-react";
import {
  formatCrores,
  getInitials,
  getLatestDayEntry,
  getVerdictBadge,
  shortLanguageTag,
} from "../formatters";
import type { DailyCollectionEntry, MovieRecord } from "../types";

interface MovieCardProps {
  movie: MovieRecord;
  onSelect: (movie: MovieRecord) => void;
}

function MiniTrendSparkline({ entries }: { entries: DailyCollectionEntry[] }) {
  if (entries.length < 2) {
    return (
      <span className="font-mono text-[9px] text-zinc-600">Day 1 live</span>
    );
  }
  const slice = entries.slice(-10);
  const maxVal = Math.max(0.01, ...slice.map((d) => d.india_net_cr));
  const w = 68;
  const h = 22;
  const pts = slice
    .map((d, i) => {
      const x = (i / (slice.length - 1)) * w;
      const y = h - 2 - (d.india_net_cr / maxVal) * (h - 4);
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(" ");
  const rising = slice[slice.length - 1].india_net_cr >= slice[slice.length - 2].india_net_cr;
  const stroke = rising ? "#34D399" : "#F59E0B";

  return (
    <svg viewBox={`0 0 ${w} ${h}`} className="h-[22px] w-[68px] shrink-0" aria-hidden="true">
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
  const verdict = getVerdictBadge(movie.verdict);
  const latestDay = getLatestDayEntry(movie);
  const occ = movie.latest_occupancy_pct ?? latestDay?.occupancy_pct ?? null;

  return (
    <button
      type="button"
      onClick={() => onSelect(movie)}
      className="flex w-full flex-col overflow-hidden rounded-2xl border border-white/[0.07] bg-[#0E1119] text-left active:scale-[0.99] transition-transform duration-150 focus:outline-none focus:ring-2 focus:ring-amber-500/45"
    >
      <div className="flex gap-3 p-3.5 pb-2.5">
        <div className="relative h-[86px] w-[58px] shrink-0 overflow-hidden rounded-xl border border-white/10 bg-[#171C2B]">
          {movie.poster_url && !imgFailed ? (
            <img
              src={movie.poster_url}
              alt={movie.title}
              loading="lazy"
              onError={() => setImgFailed(true)}
              className="h-full w-full object-cover"
            />
          ) : (
            <div className="flex h-full w-full items-center justify-center bg-gradient-to-br from-[#1C2338] to-[#0D101A] font-display text-sm font-bold text-amber-400/85">
              {getInitials(movie.title)}
            </div>
          )}
          {movie.manual_override && (
            <div className="absolute bottom-1 right-1 rounded bg-black/80 p-0.5 text-amber-300">
              <Lock className="h-2.5 w-2.5" />
            </div>
          )}
        </div>

        <div className="flex min-w-0 flex-1 flex-col justify-between">
          <div>
            <h3 className="line-clamp-2 font-display text-[15px] font-bold leading-snug text-zinc-50">
              {movie.title}
            </h3>
            <div className="mt-1 flex flex-wrap items-center gap-1.5">
              <span className="rounded-md border border-white/10 bg-white/[0.05] px-1.5 py-0.5 font-mono text-[9px] font-bold text-zinc-200">
                {shortLanguageTag(movie.language)}
              </span>
              {movie.day_count > 0 && (
                <span className="rounded-md border border-amber-500/25 bg-amber-500/10 px-1.5 py-0.5 font-mono text-[9px] font-semibold text-amber-300 tabular-nums">
                  D{movie.day_count}
                </span>
              )}
              <span className={`rounded-full px-2 py-0.5 text-[9px] font-semibold ${verdict.className}`}>
                {verdict.label}
              </span>
            </div>
          </div>

          <div className="mt-2 flex items-end justify-between gap-2">
            <div>
              <p className="text-[9px] uppercase tracking-wider text-zinc-500">Worldwide</p>
              <p className="font-mono text-[15px] font-bold leading-tight text-amber-300 tabular-nums">
                {formatCrores(movie.worldwide_gross_cr ?? movie.india_gross_cr, { compact: true })}
              </p>
            </div>
            <div className="text-right">
              <p className="text-[9px] uppercase tracking-wider text-zinc-500">India Net</p>
              <p className="font-mono text-[14px] font-semibold leading-tight text-zinc-100 tabular-nums">
                {formatCrores(movie.india_net_cr, { compact: true })}
              </p>
            </div>
          </div>
        </div>
      </div>

      {/* Bottom Mini-Trend & Occupancy Strip */}
      <div className="flex items-center justify-between gap-3 border-t border-white/[0.05] bg-[#0B0D14]/75 px-3.5 py-2">
        <div className="flex min-w-0 items-center gap-2">
          <MiniTrendSparkline entries={movie.daily_breakdown} />
          {latestDay && (
            <div className="flex items-center gap-1 font-mono text-[10px] tabular-nums">
              <span className="text-zinc-500">D{latestDay.day}</span>
              <span className="font-semibold text-zinc-200">
                {formatCrores(latestDay.india_net_cr, { compact: true })}
              </span>
              {latestDay.change_pct !== null && (
                <span
                  className={`inline-flex items-center ${
                    latestDay.change_pct >= 0 ? "text-emerald-400" : "text-rose-400"
                  }`}
                >
                  {latestDay.change_pct >= 0 ? (
                    <ArrowUpRight className="h-3 w-3" />
                  ) : (
                    <ArrowDownRight className="h-3 w-3" />
                  )}
                  {Math.abs(latestDay.change_pct).toFixed(0)}%
                </span>
              )}
            </div>
          )}
        </div>

        {occ !== null && (
          <div className="flex shrink-0 items-center gap-1.5">
            <div className="h-1.5 w-10 overflow-hidden rounded-full bg-zinc-800">
              <div
                className="h-full rounded-full bg-gradient-to-r from-emerald-500 to-amber-400"
                style={{ width: `${Math.min(100, Math.max(5, occ))}%` }}
              />
            </div>
            <span className="font-mono text-[10px] font-semibold text-emerald-300 tabular-nums">
              {occ.toFixed(0)}%
            </span>
          </div>
        )}
      </div>
    </button>
  );
}
