import { useEffect, useMemo, useRef, useState } from "react";
import {
  Activity,
  AlertTriangle,
  Clock,
  Download,
  Flame,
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
import { SyncStatusSheet } from "./components/SyncStatusSheet";
import { UpdateModal } from "./components/UpdateModal";
import { formatCrores, formatRelativeTime, LANGUAGE_CHIPS } from "./formatters";
import {
  cancelSync,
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
  SyncLogEntry,
  SyncProgressEvent,
  UiError,
  UpdateInfo,
  UpdateProgressEvent,
} from "./types";

const EMPTY_PROGRESS: SyncProgressEvent = {
  stage: "idle",
  message: "Ready",
  current: 0,
  total: 0,
  percent: 0,
};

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
  const [logs, setLogs] = useState<SyncLogEntry[]>([]);
  const [syncProgress, setSyncProgress] = useState<SyncProgressEvent>(EMPTY_PROGRESS);
  const [isSyncing, setIsSyncing] = useState(false);
  const [loading, setLoading] = useState(true);
  const [errorBanner, setErrorBanner] = useState<UiError | null>(null);

  const [selectedLang, setSelectedLang] = useState<string>("All");
  const [searchQuery, setSearchQuery] = useState("");
  const [selectedMovie, setSelectedMovie] = useState<MovieRecord | null>(null);
  const [syncSheetOpen, setSyncSheetOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);

  // OTA APK update state
  const [updateInfo, setUpdateInfo] = useState<UpdateInfo | null>(null);
  const [updateModalOpen, setUpdateModalOpen] = useState(false);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [installingUpdate, setInstallingUpdate] = useState(false);
  const [updateProgress, setUpdateProgress] = useState<UpdateProgressEvent | null>(null);
  const [updateError, setUpdateError] = useState<string | null>(null);

  // Pull-to-refresh touch tracking
  const touchStartY = useRef<number | null>(null);
  const [pullDistance, setPullDistance] = useState(0);
  const [, setTick] = useState(0);

  const inTauri = isTauriRuntime();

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
        setLogs(snap.recent_logs);
        setIsSyncing(snap.is_syncing);

        unlisten = await subscribeAppEvents({
          onLog: (entry) => setLogs((prev) => [...prev.slice(-199), entry]),
          onSyncProgress: (ev) => setSyncProgress(ev),
          onDataUpdated: (nextSnap) => {
            setSnapshot(nextSnap);
            setIsSyncing(nextSnap.is_syncing);
          },
          onSyncComplete: (nextSnap) => {
            setSnapshot(nextSnap);
            setIsSyncing(nextSnap.is_syncing);
          },
          onUpdateAvailable: (info) => {
            setUpdateInfo(info);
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

  const handleSyncNow = async () => {
    if (!inTauri || isSyncing) return;
    setErrorBanner(null);
    setIsSyncing(true);
    setSyncProgress({ stage: "listings", message: "Syncing live box office…", current: 0, total: 1, percent: 8 });
    try {
      const report = await syncNow();
      if (report.error_message) {
        setErrorBanner({ code: "SYNC_PARTIAL", message: report.error_message, retryable: true });
      }
    } catch (err) {
      const uiErr = normalizeUiError(err);
      if (uiErr.code !== "CANCELLED") {
        setErrorBanner(uiErr);
      }
    } finally {
      setIsSyncing(false);
    }
  };

  const handleCancelSync = async () => {
    if (!inTauri) return;
    try {
      await cancelSync();
    } catch (err) {
      setErrorBanner(normalizeUiError(err));
    }
  };

  const handleSaveSettings = async (next: AppSettings) => {
    if (!inTauri) return;
    try {
      const updated = await updateSettings(next);
      setSnapshot(updated);
    } catch (err) {
      setErrorBanner(normalizeUiError(err));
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
    try {
      await downloadAndInstallUpdate();
    } catch (err) {
      setUpdateError(normalizeUiError(err).message);
    } finally {
      setInstallingUpdate(false);
    }
  };

  // Native-feeling pull-to-refresh handlers
  const onTouchStart = (e: React.TouchEvent) => {
    if (window.scrollY <= 0 && !isSyncing) {
      touchStartY.current = e.touches[0].clientY;
    }
  };

  const onTouchMove = (e: React.TouchEvent) => {
    if (touchStartY.current === null || isSyncing) return;
    const dy = e.touches[0].clientY - touchStartY.current;
    if (dy > 0) {
      setPullDistance(Math.min(82, dy * 0.45));
    }
  };

  const onTouchEnd = () => {
    if (pullDistance >= 58 && !isSyncing) {
      void handleSyncNow();
    }
    touchStartY.current = null;
    setPullDistance(0);
  };

  const filteredMovies = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    return snapshot.movies.filter((m) => {
      if (selectedLang !== "All" && m.language.toLowerCase() !== selectedLang.toLowerCase()) {
        return false;
      }
      if (q) {
        return `${m.title} ${m.language} ${m.verdict ?? ""} ${m.cast_summary ?? ""}`
          .toLowerCase()
          .includes(q);
      }
      return true;
    });
  }, [snapshot.movies, selectedLang, searchQuery]);

  const totalWorldwide = useMemo(
    () =>
      filteredMovies.reduce(
        (sum, m) => sum + (m.worldwide_gross_cr ?? m.india_gross_cr ?? m.india_net_cr),
        0
      ),
    [filteredMovies]
  );

  const lastUpdatedText = snapshot.last_updated_ist
    ? `${snapshot.last_updated_ist} (${formatRelativeTime(snapshot.last_updated)})`
    : snapshot.last_updated
      ? formatRelativeTime(snapshot.last_updated)
      : "Not synced yet";

  return (
    <div
      className="min-h-screen bg-[#090A0F] pb-24 text-zinc-100"
      onTouchStart={onTouchStart}
      onTouchMove={onTouchMove}
      onTouchEnd={onTouchEnd}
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
            {pullDistance >= 58 ? "Release to sync" : "Pull to refresh"}
          </span>
        </div>
      )}

      {/* Sticky Mobile Top Bar */}
      <header className="safe-top sticky top-0 z-30 border-b border-white/[0.07] bg-[#090A0F]/92 backdrop-blur-xl">
        <div className="mx-auto max-w-2xl px-4 pb-3">
          <div className="flex items-center justify-between gap-2">
            <BrandLogo />

            <div className="flex items-center gap-2">
              {updateInfo?.available && (
                <button
                  type="button"
                  onClick={() => setUpdateModalOpen(true)}
                  className="inline-flex items-center gap-1 rounded-full border border-emerald-500/40 bg-emerald-500/15 px-2.5 py-1.5 font-mono text-[10px] font-bold text-emerald-200"
                >
                  <Download className="h-3 w-3" />v{updateInfo.latest_version}
                </button>
              )}

              <button
                type="button"
                onClick={() => void handleSyncNow()}
                disabled={!inTauri || isSyncing}
                className="inline-flex h-9 items-center gap-1.5 rounded-full bg-amber-500 px-3.5 text-xs font-bold text-zinc-950 active:scale-95 disabled:opacity-60"
              >
                <RefreshCw className={`h-3.5 w-3.5 ${isSyncing ? "animate-spin" : ""}`} />
                {isSyncing ? `${syncProgress.percent}%` : "Sync Now"}
              </button>
            </div>
          </div>

          {/* Last Updated Timestamp Strip */}
          <div className="mt-2.5 flex items-center justify-between gap-2 text-[10px]">
            <span className="flex min-w-0 items-center gap-1.5 font-mono text-zinc-400">
              <Clock className="h-3 w-3 shrink-0 text-amber-400" />
              <span className="truncate">Last Updated: {lastUpdatedText}</span>
            </span>
            <span
              className={`shrink-0 rounded-full border px-2 py-0.5 font-mono text-[9px] font-semibold ${
                snapshot.is_offline_cache
                  ? "border-amber-500/35 bg-amber-500/10 text-amber-300"
                  : snapshot.config_status.supabase_read_configured
                    ? "border-emerald-500/35 bg-emerald-500/10 text-emerald-300"
                    : "border-zinc-700 bg-zinc-800/70 text-zinc-300"
              }`}
            >
              {snapshot.is_offline_cache
                ? "Cached"
                : snapshot.config_status.supabase_read_configured
                  ? "Live DB"
                  : "Local"}
            </span>
          </div>
        </div>
      </header>

      {/* Main Scrollable Feed */}
      <main className="mx-auto max-w-2xl space-y-3.5 px-4 pt-3.5">
        {!inTauri && (
          <div className="flex items-center gap-2.5 rounded-2xl border border-amber-500/35 bg-amber-500/10 px-3.5 py-2.5 text-[11px] text-amber-200">
            <WifiOff className="h-4 w-4 shrink-0" />
            <span>Preview mode — launch inside Tauri Android/Desktop shell to enable live Rust sync.</span>
          </div>
        )}

        {errorBanner && (
          <div className="flex items-start justify-between gap-2.5 rounded-2xl border border-rose-500/35 bg-rose-500/10 px-3.5 py-2.5 text-xs text-rose-200">
            <div className="flex items-start gap-2">
              <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0 text-rose-400" />
              <p className="text-[11px] leading-snug">{errorBanner.message}</p>
            </div>
            <button
              type="button"
              onClick={() => setErrorBanner(null)}
              className="rounded p-1 text-rose-300"
              aria-label="Dismiss error"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
        )}

        {/* Search Input */}
        <div className="relative">
          <Search className="pointer-events-none absolute left-3.5 top-1/2 h-4 w-4 -translate-y-1/2 text-zinc-500" />
          <input
            type="search"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            placeholder="Search movies, cast, verdict…"
            className="h-11 w-full rounded-2xl border border-white/[0.08] bg-[#0E1119] pl-10 pr-4 text-[13px] text-zinc-100 placeholder:text-zinc-500 focus:border-amber-500/40 focus:outline-none"
          />
        </div>

        {/* Language Filter Chips */}
        <div className="no-scrollbar flex gap-2 overflow-x-auto pb-0.5">
          {LANGUAGE_CHIPS.map((chip) => {
            const active = selectedLang === chip.id;
            return (
              <button
                key={chip.id}
                type="button"
                onClick={() => setSelectedLang(chip.id)}
                className={`shrink-0 rounded-full border px-3.5 py-1.5 text-xs font-semibold transition ${
                  active
                    ? "border-amber-500/50 bg-amber-500/15 text-amber-200"
                    : "border-white/[0.08] bg-[#0E1119] text-zinc-400"
                }`}
              >
                {chip.label}
              </button>
            );
          })}
        </div>

        {/* Compact Summary Row */}
        {snapshot.movies.length > 0 && (
          <div className="flex items-center justify-between rounded-2xl border border-white/[0.06] bg-[#0E1119]/75 px-4 py-2.5 text-xs">
            <span className="font-mono text-zinc-400 tabular-nums">
              {filteredMovies.length} releases
            </span>
            <span className="font-mono font-bold text-amber-300 tabular-nums">
              {formatCrores(totalWorldwide)} WW
            </span>
          </div>
        )}

        {/* Movie Feed Cards */}
        {loading ? (
          <div className="space-y-3">
            {Array.from({ length: 5 }).map((_, i) => (
              <div
                key={i}
                className="h-32 animate-pulse rounded-2xl border border-white/[0.05] bg-[#0E1119]"
              />
            ))}
          </div>
        ) : filteredMovies.length === 0 ? (
          <div className="flex flex-col items-center justify-center rounded-3xl border border-dashed border-white/10 bg-[#0E1119]/50 px-6 py-16 text-center">
            <Flame className="h-8 w-8 text-amber-400/75" />
            <h2 className="mt-3 font-display text-base font-bold text-zinc-100">
              {snapshot.movies.length === 0 ? "No Box Office Data Yet" : "No Matching Releases"}
            </h2>
            <p className="mt-1 max-w-xs text-xs text-zinc-400">
              {snapshot.movies.length === 0
                ? "Pull down or tap Sync Now to fetch the latest live theatrical box office collections."
                : "Try switching the language filter or clearing search."}
            </p>
            {snapshot.movies.length === 0 && inTauri && (
              <button
                type="button"
                onClick={() => void handleSyncNow()}
                className="mt-4 inline-flex items-center gap-2 rounded-2xl bg-amber-500 px-5 py-2.5 text-xs font-bold text-zinc-950"
              >
                <RefreshCw className="h-3.5 w-3.5" />
                Sync Now
              </button>
            )}
          </div>
        ) : (
          <div className="space-y-3">
            {filteredMovies.map((movie) => (
              <MovieCard key={movie.movie_slug} movie={movie} onSelect={setSelectedMovie} />
            ))}
          </div>
        )}
      </main>

      {/* Bottom Thumb Navigation Bar */}
      <nav className="safe-bottom fixed inset-x-0 bottom-0 z-30 border-t border-white/[0.08] bg-[#090A0F]/94 backdrop-blur-xl">
        <div className="mx-auto grid max-w-2xl grid-cols-3 px-4 pt-2">
          <NavButton
            active={!syncSheetOpen && !settingsOpen}
            icon={<Flame className="h-5 w-5" />}
            label="Live"
            onClick={() => {
              setSyncSheetOpen(false);
              setSettingsOpen(false);
            }}
          />
          <NavButton
            active={syncSheetOpen}
            icon={<Activity className="h-5 w-5" />}
            label={isSyncing ? `${syncProgress.percent}%` : "Sync"}
            onClick={() => {
              setSettingsOpen(false);
              setSyncSheetOpen(true);
            }}
          />
          <NavButton
            active={settingsOpen}
            badge={Boolean(updateInfo?.available)}
            icon={<Settings className="h-5 w-5" />}
            label="Settings"
            onClick={() => {
              setSyncSheetOpen(false);
              setSettingsOpen(true);
            }}
          />
        </div>
      </nav>

      {/* Modals & Sheets */}
      <MovieDetailSheet movie={selectedMovie} onClose={() => setSelectedMovie(null)} />

      <SyncStatusSheet
        open={syncSheetOpen}
        logs={logs}
        progress={syncProgress}
        isSyncing={isSyncing}
        onSyncNow={() => void handleSyncNow()}
        onCancel={() => void handleCancelSync()}
        onClose={() => setSyncSheetOpen(false)}
      />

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
          setUpdateModalOpen(true);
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
        onClose={() => setUpdateModalOpen(false)}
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
        active ? "text-amber-300" : "text-zinc-500"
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
