import { useEffect, useMemo, useRef, useState } from "react";
import {
  AlertCircle,
  ChevronDown,
  Film,
  Home,
  RefreshCw,
  Search,
  Settings,
  WifiOff,
  X,
} from "lucide-react";
import { BrandLogo } from "./components/BrandLogo";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { HighestGrossingMarquee } from "./components/HighestGrossingMarquee";
import { MovieCard } from "./components/MovieCard";
import { MovieDetailSheet } from "./components/MovieDetailSheet";
import { OttReleasesSection } from "./components/OttReleasesSection";
import { SettingsView } from "./components/SettingsView";
import { UpdateModal } from "./components/UpdateModal";
import {
  EXTRA_LANGUAGE_CHIPS,
  formatCrores,
  formatUpdatedPill,
  fullLanguageLabel,
  getLatestDayEntry,
  getMovieOccupancy,
  isActiveRelease,
  isFiniteNumber,
  LANGUAGE_CHIPS,
  normalizeTitleKey,
  parseDateMs,
  PRIMARY_LANGUAGE_CHIPS,
  SORT_OPTIONS,
  type SortOptionId,
} from "./formatters";
import {
  checkForUpdate,
  devLog,
  downloadAndInstallUpdate,
  fetchPreviewOttReleases,
  fetchPreviewSupabaseMovies,
  getBoxOfficeData,
  getLastUpdated,
  getOttReleases,
  isTauriRuntime,
  normalizeUiError,
  openExternalUrl,
  subscribeAppEvents,
  syncNow,
  updateSettings,
} from "./tauriClient";
import type {
  AppSettings,
  DashboardSnapshot,
  LastUpdatedInfo,
  MovieRecord,
  UiError,
  UpdateInfo,
  UpdateProgressEvent,
} from "./types";

type ActiveTab = "home" | "search" | "settings";

const DEFAULT_SNAPSHOT: DashboardSnapshot = {
  movies: [],
  ott_releases: [],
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
    app_version: "1.0.6",
    platform: "browser_preview",
  },
  is_syncing: false,
  is_offline_cache: false,
  next_auto_refresh_at: null,
};

export function App() {
  const [activeTab, setActiveTab] = useState<ActiveTab>("home");
  const [snapshot, setSnapshot] = useState<DashboardSnapshot>(DEFAULT_SNAPSHOT);
  const [lastUpdatedInfo, setLastUpdatedInfo] = useState<LastUpdatedInfo | null>(null);
  const [isRefreshing, setIsRefreshing] = useState(false);
  const [loading, setLoading] = useState(true);
  const [errorBanner, setErrorBanner] = useState<UiError | null>(null);

  const [selectedLang, setSelectedLang] = useState<string>("All");
  const [sortBy, setSortBy] = useState<SortOptionId>("latest");
  const [searchQuery, setSearchQuery] = useState("");
  const [selectedSlug, setSelectedSlug] = useState<string | null>(null);
  const [showArchive, setShowArchive] = useState(false);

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
  const searchInputRef = useRef<HTMLInputElement | null>(null);
  const [pullDistance, setPullDistance] = useState(0);
  const [, setTick] = useState(0);

  const inTauri = isTauriRuntime();
  const anyModalOpen = selectedSlug !== null || updateModalOpen;

  useEffect(() => {
    const id = window.setInterval(() => setTick((n) => n + 1), 30_000);
    return () => window.clearInterval(id);
  }, []);

  useEffect(() => {
    if (activeTab === "search") {
      const t = window.setTimeout(() => searchInputRef.current?.focus(), 60);
      return () => window.clearTimeout(t);
    }
  }, [activeTab]);

  useEffect(() => {
    if (activeTab !== "settings" || !inTauri) return;
    let cancelled = false;
    getLastUpdated()
      .then((info) => {
        if (!cancelled) setLastUpdatedInfo(info);
      })
      .catch(() => {
        // Fallback to snapshot values silently if IPC check fails.
      });
    return () => {
      cancelled = true;
    };
  }, [activeTab, inTauri, snapshot.last_updated]);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;

    const init = async () => {
      if (!inTauri) {
        try {
          const [previewMovies, previewOtt] = await Promise.all([
            fetchPreviewSupabaseMovies(),
            fetchPreviewOttReleases(),
          ]);
          if (active && (previewMovies || previewOtt.length > 0)) {
            setSnapshot((prev) => ({
              ...prev,
              movies: previewMovies ?? [],
              ott_releases: previewOtt,
              last_updated: new Date().toISOString(),
              is_offline_cache: false,
              config_status: {
                ...prev.config_status,
                supabase_read_configured: Boolean(previewMovies),
              },
            }));
          }
        } catch (err) {
          devLog("Preview Supabase load failed:", err);
          if (active) setErrorBanner(normalizeUiError(err));
        } finally {
          if (active) setLoading(false);
        }
        return;
      }
      try {
        // Attach event listeners BEFORE reading snapshot so early startup refreshes are never missed.
        unlisten = await subscribeAppEvents({
          onDataUpdated: (nextSnap) => {
            devLog(`data://updated: ${nextSnap.movies.length} movies, ${nextSnap.ott_releases?.length ?? 0} OTT`);
            setSnapshot(nextSnap);
            setIsRefreshing(nextSnap.is_syncing);
          },
          onSyncComplete: (nextSnap) => {
            devLog(`sync://complete: ${nextSnap.movies.length} movies, ${nextSnap.ott_releases?.length ?? 0} OTT`);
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

        const [snap, updatedInfo] = await Promise.all([
          getBoxOfficeData(),
          getLastUpdated().catch(() => null),
        ]);
        if (!active) return;
        devLog(
          `Initial snapshot loaded: ${snap.movies.length} movies, ${snap.ott_releases?.length ?? 0} OTT, offline=${snap.is_offline_cache}`
        );
        setSnapshot(snap);
        if (updatedInfo) setLastUpdatedInfo(updatedInfo);
        setIsRefreshing(snap.is_syncing);

        // Always trigger a fresh live Supabase pull on launch (ignoring stale cached rows)
        // when the startup task is not already holding the sync lock.
        if (!snap.is_syncing) {
          setIsRefreshing(true);
          void syncNow()
            .then(() => getBoxOfficeData())
            .then((freshSnap) => {
              if (active) setSnapshot(freshSnap);
            })
            .catch((err) => {
              const uiErr = normalizeUiError(err);
              if (uiErr.code !== "SYNC_IN_PROGRESS" && uiErr.code !== "CANCELLED") {
                devLog("Launch live refresh failed (keeping available cache):", uiErr.message);
              }
            })
            .finally(() => {
              if (active) setIsRefreshing(false);
            });
        }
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
      const [freshSnap, freshOtt] = await Promise.all([
        getBoxOfficeData().catch(() => null),
        getOttReleases().catch(() => null),
      ]);
      if (freshSnap) {
        setSnapshot({
          ...freshSnap,
          ott_releases: Array.isArray(freshOtt) ? freshOtt : freshSnap.ott_releases,
        });
      }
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

  const handleDownloadViaBrowser = async (url: string) => {
    try {
      await openExternalUrl(url);
    } catch (err) {
      setUpdateError(normalizeUiError(err).message);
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

  // Native-feeling pull-to-refresh on Home feed only; ignores modals & horizontal swipes.
  const onTouchStart = (e: React.TouchEvent) => {
    if (
      activeTab !== "home" ||
      anyModalOpen ||
      isRefreshing ||
      e.touches.length !== 1 ||
      window.scrollY > 0
    ) {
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
      activeTab !== "home" ||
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
      setPullDistance(Math.min(78, dy * 0.44));
    } else if (pullDistance > 0) {
      setPullDistance(0);
    }
  };

  const onTouchEnd = () => {
    if (pullDistance >= 56 && !isRefreshing && !anyModalOpen && activeTab === "home") {
      void handleRefresh();
    }
    touchStartY.current = null;
    touchStartX.current = null;
    touchLockedVertical.current = null;
    setPullDistance(0);
  };

  // Defensive dedup by movie_slug AND normalized (title, release_date, language) aliases
  // so duplicate slugs like `dune` vs `dune-part-three` never clutter the feed.
  const uniqueMovies = useMemo<MovieRecord[]>(() => {
    const bySlug = new Map<string, MovieRecord>();
    for (const m of snapshot.movies) {
      if (!m?.movie_slug) continue;
      if (!bySlug.has(m.movie_slug)) {
        bySlug.set(m.movie_slug, m);
      }
    }
    const byAlias = new Map<string, MovieRecord>();
    for (const m of bySlug.values()) {
      const aliasKey = `${normalizeTitleKey(m.title)}|${m.release_date ?? ""}|${fullLanguageLabel(m.language).toLowerCase()}`;
      const existing = byAlias.get(aliasKey);
      if (!existing) {
        byAlias.set(aliasKey, m);
        continue;
      }
      const mScraped = parseDateMs(m.last_scraped_at ?? m.last_updated);
      const exScraped = parseDateMs(existing.last_scraped_at ?? existing.last_updated);
      const mLen = Array.isArray(m.daily_breakdown) ? m.daily_breakdown.length : 0;
      const exLen = Array.isArray(existing.daily_breakdown) ? existing.daily_breakdown.length : 0;
      const mWw = isFiniteNumber(m.worldwide_gross_cr) ? m.worldwide_gross_cr : 0;
      const exWw = isFiniteNumber(existing.worldwide_gross_cr) ? existing.worldwide_gross_cr : 0;
      const prefersNew =
        mScraped > exScraped ||
        (mScraped === exScraped && (mLen > exLen || (mLen === exLen && mWw > exWw)));
      if (prefersNew) {
        byAlias.set(aliasKey, m);
      }
    }
    return Array.from(byAlias.values());
  }, [snapshot.movies]);

  const newestScrapedMs = useMemo(
    () =>
      uniqueMovies.reduce(
        (max, m) => Math.max(max, parseDateMs(m?.last_scraped_at ?? m?.last_updated)),
        0
      ),
    [uniqueMovies]
  );

  const languageCounts = useMemo(() => {
    const counts = new Map<string, number>();
    counts.set("All", uniqueMovies.length);
    for (const m of uniqueMovies) {
      const lang = fullLanguageLabel(m.language);
      counts.set(lang, (counts.get(lang) ?? 0) + 1);
    }
    return counts;
  }, [uniqueMovies]);

  const homeLanguageChips = useMemo(() => {
    const extras = EXTRA_LANGUAGE_CHIPS.filter(
      (c) => (languageCounts.get(c.id) ?? 0) > 0 || selectedLang === c.id
    );
    return [...PRIMARY_LANGUAGE_CHIPS, ...extras];
  }, [languageCounts, selectedLang]);

  const selectedMovie = useMemo(
    () => (selectedSlug ? uniqueMovies.find((m) => m.movie_slug === selectedSlug) ?? null : null),
    [uniqueMovies, selectedSlug]
  );

  const sortMovies = (list: MovieRecord[], mode: SortOptionId) => {
    const sorted = [...list];
    sorted.sort((a, b) => {
      if (mode === "latest") {
        const aRel = parseDateMs(a.release_date);
        const bRel = parseDateMs(b.release_date);
        if (bRel !== aRel) return bRel - aRel;
        const aScr = parseDateMs(a.last_scraped_at ?? a.last_updated);
        const bScr = parseDateMs(b.last_scraped_at ?? b.last_updated);
        if (bScr !== aScr) return bScr - aScr;
      }
      if (mode === "india_net") {
        return (isFiniteNumber(b.india_net_cr) ? b.india_net_cr : -1) -
          (isFiniteNumber(a.india_net_cr) ? a.india_net_cr : -1);
      }
      if (mode === "latest_day") {
        const av = getLatestDayEntry(a)?.india_net_cr ?? -1;
        const bv = getLatestDayEntry(b)?.india_net_cr ?? -1;
        return bv - av;
      }
      if (mode === "occupancy") {
        const ao = getMovieOccupancy(a, getLatestDayEntry(a)) ?? -1;
        const bo = getMovieOccupancy(b, getLatestDayEntry(b)) ?? -1;
        return bo - ao;
      }
      const aw = a.worldwide_gross_cr ?? a.india_gross_cr ?? a.india_net_cr ?? 0;
      const bw = b.worldwide_gross_cr ?? b.india_gross_cr ?? b.india_net_cr ?? 0;
      return (isFiniteNumber(bw) ? bw : 0) - (isFiniteNumber(aw) ? aw : 0);
    });
    return sorted;
  };

  const homeFiltered = useMemo(() => {
    const list =
      selectedLang === "All"
        ? uniqueMovies
        : uniqueMovies.filter(
            (m) => fullLanguageLabel(m.language).toLowerCase() === selectedLang.toLowerCase()
          );
    return sortMovies(list, "latest");
  }, [uniqueMovies, selectedLang]);

  const { activeHomeMovies, archiveHomeMovies } = useMemo(() => {
    const active: MovieRecord[] = [];
    const archive: MovieRecord[] = [];
    for (const m of homeFiltered) {
      const ww = m.worldwide_gross_cr ?? m.india_gross_cr ?? m.india_net_cr ?? 0;
      const isCorruptOutlier = !m.release_date && isFiniteNumber(ww) && ww > 10000;
      if (!isCorruptOutlier && isActiveRelease(m, newestScrapedMs)) {
        active.push(m);
      } else {
        archive.push(m);
      }
    }
    if (active.length === 0 && archive.length > 0) {
      return { activeHomeMovies: archive, archiveHomeMovies: [] as MovieRecord[] };
    }
    return { activeHomeMovies: active, archiveHomeMovies: archive };
  }, [homeFiltered, newestScrapedMs]);

  const homeMovies = activeHomeMovies;

  const searchResults = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    const filtered = uniqueMovies.filter((m) => {
      if (
        selectedLang !== "All" &&
        fullLanguageLabel(m.language).toLowerCase() !== selectedLang.toLowerCase()
      ) {
        return false;
      }
      if (!q) return true;
      return `${m.title ?? ""} ${fullLanguageLabel(m.language)} ${m.verdict ?? ""} ${m.cast_summary ?? ""}`
        .toLowerCase()
        .includes(q);
    });
    return sortMovies(filtered, sortBy);
  }, [uniqueMovies, selectedLang, searchQuery, sortBy]);

  const combinedHomeWorldwide = useMemo(
    () =>
      homeMovies.reduce((sum, m) => {
        const v = m.worldwide_gross_cr ?? m.india_gross_cr ?? m.india_net_cr;
        return sum + (Number.isFinite(v) && v > 0 ? v : 0);
      }, 0),
    [homeMovies]
  );

  const updatedPillText = formatUpdatedPill(snapshot.last_updated, isRefreshing);
  const trackingScopeLabel =
    selectedLang === "All" ? "Malayalam · Tamil · Pan-India" : `${selectedLang} releases`;
  const dotColor = snapshot.is_offline_cache
    ? "bg-[#F59E0B]"
    : snapshot.config_status.supabase_read_configured || isRefreshing
      ? "bg-[#10B981] animate-live-pulse"
      : "bg-sky-400 animate-live-pulse";

  const switchTab = (tab: ActiveTab) => {
    setActiveTab(tab);
    window.scrollTo({ top: 0, behavior: "auto" });
  };

  const activeTabIndex = activeTab === "home" ? 0 : activeTab === "search" ? 1 : 2;

  return (
    <div
      className="relative min-h-[100dvh] bg-[#09090B] pb-28 text-[#F4F4F5]"
      onTouchStart={onTouchStart}
      onTouchMove={onTouchMove}
      onTouchEnd={onTouchEnd}
      onTouchCancel={onTouchEnd}
    >
      {/* Subtle Ambient Liquid-Glass Depth Layer (GPU-safe, zero scroll cost) */}
      <div
        aria-hidden="true"
        className="pointer-events-none fixed inset-0 -z-10 overflow-hidden"
      >
        <div className="absolute -top-24 -left-20 h-72 w-72 rounded-full bg-[#10B981]/[0.06] blur-[90px]" />
        <div className="absolute -top-16 -right-24 h-72 w-72 rounded-full bg-sky-500/[0.05] blur-[90px]" />
        <div className="absolute bottom-24 left-1/3 h-64 w-64 rounded-full bg-[#F59E0B]/[0.03] blur-[100px]" />
      </div>

      {/* Pull-to-Refresh Indicator */}
      {activeTab === "home" && pullDistance > 6 && (
        <div
          className="flex items-center justify-center overflow-hidden text-[#A1A1AA] transition-[height] duration-75"
          style={{ height: `${pullDistance}px` }}
        >
          <RefreshCw
            className={`h-4 w-4 ${
              pullDistance >= 56 ? "animate-spin text-[#10B981]" : "text-zinc-400"
            }`}
          />
          <span className="ml-2 text-[11px] font-medium">
            {pullDistance >= 56 ? "Release to refresh" : "Pull to refresh"}
          </span>
        </div>
      )}

      {/* Sticky Frosted Glass Header */}
      <header className="safe-top liquid-glass-bar sticky top-0 z-30 border-b border-white/[0.07]">
        <div className="mx-auto flex max-w-2xl items-center justify-between gap-3 px-4 pb-3">
          {activeTab === "home" ? (
            <BrandLogo />
          ) : (
            <h1 className="text-[20px] font-bold tracking-[-0.025em] text-[#F4F4F5]">
              {activeTab === "search" ? "Search" : "Settings"}
            </h1>
          )}

          <div
            className="inline-flex max-w-[54%] shrink-0 items-center gap-1.5 rounded-full border border-white/[0.09] bg-white/[0.05] px-2.5 py-1 text-[11px] font-medium text-zinc-200 backdrop-blur-xl"
            title={snapshot.last_updated_ist ?? undefined}
          >
            <span className={`h-1.5 w-1.5 shrink-0 rounded-full ${dotColor}`} />
            <span className="truncate tabular-nums">
              {snapshot.is_offline_cache && !isRefreshing ? "Offline · " : ""}
              {updatedPillText}
            </span>
          </div>
        </div>

        {/* Ultra-thin indeterminate refresh rail */}
        {isRefreshing && (
          <div className="relative h-[2px] w-full overflow-hidden bg-white/[0.04]">
            <div className="animate-sync-rail h-full w-1/3 bg-gradient-to-r from-sky-400 via-[#10B981] to-sky-400" />
          </div>
        )}
      </header>

      {/* Main Content */}
      <main className="mx-auto max-w-2xl space-y-4 px-4 pt-4">
        {errorBanner && (
          <div className="liquid-glass flex items-start justify-between gap-2.5 rounded-2xl border-rose-500/25 px-3.5 py-2.5 text-[12px] text-rose-200">
            <div className="flex min-w-0 flex-1 items-start gap-2">
              <AlertCircle className="mt-0.5 h-4 w-4 shrink-0 text-rose-400" />
              <div className="min-w-0">
                <p className="break-words leading-snug">{errorBanner.message}</p>
                {errorBanner.retryable && inTauri && (
                  <button
                    type="button"
                    onClick={() => void handleRefresh()}
                    disabled={isRefreshing}
                    className="mt-1.5 inline-flex items-center gap-1 rounded-full border border-white/[0.14] bg-white/[0.06] px-2.5 py-0.5 text-[11px] font-semibold text-[#F4F4F5] hover:bg-white/[0.1] disabled:opacity-60"
                  >
                    <RefreshCw className={`h-3 w-3 ${isRefreshing ? "animate-spin" : ""}`} />
                    Retry
                  </button>
                )}
              </div>
            </div>
            <button
              type="button"
              onClick={() => setErrorBanner(null)}
              className="shrink-0 rounded-full p-1 text-rose-300 hover:bg-white/[0.06]"
              aria-label="Dismiss error"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
        )}

        {activeTab === "home" && (
          <>
            {/* Compact Single-Row Summary Strip */}
            <section className="liquid-glass flex items-center justify-between gap-3 rounded-2xl px-4 py-2.5">
              <div className="flex min-w-0 items-center gap-2 text-[12px]">
                <span className="shrink-0 font-semibold text-[#F4F4F5] tabular-nums">
                  {homeMovies.length} {homeMovies.length === 1 ? "release" : "releases"}
                </span>
                <span className="text-white/20">·</span>
                <span className="truncate text-[#A1A1AA]">{trackingScopeLabel}</span>
              </div>
              {homeMovies.length > 0 && (
                <span className="shrink-0 text-[12px] font-semibold text-emerald-300 tabular-nums">
                  {formatCrores(combinedHomeWorldwide, { compact: true })}
                </span>
              )}
            </section>

            {/* Live Highest Grossing Horizontal Marquee */}
            {uniqueMovies.length > 0 && (
              <HighestGrossingMarquee
                movies={uniqueMovies}
                onSelect={(m) => setSelectedSlug(m.movie_slug)}
              />
            )}

            {/* Coming Soon OTT (Live Streaming Releases) */}
            <OttReleasesSection
              releases={snapshot.ott_releases ?? []}
              loading={loading}
            />

            {/* Smooth Horizontally Scrollable Language Filter Chips */}
            <div className="no-scrollbar flex gap-2 overflow-x-auto pb-0.5">
              {homeLanguageChips.map((chip) => {
                const active = selectedLang === chip.id;
                const count = languageCounts.get(chip.id) ?? 0;
                return (
                  <button
                    key={chip.id}
                    type="button"
                    onClick={() => setSelectedLang(chip.id)}
                    className={`inline-flex shrink-0 items-center gap-1.5 rounded-full border px-3.5 py-1.5 text-[12px] font-semibold transition active:scale-[0.97] ${
                      active
                        ? "border-transparent bg-[#F4F4F5] text-[#09090B] shadow-sm"
                        : "border-white/[0.08] bg-[#141417]/75 text-[#A1A1AA] hover:border-white/[0.15] hover:text-[#F4F4F5]"
                    }`}
                  >
                    <span>{chip.label}</span>
                    {uniqueMovies.length > 0 && (
                      <span
                        className={`text-[11px] tabular-nums ${
                          active ? "text-[#09090B]/60" : "text-zinc-500"
                        }`}
                      >
                        {count}
                      </span>
                    )}
                  </button>
                );
              })}
            </div>

            {/* Movie Cards Feed */}
            {loading ? (
              <div className="space-y-3">
                {Array.from({ length: 4 }).map((_, i) => (
                  <div
                    key={i}
                    className="liquid-glass h-[182px] animate-pulse rounded-2xl"
                  />
                ))}
              </div>
            ) : homeMovies.length === 0 ? (
              <EmptyState
                offline={snapshot.is_offline_cache || !inTauri}
                title={
                  uniqueMovies.length === 0
                    ? snapshot.is_offline_cache
                      ? "No offline snapshot saved"
                      : !inTauri
                        ? "Preview mode"
                        : "No box office data yet"
                    : `No ${selectedLang} releases right now`
                }
                description={
                  uniqueMovies.length === 0
                    ? !inTauri
                      ? "Open CineTracker inside the Android app to load live box office collections."
                      : "Pull down to refresh once connected to load the latest theatrical numbers."
                    : "Try switching back to All languages."
                }
                actionLabel={
                  uniqueMovies.length === 0 && inTauri
                    ? isRefreshing
                      ? "Refreshing…"
                      : "Try Refreshing"
                    : selectedLang !== "All"
                      ? "Show All Releases"
                      : undefined
                }
                actionDisabled={isRefreshing}
                onAction={
                  uniqueMovies.length === 0 && inTauri
                    ? () => void handleRefresh()
                    : selectedLang !== "All"
                      ? () => setSelectedLang("All")
                      : undefined
                }
              />
            ) : (
              <div className="space-y-3">
                <div className="flex items-center justify-between px-0.5">
                  <h2 className="text-[13px] font-semibold tracking-[-0.01em] text-[#F4F4F5]">
                    Now Playing &amp; Latest
                  </h2>
                  <span className="text-[11px] font-medium text-[#A1A1AA] tabular-nums">
                    {homeMovies.length} active
                  </span>
                </div>
                {homeMovies.map((movie) => (
                  <MovieCard
                    key={movie.movie_slug}
                    movie={movie}
                    onSelect={(m) => setSelectedSlug(m.movie_slug)}
                  />
                ))}

                {archiveHomeMovies.length > 0 && (
                  <div className="pt-2">
                    <button
                      type="button"
                      onClick={() => setShowArchive((prev) => !prev)}
                      aria-expanded={showArchive}
                      className="liquid-glass-card flex w-full items-center justify-between rounded-2xl px-4 py-3 text-left transition hover:border-white/[0.15]"
                    >
                      <span className="text-[12px] font-semibold text-[#A1A1AA]">
                        Earlier / Archive ({archiveHomeMovies.length})
                      </span>
                      <ChevronDown
                        className={`h-4 w-4 text-[#A1A1AA] transition-transform duration-200 ${
                          showArchive ? "rotate-180" : ""
                        }`}
                      />
                    </button>
                    {showArchive && (
                      <div className="mt-3 space-y-3">
                        {archiveHomeMovies.map((movie) => (
                          <MovieCard
                            key={movie.movie_slug}
                            movie={movie}
                            onSelect={(m) => setSelectedSlug(m.movie_slug)}
                          />
                        ))}
                      </div>
                    )}
                  </div>
                )}

                <p className="pt-1 text-center text-[11px] text-zinc-500">
                  Pull down to refresh · Tap any movie for day-by-day numbers
                </p>
              </div>
            )}
          </>
        )}

        {activeTab === "search" && (
          <>
            {/* Liquid-Glass Search Input */}
            <div className="relative">
              <Search className="pointer-events-none absolute left-3.5 top-1/2 h-4 w-4 -translate-y-1/2 text-[#A1A1AA]" />
              <input
                ref={searchInputRef}
                type="text"
                inputMode="search"
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                placeholder="Search title, language, cast, verdict…"
                aria-label="Search movies"
                className="liquid-glass h-12 w-full rounded-2xl pl-10 pr-10 text-[14px] text-[#F4F4F5] placeholder:text-zinc-500 focus:border-white/25 focus:outline-none"
              />
              {searchQuery && (
                <button
                  type="button"
                  onClick={() => setSearchQuery("")}
                  className="absolute right-2.5 top-1/2 flex h-7 w-7 -translate-y-1/2 items-center justify-center rounded-full bg-white/[0.08] text-zinc-200 hover:bg-white/[0.14]"
                  aria-label="Clear search"
                >
                  <X className="h-3.5 w-3.5" />
                </button>
              )}
            </div>

            {/* Filter Chips */}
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
                    className={`inline-flex shrink-0 items-center gap-1.5 rounded-full border px-3.5 py-1.5 text-[12px] font-semibold transition ${
                      active
                        ? "border-transparent bg-[#F4F4F5] text-[#09090B]"
                        : "border-white/[0.08] bg-[#141417]/75 text-[#A1A1AA] hover:text-[#F4F4F5]"
                    }`}
                  >
                    {chip.label}
                  </button>
                );
              })}
            </div>

            {/* Sort Segmented Row */}
            <div className="no-scrollbar flex items-center gap-1.5 overflow-x-auto">
              <span className="mr-1 shrink-0 text-[11px] font-medium text-[#A1A1AA]">Sort:</span>
              {SORT_OPTIONS.map((opt) => {
                const active = sortBy === opt.id;
                return (
                  <button
                    key={opt.id}
                    type="button"
                    onClick={() => setSortBy(opt.id)}
                    className={`shrink-0 rounded-full border px-3 py-1 text-[11px] font-medium transition ${
                      active
                        ? "border-[#10B981]/35 bg-[#10B981]/[0.14] text-emerald-300"
                        : "border-white/[0.07] bg-white/[0.03] text-[#A1A1AA] hover:text-[#F4F4F5]"
                    }`}
                  >
                    {opt.label}
                  </button>
                );
              })}
            </div>

            {searchResults.length === 0 ? (
              <EmptyState
                offline={false}
                title="No matching releases"
                description="Try a different title, cast member, or verdict keyword."
                actionLabel={searchQuery || selectedLang !== "All" ? "Clear Search" : undefined}
                onAction={() => {
                  setSearchQuery("");
                  setSelectedLang("All");
                }}
              />
            ) : (
              <div className="space-y-3">
                <p className="px-1 text-[11px] font-medium text-[#A1A1AA] tabular-nums">
                  {searchResults.length} {searchResults.length === 1 ? "result" : "results"}
                </p>
                {searchResults.map((movie) => (
                  <MovieCard
                    key={movie.movie_slug}
                    movie={movie}
                    onSelect={(m) => setSelectedSlug(m.movie_slug)}
                  />
                ))}
              </div>
            )}
          </>
        )}

        {activeTab === "settings" && (
          <SettingsView
            settings={snapshot.settings}
            configStatus={snapshot.config_status}
            lastUpdatedInfo={lastUpdatedInfo}
            fallbackLastUpdatedIst={snapshot.last_updated_ist}
            cachedCount={uniqueMovies.length}
            isOffline={snapshot.is_offline_cache}
            updateStatus={updateInfo}
            checkingUpdate={checkingUpdate}
            updateError={updateError}
            onCheckUpdate={handleCheckUpdate}
            onOpenUpdateModal={openUpdateModal}
            onSaveSettings={handleSaveSettings}
          />
        )}
      </main>

      {/* Floating Frosted Glass Bottom Navigation with Gliding Active Pill (NO Sync tab) */}
      <nav
        aria-label="Primary navigation"
        className="safe-bottom-float pointer-events-none fixed inset-x-0 bottom-0 z-30 flex justify-center px-4"
      >
        <div className="liquid-glass-bar pointer-events-auto relative grid w-full max-w-[340px] grid-cols-3 rounded-full border border-white/[0.11] p-1.5 shadow-[0_14px_40px_rgba(0,0,0,0.55),inset_0_1px_0_rgba(255,255,255,0.08)]">
          {/* GPU-accelerated sliding glass pill indicator */}
          <div aria-hidden="true" className="pointer-events-none absolute inset-1.5">
            <div
              className="nav-glide-pill h-full w-1/3 rounded-full"
              style={{ transform: `translate3d(${activeTabIndex * 100}%, 0, 0)` }}
            />
          </div>

          <NavTab
            active={activeTab === "home"}
            icon={<Home className="h-[19px] w-[19px]" strokeWidth={activeTab === "home" ? 2.25 : 1.75} />}
            label="Home"
            onClick={() => switchTab("home")}
          />
          <NavTab
            active={activeTab === "search"}
            icon={
              <Search className="h-[19px] w-[19px]" strokeWidth={activeTab === "search" ? 2.25 : 1.75} />
            }
            label="Search"
            onClick={() => switchTab("search")}
          />
          <NavTab
            active={activeTab === "settings"}
            badge={Boolean(updateInfo?.available)}
            icon={
              <Settings
                className="h-[19px] w-[19px]"
                strokeWidth={activeTab === "settings" ? 2.25 : 1.75}
              />
            }
            label="Settings"
            onClick={() => switchTab("settings")}
          />
        </div>
      </nav>

      {/* Movie Detail Bottom Sheet guarded by ErrorBoundary */}
      <ErrorBoundary
        resetKey={selectedSlug ?? "closed"}
        fallbackTitle="Could not open movie details"
        onClose={() => setSelectedSlug(null)}
      >
        <MovieDetailSheet movie={selectedMovie} onClose={() => setSelectedSlug(null)} />
      </ErrorBoundary>

      {/* OTA APK Update Modal */}
      <UpdateModal
        info={updateModalOpen ? updateInfo : null}
        progress={updateProgress}
        installing={installingUpdate}
        error={updateError}
        onInstall={() => void handleInstallUpdate()}
        onDownloadViaBrowser={(url) => void handleDownloadViaBrowser(url)}
        onClose={closeUpdateModal}
      />
    </div>
  );
}

function NavTab({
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
      aria-current={active ? "page" : undefined}
      className={`relative z-10 flex min-h-[48px] flex-col items-center justify-center gap-0.5 rounded-full transition-colors duration-300 ease-out active:scale-[0.96] ${
        active ? "text-[#F4F4F5]" : "text-[#A1A1AA]/80 hover:text-zinc-200"
      }`}
    >
      <div
        className={`relative transition-all duration-300 ease-[cubic-bezier(0.22,1,0.36,1)] ${
          active ? "scale-105 opacity-100" : "scale-95 opacity-80"
        }`}
      >
        {icon}
        {badge && (
          <span className="absolute -right-1 -top-0.5 h-2 w-2 rounded-full bg-[#10B981] ring-2 ring-[#111115]" />
        )}
      </div>
      <span
        className={`text-[10px] tracking-[0.015em] transition-all duration-300 ease-out ${
          active ? "font-semibold opacity-100" : "font-medium opacity-75"
        }`}
      >
        {label}
      </span>
    </button>
  );
}

function EmptyState({
  offline,
  title,
  description,
  actionLabel,
  actionDisabled,
  onAction,
}: {
  offline: boolean;
  title: string;
  description: string;
  actionLabel?: string;
  actionDisabled?: boolean;
  onAction?: () => void;
}) {
  return (
    <div className="liquid-glass flex flex-col items-center justify-center rounded-3xl px-6 py-14 text-center">
      <div className="flex h-12 w-12 items-center justify-center rounded-2xl border border-white/[0.08] bg-white/[0.04] text-[#A1A1AA]">
        {offline ? <WifiOff className="h-5 w-5 text-amber-300" /> : <Film className="h-5 w-5" />}
      </div>
      <h2 className="mt-3.5 text-[15px] font-semibold text-[#F4F4F5]">{title}</h2>
      <p className="mt-1 max-w-xs text-[12px] leading-relaxed text-[#A1A1AA]">{description}</p>
      {actionLabel && onAction && (
        <button
          type="button"
          onClick={onAction}
          disabled={actionDisabled}
          className="mt-4 inline-flex items-center gap-1.5 rounded-full bg-[#F4F4F5] px-5 py-2 text-[12px] font-semibold text-[#09090B] transition active:scale-[0.97] disabled:opacity-60"
        >
          {actionDisabled && <RefreshCw className="h-3.5 w-3.5 animate-spin" />}
          {actionLabel}
        </button>
      )}
    </div>
  );
}

export default App;
