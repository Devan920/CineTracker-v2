import { useEffect, useMemo, useState } from "react";
import {
  ArrowDownRight,
  ArrowUpRight,
  Calendar,
  Clock,
  ExternalLink,
  Play,
  X,
} from "lucide-react";
import {
  compactLanguageTag,
  dedupeAndSortBreakdown,
  formatCrores,
  formatShowsCount,
  fullLanguageLabel,
  getInitials,
  getMovieOccupancy,
  getMovieRunDay,
  getVerdictBadge,
  isFiniteNumber,
  isValidYoutubeId,
  resolveTrailer,
  sanitizeHttpsUrl,
} from "../formatters";
import { lookupOfficialTrailer, normalizeUiError, openExternalUrl } from "../tauriClient";
import type { DailyCollectionEntry, MovieRecord, TrailerInfo } from "../types";

interface MovieDetailSheetProps {
  movie: MovieRecord | null;
  onClose: () => void;
}

export function MovieDetailSheet({ movie, onClose }: MovieDetailSheetProps) {
  const [selectedDay, setSelectedDay] = useState<DailyCollectionEntry | null>(null);
  const [imgFailed, setImgFailed] = useState(false);
  const [playingTrailer, setPlayingTrailer] = useState(false);
  const [iframeFailed, setIframeFailed] = useState(false);
  const [trailerThumbFailed, setTrailerThumbFailed] = useState(false);
  const [trailerError, setTrailerError] = useState<string | null>(null);
  const [tmdbTrailer, setTmdbTrailer] = useState<TrailerInfo | null>(null);

  const breakdown = useMemo(
    () => dedupeAndSortBreakdown(movie?.daily_breakdown),
    [movie?.daily_breakdown]
  );

  const baseTrailer = useMemo(() => (movie ? resolveTrailer(movie) : null), [movie]);
  const trailer = useMemo(
    () => (baseTrailer?.is_direct ? baseTrailer : tmdbTrailer ?? baseTrailer),
    [baseTrailer, tmdbTrailer]
  );

  const movieSlug = movie?.movie_slug ?? null;
  const movieTitle = movie?.title ?? "";
  const movieReleaseDate = movie?.release_date ?? null;
  const movieTmdbId = isFiniteNumber(movie?.tmdb_id) ? movie.tmdb_id : null;

  useEffect(() => {
    setImgFailed(false);
    setSelectedDay(null);
    setPlayingTrailer(false);
    setIframeFailed(false);
    setTrailerThumbFailed(false);
    setTrailerError(null);
    setTmdbTrailer(null);
  }, [movieSlug]);

  useEffect(() => {
    if (!movieSlug || !movieTitle.trim() || baseTrailer?.is_direct) return;
    let active = true;
    void lookupOfficialTrailer(movieTitle, movieReleaseDate, movieTmdbId).then((found) => {
      if (active && found?.is_direct && isValidYoutubeId(found.youtube_id)) {
        setTmdbTrailer(found);
      }
    });
    return () => {
      active = false;
    };
  }, [movieSlug, movieTitle, movieReleaseDate, movieTmdbId, baseTrailer?.is_direct]);

  useEffect(() => {
    setImgFailed(false);
  }, [movie?.poster_url]);

  useEffect(() => {
    setTrailerThumbFailed(false);
    setPlayingTrailer(false);
    setIframeFailed(false);
  }, [trailer?.youtube_id]);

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

  const safeTitle = typeof movie.title === "string" && movie.title.trim() ? movie.title : "Untitled";
  const verdict = getVerdictBadge(movie.verdict);
  const latestDay = breakdown.length > 0 ? breakdown[breakdown.length - 1] : null;
  const runDay = getMovieRunDay(movie, latestDay);
  const occ = getMovieOccupancy(movie, latestDay);
  const fullLang = fullLanguageLabel(movie.language);
  const langTag = compactLanguageTag(movie.language);
  const maxVal = Math.max(
    0.01,
    ...breakdown.map((d) => (isFiniteNumber(d?.india_net_cr) ? d.india_net_cr : 0))
  );
  const updatedLabel =
    (typeof movie.last_updated_ist === "string" && movie.last_updated_ist.trim()) ||
    (typeof movie.last_updated === "string" && movie.last_updated.trim()) ||
    (typeof movie.last_scraped_at === "string" && movie.last_scraped_at.trim()) ||
    "—";
  const safePosterUrl = sanitizeHttpsUrl(movie.poster_url);
  const safeTrailerEmbedUrl =
    trailer && isValidYoutubeId(trailer.youtube_id) ? sanitizeHttpsUrl(trailer.embed_url) : null;

  const handleClose = () => {
    setPlayingTrailer(false);
    setIframeFailed(false);
    onClose();
  };

  const handleOpenExternalTrailer = async (url: string) => {
    setTrailerError(null);
    const safeUrl = sanitizeHttpsUrl(url);
    if (!safeUrl) {
      setTrailerError("Invalid trailer link.");
      return;
    }
    try {
      await openExternalUrl(safeUrl);
    } catch (err) {
      setTrailerError(normalizeUiError(err).message);
    }
  };

  return (
    <div
      className="animate-fade-in fixed inset-0 z-50 flex items-end justify-center bg-black/70 backdrop-blur-md sm:items-center sm:p-4"
      onClick={handleClose}
      role="dialog"
      aria-modal="true"
      aria-label={`${safeTitle} box office details`}
    >
      <div
        className="liquid-glass-sheet animate-sheet-up flex max-h-[91dvh] w-full max-w-lg flex-col overflow-hidden rounded-t-[24px] sm:rounded-[24px] sm:border"
        onClick={(e) => e.stopPropagation()}
      >
        {/* Translucent Glass Drag Handle */}
        <div className="flex justify-center pt-2.5 pb-1 sm:hidden">
          <div className="h-1 w-10 rounded-full bg-white/20" />
        </div>

        {/* Hero Summary Header */}
        <div className="border-b border-white/[0.07] px-5 pt-3 pb-4">
          <div className="flex items-start gap-3.5">
            <div className="h-[74px] w-[52px] shrink-0 overflow-hidden rounded-xl border border-white/[0.1] bg-[#1C1C21]">
              {safePosterUrl && !imgFailed ? (
                <img
                  src={safePosterUrl}
                  alt={movie.title}
                  onError={() => setImgFailed(true)}
                  className="h-full w-full object-cover"
                />
              ) : (
                <div className="flex h-full w-full items-center justify-center bg-gradient-to-br from-[#232329] to-[#121216] text-sm font-semibold text-zinc-300">
                  {getInitials(movie.title)}
                </div>
              )}
            </div>

            <div className="min-w-0 flex-1">
              <div className="flex items-start justify-between gap-2">
                <h2 className="break-words text-[19px] font-bold leading-tight tracking-[-0.02em] text-[#F4F4F5]">
                  {safeTitle}
                </h2>
                <button
                  type="button"
                  onClick={handleClose}
                  className="flex h-8 w-8 shrink-0 items-center justify-center rounded-full border border-white/[0.1] bg-white/[0.06] text-zinc-300 transition hover:bg-white/[0.12]"
                  aria-label="Close details"
                >
                  <X className="h-4 w-4" />
                </button>
              </div>

              <div className="mt-2 flex flex-wrap items-center gap-1.5">
                <span className="rounded-md border border-white/[0.1] bg-white/[0.06] px-2 py-0.5 text-[10px] font-medium text-zinc-200">
                  {fullLang === langTag ? fullLang : `${fullLang} · ${langTag}`}
                </span>
                {runDay > 0 && (
                  <span className="rounded-md border border-white/[0.08] bg-white/[0.04] px-2 py-0.5 text-[10px] font-medium text-[#A1A1AA] tabular-nums">
                    Day {runDay}
                  </span>
                )}
                <span className={`rounded-full px-2.5 py-0.5 text-[10px] font-semibold ${verdict.className}`}>
                  {verdict.label}
                </span>
              </div>

              {movie.release_date && (
                <p className="mt-1.5 inline-flex items-center gap-1.5 text-[11px] text-[#A1A1AA] tabular-nums">
                  <Calendar className="h-3 w-3 shrink-0" />
                  Released {movie.release_date}
                </p>
              )}
            </div>
          </div>

          {/* Prominent Worldwide & India Net Totals */}
          <div className="mt-4 grid grid-cols-2 gap-2.5">
            <HeroMetric
              label="Worldwide Gross"
              value={formatCrores(movie.worldwide_gross_cr ?? movie.india_gross_cr)}
              accent="emerald"
            />
            <HeroMetric
              label="India Net"
              value={formatCrores(movie.india_net_cr)}
              accent="light"
            />
          </div>
        </div>

        {/* Scrollable Body */}
        <div className="overscroll-contain flex-1 space-y-4 overflow-y-auto px-5 py-4">
          {/* Secondary Breakdown Row */}
          <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
            <MiniMetric label="India Gross" value={formatCrores(movie.india_gross_cr, { compact: true })} />
            <MiniMetric label="Overseas" value={formatCrores(movie.overseas_cr, { compact: true })} />
            <MiniMetric label="Occupancy" value={isFiniteNumber(occ) ? `${occ.toFixed(1)}%` : "—"} />
            <MiniMetric label="Shows" value={formatShowsCount(movie.latest_shows)} />
          </div>

          {/* Watch Trailer Section (Liquid-Glass YouTube Preview or Safe Fallback) */}
          {trailer && (
            <section className="rounded-2xl border border-white/[0.07] bg-white/[0.03] p-3.5">
              <div className="mb-2.5 flex items-center justify-between gap-2">
                <h3 className="text-[12px] font-semibold text-[#F4F4F5]">Watch Trailer</h3>
                {trailer.watch_url && (
                  <button
                    type="button"
                    onClick={() => void handleOpenExternalTrailer(trailer.watch_url!)}
                    className="inline-flex items-center gap-1 text-[11px] font-medium text-[#A1A1AA] transition hover:text-[#F4F4F5]"
                  >
                    Open in YouTube
                    <ExternalLink className="h-3 w-3" />
                  </button>
                )}
              </div>

              {trailer.is_direct &&
              isValidYoutubeId(trailer.youtube_id) &&
              safeTrailerEmbedUrl &&
              !iframeFailed ? (
                <div className="relative aspect-video w-full overflow-hidden rounded-xl border border-white/[0.09] bg-[#0B0B0E]">
                  {playingTrailer ? (
                    <iframe
                      key={trailer.youtube_id}
                      src={safeTrailerEmbedUrl}
                      title={`${safeTitle} Official Trailer`}
                      className="h-full w-full"
                      loading="lazy"
                      sandbox="allow-scripts allow-same-origin allow-presentation allow-popups"
                      allow="accelerometer; clipboard-write; encrypted-media; gyroscope; picture-in-picture; fullscreen"
                      referrerPolicy="strict-origin-when-cross-origin"
                      onError={() => setIframeFailed(true)}
                      allowFullScreen
                    />
                  ) : (
                    <button
                      type="button"
                      onClick={() => setPlayingTrailer(true)}
                      aria-label={`Play ${safeTitle} official trailer`}
                      className="group relative flex h-full w-full items-center justify-center overflow-hidden"
                    >
                      {trailer.thumbnail_url && !trailerThumbFailed ? (
                        <img
                          src={trailer.thumbnail_url}
                          alt={`${safeTitle} trailer thumbnail`}
                          loading="lazy"
                          onError={() => setTrailerThumbFailed(true)}
                          className="h-full w-full object-cover transition-transform duration-300 group-hover:scale-[1.03]"
                        />
                      ) : (
                        <div className="h-full w-full bg-gradient-to-br from-[#1C1C22] via-[#121216] to-[#09090B]" />
                      )}
                      <div className="absolute inset-0 bg-gradient-to-t from-black/70 via-black/25 to-black/15" />
                      <span className="absolute left-2.5 top-2.5 rounded-full border border-white/15 bg-black/55 px-2.5 py-0.5 text-[10px] font-medium text-[#F4F4F5] backdrop-blur-md">
                        Official Trailer
                      </span>
                      <span className="relative flex h-12 w-12 items-center justify-center rounded-full border border-white/25 bg-white/15 text-[#F4F4F5] shadow-[0_8px_24px_rgba(0,0,0,0.45)] backdrop-blur-xl transition-transform duration-200 group-hover:scale-105 group-active:scale-95">
                        <Play className="ml-0.5 h-5 w-5 fill-[#F4F4F5]" />
                      </span>
                    </button>
                  )}
                </div>
              ) : (
                <button
                  type="button"
                  onClick={() =>
                    void handleOpenExternalTrailer(trailer.watch_url ?? trailer.search_url)
                  }
                  className="flex w-full items-center justify-between gap-3 rounded-xl border border-white/[0.08] bg-white/[0.04] px-3.5 py-3 text-left transition hover:border-white/[0.15] hover:bg-white/[0.06] active:scale-[0.985]"
                >
                  <div className="flex min-w-0 items-center gap-3">
                    <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-full border border-white/15 bg-white/[0.08] text-[#F4F4F5]">
                      <Play className="ml-0.5 h-4 w-4 fill-[#F4F4F5]" />
                    </span>
                    <div className="min-w-0">
                      <p className="truncate text-[13px] font-semibold text-[#F4F4F5]">
                        Trailer unavailable — Search on YouTube
                      </p>
                      <p className="truncate text-[11px] text-[#A1A1AA]">
                        Filtered to official trailers only
                      </p>
                    </div>
                  </div>
                  <ExternalLink className="h-4 w-4 shrink-0 text-[#A1A1AA]" />
                </button>
              )}

              {playingTrailer && trailer.watch_url && (
                <p className="mt-2 text-center text-[10px] text-[#A1A1AA]">
                  Playback restricted?{" "}
                  <button
                    type="button"
                    onClick={() => void handleOpenExternalTrailer(trailer.watch_url!)}
                    className="font-medium text-emerald-300 underline decoration-emerald-300/40 underline-offset-2"
                  >
                    Watch in YouTube app
                  </button>
                </p>
              )}

              {trailerError && (
                <p className="mt-2 text-[11px] text-rose-300">{trailerError}</p>
              )}
            </section>
          )}

          {/* Minimal Interactive Bar Trend */}
          {breakdown.length > 0 && (
            <div className="rounded-2xl border border-white/[0.07] bg-white/[0.03] p-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="text-[12px] font-semibold text-[#F4F4F5]">Daily Trend</span>
                <span className="text-[11px] font-medium text-[#A1A1AA] tabular-nums">
                  {selectedDay
                    ? `${selectedDay.day === 0 ? "Preview" : `Day ${selectedDay.day}`} · ${formatCrores(
                        selectedDay.india_net_cr,
                        { compact: true }
                      )}${isFiniteNumber(selectedDay.occupancy_pct) ? ` · ${selectedDay.occupancy_pct.toFixed(1)}%` : ""}`
                    : "Tap a bar"}
                </span>
              </div>

              <div className="no-scrollbar mt-3 flex h-24 items-end gap-1.5 overflow-x-auto pb-1">
                {breakdown.map((d) => {
                  const pct = Math.max(10, Math.round((Math.max(0, d.india_net_cr) / maxVal) * 100));
                  const active = selectedDay?.day === d.day;
                  return (
                    <button
                      type="button"
                      key={d.day}
                      onClick={() => setSelectedDay(d)}
                      aria-label={`${d.day === 0 ? "Preview" : `Day ${d.day}`}: ${formatCrores(d.india_net_cr, {
                        compact: true,
                      })}`}
                      className="flex h-full min-w-[24px] flex-1 flex-col items-center justify-end gap-1"
                    >
                      <div className="flex w-full flex-1 items-end">
                        <div
                          className={`w-full rounded-t-[5px] transition-colors ${
                            active ? "bg-[#10B981]" : "bg-white/25 hover:bg-white/40"
                          }`}
                          style={{ height: `${pct}%` }}
                        />
                      </div>
                      <span className="text-[9px] text-[#A1A1AA] tabular-nums">
                        {d.day === 0 ? "Pre" : `D${d.day}`}
                      </span>
                    </button>
                  );
                })}
              </div>
            </div>
          )}

          {/* Day-by-Day Collection Table */}
          <div className="overflow-hidden rounded-2xl border border-white/[0.07] bg-white/[0.03]">
            <div className="border-b border-white/[0.06] px-4 py-2.5">
              <h3 className="text-[12px] font-semibold text-[#F4F4F5]">Day-by-Day Collections</h3>
            </div>

            {breakdown.length > 0 ? (
              <div className="overflow-x-auto">
                <table className="w-full min-w-[300px] text-left text-[12px]">
                  <thead className="border-b border-white/[0.06] text-[10px] font-medium uppercase tracking-[0.04em] text-[#A1A1AA]">
                    <tr>
                      <th className="px-4 py-2.5">Day</th>
                      <th className="px-3 py-2.5">Date</th>
                      <th className="px-3 py-2.5 text-right">India Net</th>
                      <th className="px-3 py-2.5 text-right">Trend</th>
                      <th className="px-4 py-2.5 text-right">Occ</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-white/[0.05] tabular-nums">
                    {breakdown.map((d) => (
                      <tr
                        key={d.day}
                        onClick={() => setSelectedDay(d)}
                        className={`cursor-pointer transition-colors ${
                          selectedDay?.day === d.day ? "bg-[#10B981]/[0.09]" : "hover:bg-white/[0.03]"
                        }`}
                      >
                        <td className="whitespace-nowrap px-4 py-2.5 font-medium text-[#F4F4F5]">
                          {d.day === 0 ? "Pre" : `Day ${d.day}`}
                        </td>
                        <td className="whitespace-nowrap px-3 py-2.5 text-[11px] text-[#A1A1AA]">
                          {d.date ?? "—"}
                        </td>
                        <td className="whitespace-nowrap px-3 py-2.5 text-right font-semibold text-[#F4F4F5]">
                          {formatCrores(d.india_net_cr, { compact: true })}
                        </td>
                        <td className="whitespace-nowrap px-3 py-2.5 text-right text-[11px]">
                          {isFiniteNumber(d.change_pct) ? (
                            <span
                              className={`inline-flex items-center justify-end font-medium ${
                                d.change_pct >= 0 ? "text-emerald-400" : "text-amber-400"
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
                            <span className="text-zinc-600">—</span>
                          )}
                        </td>
                        <td className="whitespace-nowrap px-4 py-2.5 text-right text-[11px] text-zinc-300">
                          {isFiniteNumber(d.occupancy_pct) ? `${d.occupancy_pct.toFixed(0)}%` : "—"}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            ) : (
              <p className="px-4 py-8 text-center text-xs text-[#A1A1AA]">
                No day-wise collection breakdown available yet.
              </p>
            )}
          </div>

          {movie.cast_summary && (
            <div className="rounded-2xl border border-white/[0.07] bg-white/[0.03] px-4 py-3">
              <p className="text-[10px] font-medium uppercase tracking-[0.04em] text-[#A1A1AA]">
                Cast
              </p>
              <p className="mt-1 text-[12px] leading-relaxed text-zinc-200">{movie.cast_summary}</p>
            </div>
          )}
        </div>

        {/* Exact Last Updated Footer */}
        <div className="safe-bottom border-t border-white/[0.07] bg-[#0D0D10]/90 px-5 pt-3">
          <p className="flex items-center justify-center gap-1.5 text-[11px] text-[#A1A1AA] tabular-nums">
            <Clock className="h-3.5 w-3.5 shrink-0 text-[#10B981]" />
            <span className="truncate">Last Updated: {updatedLabel}</span>
          </p>
        </div>
      </div>
    </div>
  );
}

function HeroMetric({
  label,
  value,
  accent,
}: {
  label: string;
  value: string;
  accent: "emerald" | "light";
}) {
  return (
    <div className="min-w-0 rounded-2xl border border-white/[0.07] bg-white/[0.04] px-3.5 py-3">
      <p className="truncate text-[10px] font-medium uppercase tracking-[0.04em] text-[#A1A1AA]">
        {label}
      </p>
      <p
        className={`mt-1 truncate text-[18px] font-bold tracking-[-0.02em] tabular-nums ${
          accent === "emerald" ? "text-emerald-300" : "text-[#F4F4F5]"
        }`}
      >
        {value}
      </p>
    </div>
  );
}

function MiniMetric({ label, value }: { label: string; value: string }) {
  return (
    <div className="min-w-0 rounded-xl border border-white/[0.06] bg-white/[0.025] px-3 py-2.5">
      <p className="truncate text-[10px] text-[#A1A1AA]">{label}</p>
      <p className="mt-0.5 truncate text-[13px] font-semibold text-[#F4F4F5] tabular-nums">{value}</p>
    </div>
  );
}
