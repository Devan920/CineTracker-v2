import { useEffect, useState } from "react";
import {
  CheckCircle2,
  ChevronRight,
  Cloud,
  Database,
  Download,
  RefreshCw,
  ShieldCheck,
  Smartphone,
} from "lucide-react";
import { REFRESH_INTERVAL_OPTIONS, TRACKED_LANGUAGES } from "../formatters";
import { normalizeUiError, openExternalUrl } from "../tauriClient";
import type { AppSettings, ConfigStatus, LastUpdatedInfo, UpdateInfo } from "../types";

const DEVELOPER_GITHUB_REPO_URL = "https://github.com/Devan920/CineTracker-v2";

interface SettingsViewProps {
  settings: AppSettings;
  configStatus: ConfigStatus;
  lastUpdatedInfo: LastUpdatedInfo | null;
  fallbackLastUpdatedIst: string | null;
  cachedCount: number;
  isOffline: boolean;
  updateStatus: UpdateInfo | null;
  checkingUpdate: boolean;
  updateError: string | null;
  onCheckUpdate: () => Promise<void>;
  onOpenUpdateModal: () => void;
  onSaveSettings: (next: AppSettings) => Promise<boolean>;
}

export function SettingsView({
  settings,
  configStatus,
  lastUpdatedInfo,
  fallbackLastUpdatedIst,
  cachedCount,
  isOffline,
  updateStatus,
  checkingUpdate,
  updateError,
  onCheckUpdate,
  onOpenUpdateModal,
  onSaveSettings,
}: SettingsViewProps) {
  const [draft, setDraft] = useState<AppSettings>(settings);
  const [saving, setSaving] = useState(false);
  const [savedToast, setSavedToast] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [linkError, setLinkError] = useState<string | null>(null);

  const handleOpenGithub = async () => {
    setLinkError(null);
    try {
      await openExternalUrl(DEVELOPER_GITHUB_REPO_URL);
    } catch (err) {
      setLinkError(normalizeUiError(err).message);
    }
  };

  useEffect(() => {
    setDraft(settings);
  }, [settings]);

  const isDirty =
    draft.auto_refresh_minutes !== settings.auto_refresh_minutes ||
    draft.languages.length !== settings.languages.length ||
    draft.languages.some((l) => !settings.languages.includes(l));

  const toggleLanguage = (lang: string) => {
    setSavedToast(false);
    setDraft((prev) => {
      const exists = prev.languages.includes(lang);
      const next = exists ? prev.languages.filter((l) => l !== lang) : [...prev.languages, lang];
      return { ...prev, languages: next.length ? next : prev.languages };
    });
  };

  const handleSave = async () => {
    setSaving(true);
    setSaveError(null);
    setSavedToast(false);
    try {
      const ok = await onSaveSettings(draft);
      if (ok) {
        setSavedToast(true);
        window.setTimeout(() => setSavedToast(false), 2200);
      } else {
        setSaveError("Could not save preferences. Please try again.");
      }
    } finally {
      setSaving(false);
    }
  };

  const displayUpdated =
    lastUpdatedInfo?.last_updated_ist ??
    fallbackLastUpdatedIst ??
    lastUpdatedInfo?.last_updated_utc ??
    "Not synced yet";
  const displayCount = lastUpdatedInfo?.cache_count ?? cachedCount;

  return (
    <div className="space-y-5">
      {/* App & OTA Updates */}
      <section>
        <h2 className="mb-2 px-1 text-[11px] font-semibold uppercase tracking-[0.06em] text-[#A1A1AA]">
          Application &amp; Updates
        </h2>
        <div className="liquid-glass divide-y divide-white/[0.06] overflow-hidden rounded-2xl">
          <div className="flex items-center justify-between gap-3 px-4 py-3.5">
            <div className="flex min-w-0 items-center gap-3">
              <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-white/[0.06] text-zinc-200">
                <Smartphone className="h-4 w-4" />
              </div>
              <div className="min-w-0">
                <p className="text-[14px] font-medium text-[#F4F4F5]">CineTracker Version</p>
                <p className="text-[11px] text-[#A1A1AA] capitalize">{configStatus.platform} build</p>
              </div>
            </div>
            <span className="shrink-0 rounded-full border border-white/[0.1] bg-white/[0.05] px-2.5 py-0.5 text-[12px] font-semibold text-[#F4F4F5] tabular-nums">
              v{configStatus.app_version}
            </span>
          </div>

          <button
            type="button"
            onClick={() => void onCheckUpdate()}
            disabled={checkingUpdate}
            className="flex w-full items-center justify-between gap-3 px-4 py-3.5 text-left transition hover:bg-white/[0.03] active:bg-white/[0.05] disabled:opacity-60"
          >
            <div className="flex min-w-0 items-center gap-3">
              <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-[#10B981]/[0.14] text-emerald-300">
                <RefreshCw className={`h-4 w-4 ${checkingUpdate ? "animate-spin" : ""}`} />
              </div>
              <div className="min-w-0">
                <p className="text-[14px] font-medium text-[#F4F4F5]">
                  {checkingUpdate ? "Checking GitHub Releases…" : "Check for Updates"}
                </p>
                <p className="truncate text-[11px] text-[#A1A1AA]">
                  {updateError
                    ? updateError
                    : updateStatus?.available
                      ? `Version ${updateStatus.latest_version} ready to install`
                      : updateStatus?.message ?? "OTA APK delivery via GitHub Releases"}
                </p>
              </div>
            </div>
            <ChevronRight className="h-4 w-4 shrink-0 text-[#A1A1AA]" />
          </button>

          {updateStatus?.available && (
            <button
              type="button"
              onClick={onOpenUpdateModal}
              className="flex w-full items-center justify-between gap-3 bg-[#10B981]/[0.08] px-4 py-3 text-left transition hover:bg-[#10B981]/[0.13]"
            >
              <span className="flex items-center gap-2 text-[13px] font-semibold text-emerald-300">
                <Download className="h-4 w-4 shrink-0" />
                Install v{updateStatus.latest_version}
              </span>
              <span className="text-[11px] font-medium text-emerald-200/80">Open</span>
            </button>
          )}
        </div>
      </section>

      {/* Data & Cache Info */}
      <section>
        <h2 className="mb-2 px-1 text-[11px] font-semibold uppercase tracking-[0.06em] text-[#A1A1AA]">
          Data &amp; Cache
        </h2>
        <div className="liquid-glass divide-y divide-white/[0.06] overflow-hidden rounded-2xl">
          <div className="flex items-center justify-between gap-3 px-4 py-3.5">
            <div className="flex min-w-0 items-center gap-3">
              <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-white/[0.06] text-zinc-200">
                <Cloud className="h-4 w-4" />
              </div>
              <div className="min-w-0">
                <p className="text-[14px] font-medium text-[#F4F4F5]">Cloud Source</p>
                <p className="truncate text-[11px] text-[#A1A1AA]">
                  {configStatus.supabase_host ?? "Local cache & on-device feed"}
                </p>
              </div>
            </div>
            <span
              className={`inline-flex shrink-0 items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-[10px] font-semibold ${
                isOffline
                  ? "border-[#F59E0B]/30 bg-[#F59E0B]/[0.12] text-amber-300"
                  : configStatus.supabase_read_configured
                    ? "border-[#10B981]/30 bg-[#10B981]/[0.12] text-emerald-300"
                    : "border-white/[0.1] bg-white/[0.05] text-zinc-300"
              }`}
            >
              <ShieldCheck className="h-3 w-3" />
              {isOffline
                ? "Offline"
                : configStatus.supabase_write_configured
                  ? "Read / Write"
                  : configStatus.supabase_read_configured
                    ? "Read-Only"
                    : "Local"}
            </span>
          </div>

          <div className="flex items-center justify-between gap-3 px-4 py-3.5">
            <div className="flex min-w-0 items-center gap-3">
              <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-white/[0.06] text-zinc-200">
                <Database className="h-4 w-4" />
              </div>
              <div className="min-w-0">
                <p className="text-[14px] font-medium text-[#F4F4F5]">Offline Snapshot</p>
                <p className="truncate text-[11px] text-[#A1A1AA] tabular-nums">{displayUpdated}</p>
              </div>
            </div>
            <span className="shrink-0 text-[13px] font-semibold text-[#F4F4F5] tabular-nums">
              {displayCount} {displayCount === 1 ? "movie" : "movies"}
            </span>
          </div>
        </div>
      </section>

      {/* Auto-Refresh & Language Preferences */}
      <section>
        <h2 className="mb-2 px-1 text-[11px] font-semibold uppercase tracking-[0.06em] text-[#A1A1AA]">
          Preferences
        </h2>
        <div className="liquid-glass space-y-4 rounded-2xl p-4">
          <div>
            <p className="text-[14px] font-medium text-[#F4F4F5]">Background Auto-Refresh</p>
            <p className="mt-0.5 text-[11px] text-[#A1A1AA]">
              Refreshes live collections automatically while CineTracker is open
            </p>
            <div className="mt-3 grid grid-cols-4 gap-1.5 rounded-xl border border-white/[0.06] bg-black/30 p-1">
              {REFRESH_INTERVAL_OPTIONS.map((opt) => {
                const active = draft.auto_refresh_minutes === opt.minutes;
                return (
                  <button
                    key={opt.minutes}
                    type="button"
                    onClick={() => {
                      setSavedToast(false);
                      setDraft((p) => ({ ...p, auto_refresh_minutes: opt.minutes }));
                    }}
                    className={`rounded-lg py-2 text-[12px] font-semibold tabular-nums transition ${
                      active
                        ? "bg-[#F4F4F5] text-[#09090B] shadow-sm"
                        : "text-[#A1A1AA] hover:text-[#F4F4F5]"
                    }`}
                  >
                    {opt.label}
                  </button>
                );
              })}
            </div>
          </div>

          <div className="border-t border-white/[0.06] pt-4">
            <p className="text-[14px] font-medium text-[#F4F4F5]">Tracked Feed Languages</p>
            <p className="mt-0.5 text-[11px] text-[#A1A1AA]">
              Used when fetching live fallback data directly
            </p>
            <div className="mt-3 flex flex-wrap gap-2">
              {TRACKED_LANGUAGES.map((lang) => {
                const active = draft.languages.includes(lang);
                return (
                  <button
                    key={lang}
                    type="button"
                    onClick={() => toggleLanguage(lang)}
                    className={`rounded-full border px-3 py-1.5 text-[12px] font-medium transition ${
                      active
                        ? "border-white/20 bg-[#F4F4F5] text-[#09090B]"
                        : "border-white/[0.08] bg-white/[0.04] text-[#A1A1AA] hover:text-[#F4F4F5]"
                    }`}
                  >
                    {lang}
                  </button>
                );
              })}
            </div>
          </div>

          {(isDirty || savedToast || saveError) && (
            <div className="border-t border-white/[0.06] pt-3.5">
              {saveError && (
                <p className="mb-2.5 text-[12px] text-rose-300">{saveError}</p>
              )}
              {isDirty ? (
                <button
                  type="button"
                  onClick={() => void handleSave()}
                  disabled={saving}
                  className="w-full rounded-xl bg-[#10B981] py-2.5 text-[13px] font-semibold text-[#052e1e] transition active:scale-[0.99] disabled:opacity-60"
                >
                  {saving ? "Saving…" : "Save Changes"}
                </button>
              ) : savedToast ? (
                <p className="flex items-center justify-center gap-1.5 text-[12px] font-medium text-emerald-300">
                  <CheckCircle2 className="h-4 w-4" />
                  Preferences saved
                </p>
              ) : null}
            </div>
          )}
        </div>
      </section>

      {/* Developer Credits */}
      <section>
        <h2 className="mb-2 px-1 text-[11px] font-semibold uppercase tracking-[0.06em] text-[#A1A1AA]">
          Developer Credits
        </h2>
        <div className="liquid-glass-card divide-y divide-white/[0.06] overflow-hidden rounded-2xl">
          <div className="px-4 py-3.5">
            <p className="text-[11px] font-medium text-[#A1A1AA]">Developer</p>
            <p className="mt-0.5 text-[14px] font-semibold text-[#F4F4F5]">
              Devanarayanan V (Devu)
            </p>
          </div>
          <div className="px-4 py-3.5">
            <p className="text-[11px] font-medium text-[#A1A1AA]">GitHub Repository</p>
            <button
              type="button"
              onClick={() => void handleOpenGithub()}
              className="mt-0.5 block w-full break-all text-left text-[13px] font-medium text-emerald-300 underline decoration-emerald-300/35 underline-offset-2 transition hover:text-emerald-200"
            >
              https://github.com/Devan920/CineTracker-v2
            </button>
            {linkError && <p className="mt-1.5 text-[11px] text-rose-300">{linkError}</p>}
          </div>
        </div>
      </section>
    </div>
  );
}
