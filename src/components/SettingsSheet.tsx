import { useEffect, useState } from "react";
import { CheckCircle2, Cloud, Download, RefreshCw, ShieldAlert, X } from "lucide-react";
import { REFRESH_INTERVAL_OPTIONS, TRACKED_LANGUAGES } from "../formatters";
import type { AppSettings, ConfigStatus, UpdateInfo } from "../types";

interface SettingsSheetProps {
  open: boolean;
  settings: AppSettings;
  configStatus: ConfigStatus;
  updateStatus: UpdateInfo | null;
  checkingUpdate: boolean;
  updateError: string | null;
  onCheckUpdate: () => Promise<void>;
  onOpenUpdateModal: () => void;
  onSave: (next: AppSettings) => Promise<void>;
  onClose: () => void;
}

export function SettingsSheet({
  open,
  settings,
  configStatus,
  updateStatus,
  checkingUpdate,
  updateError,
  onCheckUpdate,
  onOpenUpdateModal,
  onSave,
  onClose,
}: SettingsSheetProps) {
  const [draft, setDraft] = useState<AppSettings>(settings);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    setDraft(settings);
  }, [settings, open]);

  if (!open) return null;

  const toggleLanguage = (lang: string) => {
    setDraft((prev) => {
      const exists = prev.languages.includes(lang);
      const next = exists ? prev.languages.filter((l) => l !== lang) : [...prev.languages, lang];
      return { ...prev, languages: next.length ? next : prev.languages };
    });
  };

  const handleSave = async () => {
    setSaving(true);
    try {
      await onSave(draft);
      onClose();
    } finally {
      setSaving(false);
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-end justify-center bg-black/75 backdrop-blur-sm sm:items-center sm:p-4"
      onClick={onClose}
      role="dialog"
      aria-modal="true"
      aria-label="Settings"
    >
      <div
        className="animate-sheet-up safe-bottom flex max-h-[88dvh] w-full max-w-lg flex-col overflow-hidden rounded-t-3xl border border-white/10 bg-[#0E1119] shadow-2xl sm:rounded-3xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-white/[0.07] px-5 py-4">
          <div>
            <h2 className="font-display text-base font-bold text-zinc-50">Settings</h2>
            <p className="font-mono text-[10px] text-zinc-500">
              v{configStatus.app_version} · {configStatus.platform}
            </p>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="flex h-9 w-9 items-center justify-center rounded-full border border-white/10 text-zinc-400"
            aria-label="Close settings"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="flex-1 space-y-5 overflow-y-auto p-5">
          {/* App Updates (OTA APK) */}
          <div className="rounded-2xl border border-white/[0.08] bg-[#090B12] p-4">
            <div className="flex items-center justify-between gap-3">
              <div>
                <p className="text-xs font-semibold text-zinc-100">App Updates (GitHub APK)</p>
                <p className="mt-0.5 font-mono text-[10px] text-zinc-500">
                  Current: v{configStatus.app_version}
                </p>
              </div>
              <button
                type="button"
                onClick={() => void onCheckUpdate()}
                disabled={checkingUpdate}
                className="inline-flex items-center gap-1.5 rounded-xl border border-amber-500/35 bg-amber-500/10 px-3 py-2 text-[11px] font-semibold text-amber-200 active:scale-[0.98] disabled:opacity-60"
              >
                <RefreshCw className={`h-3.5 w-3.5 ${checkingUpdate ? "animate-spin" : ""}`} />
                {checkingUpdate ? "Checking…" : "Check for Updates"}
              </button>
            </div>

            {updateStatus?.available && (
              <button
                type="button"
                onClick={onOpenUpdateModal}
                className="mt-3 flex w-full items-center justify-between rounded-xl border border-emerald-500/40 bg-emerald-500/15 px-3 py-2.5 text-left text-xs font-semibold text-emerald-200"
              >
                <span>v{updateStatus.latest_version} ready to install</span>
                <Download className="h-4 w-4" />
              </button>
            )}
            {updateStatus && !updateStatus.available && updateStatus.message && (
              <p className="mt-2.5 text-[11px] text-zinc-400">{updateStatus.message}</p>
            )}
            {updateError && (
              <p className="mt-2.5 text-[11px] text-rose-300">{updateError}</p>
            )}
          </div>

          {/* Supabase Connection Status */}
          <div className="flex items-center gap-3 rounded-2xl border border-white/[0.08] bg-[#090B12] p-4">
            {configStatus.supabase_read_configured ? (
              <CheckCircle2 className="h-4 w-4 shrink-0 text-emerald-400" />
            ) : (
              <ShieldAlert className="h-4 w-4 shrink-0 text-amber-400" />
            )}
            <div className="min-w-0">
              <p className="text-xs font-semibold text-zinc-100">
                {configStatus.supabase_write_configured
                  ? "Supabase Live (Read + Write)"
                  : configStatus.supabase_read_configured
                    ? "Supabase Cloud Sync (Read-Only)"
                    : "Offline Scraper Mode"}
              </p>
              <p className="truncate font-mono text-[10px] text-zinc-500">
                {configStatus.supabase_host ?? "No cloud URL configured — using local cache & live scrape"}
              </p>
            </div>
            <Cloud className="ml-auto h-4 w-4 shrink-0 text-zinc-600" />
          </div>

          {/* Background Auto-Refresh */}
          <div>
            <p className="text-xs font-semibold text-zinc-200">Background Auto-Refresh</p>
            <p className="mt-0.5 text-[11px] text-zinc-500">
              Fetches fresh box office data automatically while the app is open
            </p>
            <div className="mt-2.5 grid grid-cols-4 gap-2">
              {REFRESH_INTERVAL_OPTIONS.map((opt) => {
                const active = draft.auto_refresh_minutes === opt.minutes;
                return (
                  <button
                    key={opt.minutes}
                    type="button"
                    onClick={() => setDraft((p) => ({ ...p, auto_refresh_minutes: opt.minutes }))}
                    className={`rounded-xl border py-2.5 font-mono text-xs font-semibold transition ${
                      active
                        ? "border-emerald-500/50 bg-emerald-500/15 text-emerald-300"
                        : "border-white/10 bg-white/[0.03] text-zinc-400"
                    }`}
                  >
                    {opt.label}
                  </button>
                );
              })}
            </div>
          </div>

          {/* Tracked Languages */}
          <div>
            <p className="text-xs font-semibold text-zinc-200">On-Device Scrape Feeds</p>
            <div className="mt-2 flex flex-wrap gap-2">
              {TRACKED_LANGUAGES.map((lang) => {
                const active = draft.languages.includes(lang);
                return (
                  <button
                    key={lang}
                    type="button"
                    onClick={() => toggleLanguage(lang)}
                    className={`rounded-full border px-3 py-1.5 text-xs font-medium ${
                      active
                        ? "border-amber-500/50 bg-amber-500/15 text-amber-200"
                        : "border-white/10 bg-white/[0.03] text-zinc-400"
                    }`}
                  >
                    {lang}
                  </button>
                );
              })}
            </div>
          </div>
        </div>

        <div className="flex gap-2.5 border-t border-white/[0.07] bg-[#090B12] p-4">
          <button
            type="button"
            onClick={onClose}
            className="flex-1 rounded-2xl border border-white/10 py-3 text-xs font-semibold text-zinc-300"
          >
            Cancel
          </button>
          <button
            type="button"
            onClick={() => void handleSave()}
            disabled={saving}
            className="flex-1 rounded-2xl bg-amber-500 py-3 text-xs font-bold text-zinc-950 disabled:opacity-60"
          >
            {saving ? "Saving…" : "Save"}
          </button>
        </div>
      </div>
    </div>
  );
}
