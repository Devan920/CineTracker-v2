import { useEffect } from "react";
import { CheckCircle2, Download, RefreshCw, ShieldCheck, Sparkles, X } from "lucide-react";
import { formatBytesMb } from "../formatters";
import type { UpdateInfo, UpdateProgressEvent } from "../types";

interface UpdateModalProps {
  info: UpdateInfo | null;
  progress: UpdateProgressEvent | null;
  installing: boolean;
  error: string | null;
  onInstall: () => void;
  onClose: () => void;
}

export function UpdateModal({
  info,
  progress,
  installing,
  error,
  onInstall,
  onClose,
}: UpdateModalProps) {
  const isOpen = Boolean(info && info.available);

  useEffect(() => {
    if (!isOpen) return;
    const prevOverflow = document.body.style.overflow;
    document.body.style.overflow = "hidden";
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !installing) onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => {
      document.body.style.overflow = prevOverflow;
      window.removeEventListener("keydown", onKey);
    };
  }, [isOpen, installing, onClose]);

  if (!info || !info.available) return null;

  const isDone = progress?.stage === "ready";
  const pct = Math.min(100, Math.max(0, progress?.percent ?? 0));

  return (
    <div
      className="fixed inset-0 z-50 flex items-end justify-center bg-black/75 p-0 backdrop-blur-sm sm:items-center sm:p-4"
      onClick={installing ? undefined : onClose}
      role="dialog"
      aria-modal="true"
      aria-label="App update available"
    >
      <div
        className="animate-sheet-up safe-bottom w-full max-w-md overflow-hidden rounded-t-3xl border border-amber-500/30 bg-[#0E1119] shadow-2xl sm:rounded-3xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-start justify-between gap-3 border-b border-white/[0.07] p-5 pb-4">
          <div className="flex min-w-0 items-center gap-3">
            <div className="flex h-11 w-11 shrink-0 items-center justify-center rounded-2xl border border-amber-500/35 bg-amber-500/15 text-amber-300">
              <Sparkles className="h-5 w-5" />
            </div>
            <div className="min-w-0">
              <h2 className="font-display text-base font-bold text-zinc-50">
                Update Available
              </h2>
              <p className="mt-0.5 truncate font-mono text-xs text-amber-300 tabular-nums">
                v{info.current_version} → v{info.latest_version}
              </p>
            </div>
          </div>
          {!installing && (
            <button
              type="button"
              onClick={onClose}
              className="flex h-9 w-9 shrink-0 items-center justify-center rounded-full border border-white/10 text-zinc-300 hover:bg-white/10"
              aria-label="Dismiss update"
            >
              <X className="h-4 w-4" />
            </button>
          )}
        </div>

        <div className="space-y-4 p-5">
          <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] text-zinc-400">
            <span className="truncate">{info.apk_name ?? "Android APK Release"}</span>
            <span className="shrink-0 font-mono tabular-nums">{formatBytesMb(info.apk_size_bytes)}</span>
          </div>

          {info.apk_sha256 && (
            <div className="flex items-center gap-1.5 text-[10px] text-emerald-300">
              <ShieldCheck className="h-3.5 w-3.5 shrink-0" />
              <span>SHA-256 integrity verification enabled</span>
            </div>
          )}

          {/* Changelog rendered cleanly as plain text */}
          <div className="overscroll-contain max-h-44 overflow-y-auto rounded-2xl border border-white/[0.07] bg-[#090B12] p-3.5 text-xs leading-relaxed text-zinc-200 whitespace-pre-wrap">
            {info.changelog || "Performance improvements, bug fixes, and live tracker updates."}
          </div>

          {progress && (
            <div className="space-y-2 rounded-2xl border border-white/[0.07] bg-[#090B12] p-3.5">
              <div className="flex items-center justify-between gap-2 text-[11px]">
                <span className="flex min-w-0 items-center gap-1.5 font-medium text-zinc-200">
                  {isDone ? (
                    <CheckCircle2 className="h-3.5 w-3.5 shrink-0 text-emerald-400" />
                  ) : (
                    <RefreshCw className="h-3.5 w-3.5 shrink-0 animate-spin text-amber-400" />
                  )}
                  <span className="truncate">{progress.message}</span>
                </span>
                <span className="shrink-0 font-mono font-bold text-amber-300 tabular-nums">{pct}%</span>
              </div>
              <div className="h-2 w-full overflow-hidden rounded-full bg-zinc-800">
                <div
                  className={`h-full rounded-full transition-all duration-150 ${
                    isDone
                      ? "bg-emerald-400"
                      : "bg-gradient-to-r from-amber-500 to-emerald-400"
                  }`}
                  style={{ width: `${Math.max(4, pct)}%` }}
                />
              </div>
              {progress.downloaded_bytes > 0 && (
                <p className="font-mono text-[10px] text-zinc-400 tabular-nums">
                  {formatBytesMb(progress.downloaded_bytes)}
                  {progress.total_bytes ? ` / ${formatBytesMb(progress.total_bytes)}` : ""}
                </p>
              )}
            </div>
          )}

          {error && (
            <p className="rounded-xl border border-rose-500/35 bg-rose-500/10 px-3 py-2 text-xs text-rose-200">
              {error}
            </p>
          )}

          <div className="flex gap-2.5 pt-1">
            {!installing && (
              <button
                type="button"
                onClick={onClose}
                className="flex-1 whitespace-nowrap rounded-2xl border border-white/10 py-3 text-xs font-semibold text-zinc-300 active:scale-[0.98]"
              >
                Later
              </button>
            )}
            <button
              type="button"
              onClick={onInstall}
              disabled={installing}
              className="flex flex-[1.6] items-center justify-center gap-2 whitespace-nowrap rounded-2xl bg-gradient-to-r from-amber-500 to-amber-400 px-3 py-3 text-xs font-bold text-zinc-950 active:scale-[0.98] disabled:opacity-60"
            >
              {installing ? (
                <>
                  <RefreshCw className="h-4 w-4 shrink-0 animate-spin" />
                  {progress?.stage === "verifying" ? "Verifying…" : `Downloading ${pct}%`}
                </>
              ) : (
                <>
                  <Download className="h-4 w-4 shrink-0" />
                  {error ? "Retry Update" : "Update & Restart"}
                </>
              )}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
