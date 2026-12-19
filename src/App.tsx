import { useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  ArrowUpDown,
  Clock,
  Download,
  Film,
  Home,
  RefreshCw,
  Search,
  Settings,
  WifiOff,
  X,
} from "lucide-react";
import { BrandLogo } from "./components/BrandLogo";
import { MovieCard } from "./components/MovieCard";
import { MovieDetailSheet } from "./components/MovieDetailSheet";
import { SettingsSheet } from "./components/SettingsSheet";
import { UpdateModal } from "./components/UpdateModal";
import {
  formatCrores,
  formatRelativeTime,
  fullLanguageLabel,
  getLatestDayEntry,
  getMovieOccupancy,
  LANGUAGE_CHIPS,
  SORT_OPTIONS,
  type SortOptionId,
} from "./formatters";
import {
  checkForUpdate,
  downloadAndInstallUpdate,
  getBoxOfficeData,
  isTauriRuntime,
  normalizeUiError,
  subscribeAppEvents,
  syncNow,
  updateSettings,
} from "./tauriClient";
import type {
  AppSettings,
  DashboardSnapshot,
  MovieRecord,
  UiError,
  UpdateInfo,
  UpdateProgressEvent,
} from "./types";

const DEFAULT_SNAPSHOT: DashboardSnapshot = {
  movies: [],
  last_updated: null,
  last_updated_ist: null,
  last_report: null,
  recent_logs: [],
  settings: {
    auto_refresh_minutes: 30,
    languages: ["Pan-India", "Malayalam", "Tamil"],
    max_movies: 24,
    whitelabel_sources: true,
  },
  config_status: {
    supabase_read_configured: false,
    supabase_write_configured: false,
    supabase_host: null,
    app_version: "1.0.0",
    platform: "browser_preview",
  },
  is_syncing: false,
  is_offline_cache: false,
  next_auto_refresh_at: null,
};

export function App() {
  const [snapshot, setSnapshot] = useState<DashboardSnapshot>(DEFAULT_SNAPSHOT);
  const [isRefreshing, setIsRefreshing] = useState(false);
  const [loading, setLoading] = useState(true);
  const [errorBanner, setErrorBanner] = useState<UiError | null>(null);

  const [selectedLang, setSelectedLang] = useState<string>("All");
  const [sortBy, setSortBy] = useState<SortOptionId>("worldwide");
  const [searchQuery, setSearchQuery] = useState("");
  // Store movie_slug (not snapshot object) so an open detail sheet updates live on auto-refresh.
  const [selectedSlug, setSelectedSlug] = useState<string | null>(null);
  const [settingsOpen, setSettingsOpen] = useState(false);

  // OTA APK update state
  const [updateInfo, setUpdateInfo] = useState<UpdateInfo | null>(null);
  const [updateModalOpen, setUpdateModalOpen] = useState(false);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [installingUpdate, setInstallingUpdate] = useState(false);
  const [updateProgress, setUpdateProgress] = useState<UpdateProgressEvent | null>(null);
  const [updateError, setUpdateError] = useState<string | null>(null);

  // Pull-to-refresh touch tracking with vertical intent detection
  const touchStartY = useRef<number | null>(null);
  const touchStartX = useRef<number | null>(null);
  const touchLockedVertical = useRef<boolean | null>(null);
  const [pullDistance, setPullDistance] = useState(0);
  const [, setTick] = useState(0);

  const inTauri = isTauriRuntime();
  const anyModalOpen = selectedSlug !== null || settingsOpen || updateModalOpen;

  useEffect(() => {
    const id = window.setInterval(() => setTick((n) => n + 1), 30_000);
    return () => window.clearInterval(id);
  }, []);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;

    const init = async () => {
      if (!inTauri) {
        setLoading(false);
        return;
      }
      try {
        const snap = await getBoxOfficeData();
        if (!active) return;
        setSnapshot(snap);
        setIsRefreshing(snap.is_syncing);

        unlisten = await subscribeAppEvents({
          onDataUpdated: (nextSnap) => {
            setSnapshot(nextSnap);
            setIsRefreshing(nextSnap.is_syncing);
          },
          onSyncComplete: (nextSnap) => {
            setSnapshot(nextSnap);
            setIsRefreshing(nextSnap.is_syncing);
          },
          onUpdateAvailable: (info) => {
            setUpdateInfo(info);
            setUpdateProgress(null);
            setUpdateError(null);
            setUpdateModalOpen(true);
          },
          onUpdateProgress: (ev) => setUpdateProgress(ev),
        });
      } catch (err) {
        if (active) setErrorBanner(normalizeUiError(err));
      } finally {
        if (active) setLoading(false);
      }
    };

    void init();
    return () => {
      active = false;
      unlisten?.();
    };
  }, [inTauri]);

  const handleRefresh = async () => {
    if (!inTauri || isRefreshing) return;
    setErrorBanner(null);
    setIsRefreshing(true);
    try {
      const report = await syncNow();
      if (report.error_message) {
        setErrorBanner({ code: "SYNC_PARTIAL", message: report.error_message, retryable: true });
      }
    } catch (err) {
      const uiErr = normalizeUiError(err);
      if (uiErr.code !== "CANCELLED" && uiErr.code !== "SYNC_IN_PROGRESS") {
        setErrorBanner(uiErr);
      }
    } finally {
      setIsRefreshing(false);
    }
  };

  const handleSaveSettings = async (next: AppSettings): Promise<boolean> => {
    if (!inTauri) return false;
    try {
      const updated = await updateSettings(next);
      setSnapshot(updated);
      return true;
    } catch (err) {
      setErrorBanner(normalizeUiError(err));
      return false;
    }
  };

  const handleCheckUpdate = async () => {
    if (!inTauri) return;
    setCheckingUpdate(true);
    setUpdateError(null);
    try {
      const info = await checkForUpdate();
      setUpdateInfo(info);
      if (info.available) {
        setUpdateProgress(null);
        setUpdateModalOpen(true);
      }
    } catch (err) {
      setUpdateError(normalizeUiError(err).message);
    } finally {
      setCheckingUpdate(false);
    }
  };

  const handleInstallUpdate = async () => {
    if (!inTauri || installingUpdate) return;
    setInstallingUpdate(true);
    setUpdateError(null);
    setUpdateProgress(null);
    try {
      await downloadAndInstallUpdate();
    } catch (err) {
      setUpdateError(normalizeUiError(err).message);
    } finally {
      setInstallingUpdate(false);
    }
  };

  const openUpdateModal = () => {
    setUpdateProgress(null);
    setUpdateError(null);
    setUpdateModalOpen(true);
  };

  const closeUpdateModal = () => {
    if (installingUpdate) return;
    setUpdateModalOpen(false);
    setUpdateProgress(null);
  };

  // Native-feeling pull-to-refresh: disabled inside modals and ignores horizontal chip swipes.
  const onTouchStart = (e: React.TouchEvent) => {
    if (anyModalOpen || isRefreshing || e.touches.length !== 1 || window.scrollY > 0) {
      touchStartY.current = null;
      touchStartX.current = null;
      touchLockedVertical.current = null;
      return;
    }
    touchStartY.current = e.touches[0].clientY;
    touchStartX.current = e.touches[0].clientX;
    touchLockedVertical.current = null;
  };

  const onTouchMove = (e: React.TouchEvent) => {
    if (
      anyModalOpen ||
      isRefreshing ||
      touchStartY.current === null ||
      touchStartX.current === null ||
      e.touches.length !== 1
    ) {
      return;
    }
    const dy = e.touches[0].clientY - touchStartY.current;
    const dx = e.touches[0].clientX - touchStartX.current;

    if (touchLockedVertical.current === null && (Math.abs(dy) > 8 || Math.abs(dx) > 8)) {
      touchLockedVertical.current = dy > 0 && Math.abs(dy) > Math.abs(dx) * 1.4;
    }

    if (touchLockedVertical.current && dy > 0 && window.scrollY <= 0) {
      setPullDistance(Math.min(82, dy * 0.45));
    } else if (pullDistance > 0) {
      setPullDistance(0);
    }
  };

  const onTouchEnd = () => {
    if (pullDistance >= 58 && !isRefreshing && !anyModalOpen) {
      void handleRefresh();
    }
    touchStartY.current = null;
    touchStartX.current = null;
    touchLockedVertical.current = null;
    setPullDistance(0);
  };

  // Defensive deduplication by movie_slug before counting/filtering/sorting.
  const uniqueMovies = useMemo<MovieRecord[]>(() => {
    const map = new Map<string, MovieRecord>();
    for (const m of snapshot.movies) {
      if (!m?.movie_slug) continue;
      if (!map.has(m.movie_slug)) {
        map.set(m.movie_slug, m);
      }
    }
    return Array.from(map.values());
  }, [snapshot.movies]);

  const languageCounts = useMemo(() => {
    const counts = new Map<string, number>();
    counts.set("All", uniqueMovies.length);
    for (const m of uniqueMovies) {
      const lang = fullLanguageLabel(m.language);
      counts.set(lang, (counts.get(lang) ?? 0) + 1);
    }
    return counts;
  }, [uniqueMovies]);

  const selectedMovie = useMemo(
    () => (selectedSlug ? uniqueMovies.find((m) => m.movie_slug === selectedSlug) ?? null : null),
    [uniqueMovies, selectedSlug]
  );

  const filteredMovies = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    const filtered = uniqueMovies.filter((m) => {
      if (
        selectedLang !== "All" &&
        fullLanguageLabel(m.language).toLowerCase() !== selectedLang.toLowerCase()
      ) {
        return false;
      }
      if (q) {
        const haystack = `${m.title} ${fullLanguageLabel(m.language)} ${m.verdict ?? ""} ${m.cast_summary ?? ""}`.toLowerCase();
        return haystack.includes(q);
      }
      return true;
    });

    const sorted = [...filtered];
    sorted.sort((a, b) => {
      if (sortBy === "india_net") {
        return (b.india_net_cr ?? -1) - (a.india_net_cr ?? -1);
      }
      if (sortBy === "latest_day") {
        const aVal = getLatestDayEntry(a)?.india_net_cr ?? -1;
        const bVal = getLatestDayEntry(b)?.india_net_cr ?? -1;
        return bVal - aVal;
      }
      if (sortBy === "occupancy") {
        const aOcc = getMovieOccupancy(a, getLatestDayEntry(a)) ?? -1;
        const bOcc = getMovieOccupancy(b, getLatestDayEntry(b)) ?? -1;
        return bOcc - aOcc;
      }
      const aWw = a.worldwide_gross_cr ?? a.india_gross_cr ?? a.india_net_cr ?? 0;
      const bWw = b.worldwide_gross_cr ?? b.india_gross_cr ?? b.india_net_cr ?? 0;
      return bWw - aWw;
    });
    return sorted;
  }, [uniqueMovies, selectedLang, searchQuery, sortBy]);

  const totalWorldwide = useMemo(
    () =>
      filteredMovies.reduce((sum, m) => {
        const val = m.worldwide_gross_cr ?? m.india_gross_cr ?? m.india_net_cr;
        return sum + (Number.isFinite(val) && val > 0 ? val : 0);
      }, 0),
    [filteredMovies]
  );

  const hasActiveFilters = selectedLang !== "All" || searchQuery.trim().length > 0;
  const lastUpdatedText = snapshot.last_updated_ist
    ? `${formatRelativeTime(snapshot.last_updated)} · ${snapshot.last_updated_ist}`
    : snapshot.last_updated
      ? formatRelativeTime(snapshot.last_updated)
      : "Not synced yet";

  const clearFilters = () => {
    setSelectedLang("All");
    setSearchQuery("");
  };

  return (
    <div
      className="min-h-[100dvh] bg-[#090A0F] pb-24 text-zinc-100"
      onTouchStart={onTouchStart}
      onTouchMove={onTouchMove}
      onTouchEnd={onTouchEnd}
      onTouchCancel={onTouchEnd}
    >
      {/* Pull-to-refresh Indicator */}
      {pullDistance > 6 && (
        <div
          className="flex items-center justify-center overflow-hidden bg-[#090A0F] text-amber-300 transition-[height] duration-75"
          style={{ height: `${pullDistance}px` }}
        >
          <RefreshCw
            className={`h-4 w-4 ${pullDistance >= 58 ? "animate-spin text-emerald-400" : ""}`}
          />
          <span className="ml-2 font-mono text-[10px] uppercase tracking-wider">
            {pullDistance >= 58 ? "Release to refresh" : "Pull to refresh"}
          </span>
        </div>
      )}

      {/* Sticky Minimalist Header */}
      <header className="safe-top sticky top-0 z-30 border-b border-white/[0.07] bg-[#090A0F]/92 backdrop-blur-xl">
        <div className="mx-auto max-w-2xl px-4 pb-3">
          <div className="flex items-center justify-between gap-2">
            <BrandLogo />

            <div className="flex items-center gap-2">
              {updateInfo?.available && (
                <button
                  type="button"
                  onClick={openUpdateModal}
                  className="inline-flex shrink-0 items-center gap-1 rounded-full border border-emerald-500/40 bg-emerald-500/15 px-2.5 py-1 font-mono text-[10px] font-bold text-emerald-200"
                >
                  <Download className="h-3 w-3" />v{updateInfo.latest_version}
                </button>
              )}

              <span
                className={`inline-flex shrink-0 items-center gap-1.5 rounded-full border px-2.5 py-1 font-mono text-[10px] font-semibold ${
                  snapshot.is_offline_cache
                    ? "border-amber-500/35 bg-amber-500/10 text-amber-200"
                    : snapshot.config_status.supabase_read_configured
                      ? "border-emerald-500/35 bg-emerald-500/10 text-emerald-200"
                      : "border-zinc-700 bg-zinc-800/80 text-zinc-300"
                }`}
              >
                <span
                  className={`h-1.5 w-1.5 rounded-full ${
                    snapshot.is_offline_cache
                      ? "bg-amber-400"
                      : snapshot.config_status.supabase_read_configured
                        ? "animate-soft-pulse bg-emerald-400"
                        : "bg-zinc-400"
                  }`}
                />
                {snapshot.is_offline_cache
                  ? "Offline"
                  : snapshot.config_status.supabase_read_configured
                    ? "Live"
                    : "Local"}
              </span>
            </div>
          </div>

          {/* Subtle Last Updated Timestamp */}
          <div className="mt-2 flex items-center justify-between gap-2 text-[10px]">
            <span className="flex min-w-0 items-center gap-1.5 font-mono text-zinc-400">
              <Clock className="h-3 w-3 shrink-0 text-amber-400/90" />
              <span className="truncate">
                {isRefreshing ? "Refreshing live box office…" : `Last updated ${lastUpdatedText}`}
              </span>
            </span>
          </div>
        </div>

        {/* Slim Indeterminate Progress Rail */}
        {isRefreshing && (
          <div className="relative h-[2px] w-full overflow-hidden bg-white/[0.04]">
            <div className="animate-sync-rail h-full w-1/3 bg-gradient-to-r from-amber-500 via-emerald-400 to-amber-400" />
          </div>
        )}
      </header>

      {/* Main Scrollable Home Feed */}
      <main className="mx-auto max-w-2xl space-y-3.5 px-4 pt-3.5">
        {!inTauri && (
          <div className="flex items-center gap-2.5 rounded-2xl border border-amber-500/35 bg-amber-500/10 px-3.5 py-2.5 text-[11px] text-amber-200">
            <WifiOff className="h-4 w-4 shrink-0" />
            <span>Preview mode — launch inside the CineTracker Android app to load live data.</span>
          </div>
        )}

        {snapshot.is_offline_cache && uniqueMovies.length > 0 && (
          <div className="flex items-center gap-2.5 rounded-2xl border border-amber-500/30 bg-amber-500/[0.08] px-3.5 py-2.5 text-[11px] text-amber-200">
            <WifiOff className="h-4 w-4 shrink-0 text-amber-400" />
            <span>Showing saved offline snapshot. Pull down to refresh when back online.</span>
          </div>
        )}

        {errorBanner && (
          <div className="flex items-start justify-between gap-2.5 rounded-2xl border border-rose-500/35 bg-rose-500/10 px-3.5 py-2.5 text-xs text-rose-200">
            <div className="flex min-w-0 items-start gap-2">
              <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0 text-rose-400" />
              <p className="break-words text-[11px] leading-snug">{errorBanner.message}</p>
            </div>
            <button
              type="button"
              onClick={() => setErrorBanner(null)}
              className="shrink-0 rounded p-1 text-rose-300"
              aria-label="Dismiss error"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
        )}

        {/* Compact Summary Header */}
        {uniqueMovies.length > 0 && (
          <section className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-white/[0.07] bg-gradient-to-r from-[#0E1119] to-[#121622] px-4 py-3">
            <div className="flex items-center gap-2.5">
              <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl border border-amber-500/25 bg-amber-500/10 text-amber-300">
                <Film className="h-4 w-4" />
              </div>
              <div>
                <p className="text-[10px] font-semibold uppercase tracking-wider text-zinc-400">
                  {hasActiveFilters ? "Filtered Releases" : "Active Movies"}
                </p>
                <p className="font-mono text-sm font-bold text-zinc-50 tabular-nums">
                  {hasActiveFilters
                    ? `${filteredMovies.length} of ${uniqueMovies.length}`
                    : `${uniqueMovies.length} tracked`}
                </p>
              </div>
            </div>

            <div className="text-right">
              <p className="text-[10px] font-semibold uppercase tracking-wider text-zinc-400">
                Combined Worldwide
              </p>
              <p className="font-mono text-sm font-bold text-amber-300 tabular-nums">
                {formatCrores(totalWorldwide)}
              </p>
            </div>
          </section>
        )}

        {/* Search Input with Instant Clear */}
        <div className="relative">
          <Search className="pointer-events-none absolute left-3.5 top-1/2 h-4 w-4 -translate-y-1/2 text-zinc-400" />
          <input
            type="text"
            inputMode="search"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            placeholder="Search movies, language, cast, verdict…"
            aria-label="Search movies"
            className="h-11 w-full rounded-2xl border border-white/[0.08] bg-[#0E1119] pl-10 pr-10 text-[13px] text-zinc-100 placeholder:text-zinc-500 focus:border-amber-500/45 focus:outline-none"
          />
          {searchQuery && (
            <button
              type="button"
              onClick={() => setSearchQuery("")}
              className="absolute right-2.5 top-1/2 flex h-7 w-7 -translate-y-1/2 items-center justify-center rounded-full bg-white/[0.06] text-zinc-300 hover:bg-white/10"
              aria-label="Clear search"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          )}
        </div>

        {/* Language Filter Chips */}
        <div className="no-scrollbar flex gap-2 overflow-x-auto pb-0.5">
          {LANGUAGE_CHIPS.map((chip) => {
            const active = selectedLang === chip.id;
            const count = languageCounts.get(chip.id) ?? 0;
            if (chip.id !== "All" && count === 0 && !active) return null;
            return (
              <button
                key={chip.id}
                type="button"
                onClick={() => setSelectedLang(chip.id)}
                className={`inline-flex shrink-0 items-center gap-1.5 rounded-full border px-3.5 py-1.5 text-xs font-semibold transition ${
                  active
                    ? "border-amber-500/50 bg-amber-500/15 text-amber-200"
                    : "border-white/[0.08] bg-[#0E1119] text-zinc-300 hover:border-white/20"
                }`}
              >
                <span>{chip.label}</span>
                {uniqueMovies.length > 0 && (
                  <span
                    className={`font-mono text-[10px] tabular-nums ${
                      active ? "text-amber-300" : "text-zinc-500"
                    }`}
                  >
                    {count}
                  </span>
                )}
              </button>
            );
          })}
        </div>

        {/* Sort Control Row */}
        {filteredMovies.length > 1 && (
          <div className="flex items-center justify-between gap-2 px-0.5">
            <span className="inline-flex items-center gap-1 text-[10px] font-semibold uppercase tracking-wider text-zinc-400">
              <ArrowUpDown className="h-3 w-3" />
              Sort by
            </span>
            <div className="no-scrollbar flex gap-1.5 overflow-x-auto">
              {SORT_OPTIONS.map((opt) => {
                const active = sortBy === opt.id;
                return (
                  <button
                    key={opt.id}
                    type="button"
                    onClick={() => setSortBy(opt.id)}
                    className={`shrink-0 rounded-lg px-2.5 py-1 text-[11px] font-medium transition ${
                      active
                        ? "bg-white/10 text-amber-200"
                        : "text-zinc-400 hover:text-zinc-200"
                    }`}
                  >
                    {opt.label}
                  </button>
                );
              })}
            </div>
          </div>
        )}

        {/* Movie Feed Cards */}
        {loading ? (
          <div className="space-y-3">
            {Array.from({ length: 4 }).map((_, i) => (
              <div
                key={i}
                className="h-[196px] animate-pulse rounded-2xl border border-white/[0.05] bg-[#0E1119]"
              />
            ))}
          </div>
        ) : filteredMovies.length === 0 ? (
          <div className="flex flex-col items-center justify-center rounded-3xl border border-dashed border-white/10 bg-[#0E1119]/60 px-6 py-14 text-center">
            {snapshot.is_offline_cache ? (
              <WifiOff className="h-8 w-8 text-amber-400/80" />
            ) : uniqueMovies.length === 0 ? (
              <Film className="h-8 w-8 text-amber-400/80" />
            ) : (
              <Search className="h-8 w-8 text-zinc-400" />
            )}
            <h2 className="mt-3 font-display text-base font-bold text-zinc-100">
              {uniqueMovies.length === 0
                ? snapshot.is_offline_cache
                  ? "No Saved Data Offline"
                  : "No Box Office Data Yet"
                : "No Matching Movies"}
            </h2>
            <p className="mt-1.5 max-w-xs text-xs leading-relaxed text-zinc-400">
              {uniqueMovies.length === 0
                ? "Pull down to refresh once you are online to load live theatrical collections."
                : "No movies match your current search or language filter."}
            </p>
            {uniqueMovies.length === 0 && inTauri ? (
              <button
                type="button"
                onClick={() => void handleRefresh()}
                disabled={isRefreshing}
                className="mt-4 inline-flex items-center gap-2 rounded-2xl bg-amber-500 px-5 py-2.5 text-xs font-bold text-zinc-950 disabled:opacity-60"
              >
                <RefreshCw className={`h-3.5 w-3.5 ${isRefreshing ? "animate-spin" : ""}`} />
                {isRefreshing ? "Refreshing…" : "Try Refreshing"}
              </button>
            ) : hasActiveFilters ? (
              <button
                type="button"
                onClick={clearFilters}
                className="mt-4 rounded-2xl border border-amber-500/40 bg-amber-500/15 px-5 py-2.5 text-xs font-semibold text-amber-200"
              >
                Clear Filters
              </button>
            ) : null}
          </div>
        ) : (
          <div className="space-y-3">
            {filteredMovies.map((movie) => (
              <MovieCard
                key={movie.movie_slug}
                movie={movie}
                onSelect={(m) => setSelectedSlug(m.movie_slug)}
              />
            ))}
            <p className="pt-1 text-center font-mono text-[10px] text-zinc-500">
              Pull down anywhere on top to refresh · Tap a card for day-by-day numbers
            </p>
          </div>
        )}
      </main>

      {/* Clean 2-Tab Bottom Navigation Bar */}
      <nav className="safe-bottom fixed inset-x-0 bottom-0 z-30 border-t border-white/[0.08] bg-[#090A0F]/94 backdrop-blur-xl">
        <div className="mx-auto grid max-w-2xl grid-cols-2 px-6 pt-2">
          <NavButton
            active={!settingsOpen}
            icon={<Home className="h-5 w-5" />}
            label="Home"
            onClick={() => setSettingsOpen(false)}
          />
          <NavButton
            active={settingsOpen}
            badge={Boolean(updateInfo?.available)}
            icon={<Settings className="h-5 w-5" />}
            label="Settings"
            onClick={() => setSettingsOpen(true)}
          />
        </div>
      </nav>

      {/* Modals & Sheets */}
      <MovieDetailSheet movie={selectedMovie} onClose={() => setSelectedSlug(null)} />

      <SettingsSheet
        open={settingsOpen}
        settings={snapshot.settings}
        configStatus={snapshot.config_status}
        updateStatus={updateInfo}
        checkingUpdate={checkingUpdate}
        updateError={updateError}
        onCheckUpdate={handleCheckUpdate}
        onOpenUpdateModal={() => {
          setSettingsOpen(false);
          openUpdateModal();
        }}
        onSave={handleSaveSettings}
        onClose={() => setSettingsOpen(false)}
      />

      <UpdateModal
        info={updateModalOpen ? updateInfo : null}
        progress={updateProgress}
        installing={installingUpdate}
        error={updateError}
        onInstall={() => void handleInstallUpdate()}
        onClose={closeUpdateModal}
      />
    </div>
  );
}

function NavButton({
  active,
  icon,
  label,
  badge,
  onClick,
}: {
  active: boolean;
  icon: React.ReactNode;
  label: string;
  badge?: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={`relative flex min-h-[44px] flex-col items-center justify-center gap-0.5 rounded-xl transition ${
        active ? "text-amber-300" : "text-zinc-400 hover:text-zinc-200"
      }`}
    >
      <div className="relative">
        {icon}
        {badge && (
          <span className="absolute -right-1 -top-1 h-2 w-2 rounded-full bg-emerald-400" />
        )}
      </div>
      <span className="text-[10px] font-semibold">{label}</span>
    </button>
  );
}

export default App;
