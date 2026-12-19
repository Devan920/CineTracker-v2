import { useEffect, useMemo, useState } from "react";
import { ArrowDownRight, ArrowUpRight, Calendar, Clock, X } from "lucide-react";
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

interface MovieDetailSheetProps {
  movie: MovieRecord | null;
  onClose: () => void;
}

export function MovieDetailSheet({ movie, onClose }: MovieDetailSheetProps) {
  const [selectedDay, setSelectedDay] = useState<DailyCollectionEntry | null>(null);
  const [imgFailed, setImgFailed] = useState(false);

  const breakdown = useMemo(
    () => dedupeAndSortBreakdown(movie?.daily_breakdown),
    [movie?.daily_breakdown]
  );

  useEffect(() => {
    setImgFailed(false);
    setSelectedDay(null);
  }, [movie?.movie_slug]);

  useEffect(() => {
    setImgFailed(false);
  }, [movie?.poster_url]);

  useEffect(() => {
    if (!movie) return;
    const prevOverflow = document.body.style.overflow;
    document.body.style.overflow = "hidden";
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => {
      document.body.style.overflow = prevOverflow;
      window.removeEventListener("keydown", onKey);
    };
  }, [movie, onClose]);

  if (!movie) return null;

  const verdict = getVerdictBadge(movie.verdict);
  const latestDay = breakdown.length > 0 ? breakdown[breakdown.length - 1] : null;
  const runDay = getMovieRunDay(movie, latestDay);
  const occ = getMovieOccupancy(movie, latestDay);
  const language = fullLanguageLabel(movie.language);
  const langBadgeClass = getLanguageBadgeClass(movie.language);
  const maxVal = Math.max(0.01, ...breakdown.map((d) => d.india_net_cr));
  const updatedLabel = movie.last_updated_ist ?? movie.last_updated ?? movie.last_scraped_at;

  return (
    <div
      className="fixed inset-0 z-50 flex items-end justify-center bg-black/75 backdrop-blur-sm sm:items-center sm:p-4"
      onClick={onClose}
      role="dialog"
      aria-modal="true"
      aria-label={`${movie.title} details`}
    >
      <div
        className="animate-sheet-up flex max-h-[90dvh] w-full max-w-lg flex-col overflow-hidden rounded-t-3xl border border-white/10 bg-[#0B0D14] shadow-2xl sm:rounded-3xl"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Drag Handle */}
        <div className="flex justify-center pt-2.5 sm:hidden">
          <div className="h-1 w-10 rounded-full bg-zinc-700" />
        </div>

        {/* Header */}
        <div className="flex items-start gap-3.5 border-b border-white/[0.07] p-4">
          <div className="h-24 w-16 shrink-0 overflow-hidden rounded-xl border border-white/10 bg-[#171C2B]">
            {movie.poster_url && !imgFailed ? (
              <img
                src={movie.poster_url}
                alt={movie.title}
                onError={() => setImgFailed(true)}
                className="h-full w-full object-cover"
              />
            ) : (
              <div className="flex h-full w-full items-center justify-center font-display text-lg font-bold text-amber-400">
                {getInitials(movie.title)}
              </div>
            )}
          </div>

          <div className="min-w-0 flex-1">
            <div className="flex items-start justify-between gap-2">
              <h2 className="break-words font-display text-lg font-bold leading-tight text-zinc-50">
                {movie.title}
              </h2>
              <button
                type="button"
                onClick={onClose}
                className="flex h-9 w-9 shrink-0 items-center justify-center rounded-full border border-white/10 bg-white/[0.05] text-zinc-200 hover:bg-white/10"
                aria-label="Close"
              >
                <X className="h-4 w-4" />
              </button>
            </div>

            <div className="mt-1.5 flex flex-wrap items-center gap-1.5">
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

            <div className="mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-1 font-mono text-[10px] text-zinc-400">
              {movie.release_date && (
                <span className="inline-flex items-center gap-1 tabular-nums">
                  <Calendar className="h-3 w-3 shrink-0" />
                  {movie.release_date}
                </span>
              )}
              <span className="inline-flex min-w-0 items-center gap-1">
                <Clock className="h-3 w-3 shrink-0" />
                <span className="truncate">{updatedLabel}</span>
              </span>
            </div>
          </div>
        </div>

        {/* Scrollable Body */}
        <div className="safe-bottom overscroll-contain flex-1 space-y-4 overflow-y-auto p-4">
          <div className="grid grid-cols-2 gap-2.5">
            <Tile label="Worldwide Gross" value={formatCrores(movie.worldwide_gross_cr)} tone="amber" />
            <Tile label="India Net" value={formatCrores(movie.india_net_cr)} tone="emerald" />
            <Tile label="India Gross" value={formatCrores(movie.india_gross_cr)} />
            <Tile label="Overseas" value={formatCrores(movie.overseas_cr)} />
          </div>

          {occ !== null && (
            <div className="flex items-center justify-between gap-3 rounded-xl border border-white/[0.07] bg-[#0E1119] px-3.5 py-2.5">
              <span className="text-[11px] font-medium text-zinc-300">Latest Theatre Occupancy</span>
              <div className="flex items-center gap-2">
                <div className="h-1.5 w-20 overflow-hidden rounded-full bg-zinc-800">
                  <div
                    className="h-full rounded-full bg-gradient-to-r from-emerald-500 to-amber-400"
                    style={{ width: `${Math.min(100, Math.max(4, occ))}%` }}
                  />
                </div>
                <span className="font-mono text-xs font-bold text-emerald-300 tabular-nums">
                  {occ.toFixed(1)}%
                </span>
              </div>
            </div>
          )}

          {/* Interactive Bar Chart */}
          <div className="rounded-2xl border border-white/[0.07] bg-[#0E1119] p-3.5">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="font-display text-xs font-bold text-zinc-100">
                Day-Wise Trend
              </span>
              <span className="font-mono text-[10px] text-amber-300 tabular-nums">
                {selectedDay
                  ? `${selectedDay.day === 0 ? "Pre" : `Day ${selectedDay.day}`}: ${formatCrores(selectedDay.india_net_cr, { compact: true })}${
                      selectedDay.occupancy_pct !== null ? ` · ${selectedDay.occupancy_pct.toFixed(1)}% occ` : ""
                    }`
                  : "Tap any bar"}
              </span>
            </div>

            {breakdown.length > 0 ? (
              <div className="no-scrollbar mt-3 flex h-32 items-end gap-1.5 overflow-x-auto pb-1">
                {breakdown.map((d) => {
                  const pct = Math.max(8, Math.round((Math.max(0, d.india_net_cr) / maxVal) * 100));
                  const active = selectedDay?.day === d.day;
                  return (
                    <button
                      type="button"
                      key={d.day}
                      onClick={() => setSelectedDay(d)}
                      aria-label={`Day ${d.day}: ${formatCrores(d.india_net_cr, { compact: true })}`}
                      className="flex h-full min-w-[28px] flex-1 flex-col items-center justify-end gap-1"
                    >
                      <div className="flex w-full flex-1 items-end">
                        <div
                          className={`w-full rounded-t-md transition-colors ${
                            active
                              ? "bg-gradient-to-t from-amber-500 to-amber-300"
                              : "bg-gradient-to-t from-emerald-600/80 to-emerald-400"
                          }`}
                          style={{ height: `${pct}%` }}
                        />
                      </div>
                      <span className="font-mono text-[9px] text-zinc-400 tabular-nums">
                        {d.day === 0 ? "Pre" : `D${d.day}`}
                      </span>
                    </button>
                  );
                })}
              </div>
            ) : (
              <p className="py-5 text-center text-xs text-zinc-400">
                No day-wise breakdown available yet.
              </p>
            )}
          </div>

          {/* Day-by-Day Table */}
          {breakdown.length > 0 && (
            <div className="overflow-hidden rounded-2xl border border-white/[0.07] bg-[#0E1119]">
              <div className="overflow-x-auto">
                <table className="w-full min-w-[300px] text-left text-[11px]">
                  <thead className="border-b border-white/[0.06] bg-white/[0.02] text-[9px] uppercase tracking-wider text-zinc-400">
                    <tr>
                      <th className="px-3 py-2">Day</th>
                      <th className="px-3 py-2">Date</th>
                      <th className="px-3 py-2 text-right">India Net</th>
                      <th className="px-3 py-2 text-right">Δ%</th>
                      <th className="px-3 py-2 text-right">Occ</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-white/[0.04] font-mono tabular-nums">
                    {breakdown.map((d) => (
                      <tr key={d.day} className={selectedDay?.day === d.day ? "bg-amber-500/10" : undefined}>
                        <td className="whitespace-nowrap px-3 py-2 font-semibold text-zinc-200">
                          {d.day === 0 ? "Pre" : `Day ${d.day}`}
                        </td>
                        <td className="whitespace-nowrap px-3 py-2 text-zinc-400">
                          {d.date ?? "—"}
                        </td>
                        <td className="whitespace-nowrap px-3 py-2 text-right font-semibold text-zinc-100">
                          {formatCrores(d.india_net_cr, { compact: true })}
                        </td>
                        <td className="whitespace-nowrap px-3 py-2 text-right">
                          {d.change_pct !== null ? (
                            <span
                              className={`inline-flex items-center justify-end ${
                                d.change_pct >= 0 ? "text-emerald-400" : "text-rose-400"
                              }`}
                            >
                              {d.change_pct >= 0 ? (
                                <ArrowUpRight className="h-3 w-3" />
                              ) : (
                                <ArrowDownRight className="h-3 w-3" />
                              )}
                              {Math.abs(d.change_pct).toFixed(0)}%
                            </span>
                          ) : (
                            <span className="text-zinc-500">—</span>
                          )}
                        </td>
                        <td className="whitespace-nowrap px-3 py-2 text-right text-emerald-300">
                          {d.occupancy_pct !== null ? `${d.occupancy_pct.toFixed(0)}%` : "—"}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </div>
          )}

          {movie.cast_summary && (
            <div className="rounded-2xl border border-white/[0.07] bg-[#0E1119] p-3.5">
              <p className="text-[10px] font-semibold uppercase tracking-wider text-zinc-400">
                Cast
              </p>
              <p className="mt-1 text-xs leading-relaxed text-zinc-200">{movie.cast_summary}</p>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

function Tile({
  label,
  value,
  tone,
}: {
  label: string;
  value: string;
  tone?: "amber" | "emerald";
}) {
  const c =
    tone === "amber" ? "text-amber-300" : tone === "emerald" ? "text-emerald-300" : "text-zinc-100";
  return (
    <div className="min-w-0 rounded-xl border border-white/[0.07] bg-[#0E1119] p-3">
      <p className="truncate text-[9px] font-semibold uppercase tracking-wider text-zinc-400">
        {label}
      </p>
      <p className={`mt-1 truncate font-mono text-[15px] font-bold tabular-nums ${c}`}>{value}</p>
    </div>
  );
}
