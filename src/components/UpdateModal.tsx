import { useEffect } from "react";
import {
  CheckCircle2,
  Download,
  ExternalLink,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  X,
} from "lucide-react";
import { formatBytesMb } from "../formatters";
import type { UpdateInfo, UpdateProgressEvent } from "../types";

interface UpdateModalProps {
  info: UpdateInfo | null;
  progress: UpdateProgressEvent | null;
  installing: boolean;
  error: string | null;
  onInstall: () => void;
  onDownloadViaBrowser: (url: string) => void;
  onClose: () => void;
}

export function UpdateModal({
  info,
  progress,
  installing,
  error,
  onInstall,
  onDownloadViaBrowser,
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
  const browserUrl = info.apk_url ?? info.html_url;
  const hasError = Boolean(error);

  return (
    <div
      className="animate-fade-in fixed inset-0 z-50 flex items-end justify-center bg-black/70 p-0 backdrop-blur-md sm:items-center sm:p-4"
      onClick={installing ? undefined : onClose}
      role="dialog"
      aria-modal="true"
      aria-label="App update available"
    >
      <div
        className="liquid-glass-sheet animate-sheet-up safe-bottom w-full max-w-md overflow-hidden rounded-t-[24px] sm:rounded-[24px] sm:border"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex justify-center pt-2.5 sm:hidden">
          <div className="h-1 w-10 rounded-full bg-white/20" />
        </div>

        <div className="flex items-start justify-between gap-3 border-b border-white/[0.07] px-5 pt-4 pb-4">
          <div className="flex min-w-0 items-center gap-3">
            <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl border border-[#10B981]/30 bg-[#10B981]/[0.14] text-emerald-300">
              <Sparkles className="h-5 w-5" />
            </div>
            <div className="min-w-0">
              <h2 className="text-[16px] font-bold tracking-[-0.015em] text-[#F4F4F5]">
                Update Available
              </h2>
              <p className="mt-0.5 truncate text-[12px] font-medium text-emerald-300 tabular-nums">
                v{info.current_version} → v{info.latest_version}
              </p>
            </div>
          </div>
          {!installing && (
            <button
              type="button"
              onClick={onClose}
              className="flex h-8 w-8 shrink-0 items-center justify-center rounded-full border border-white/[0.1] bg-white/[0.05] text-zinc-300 hover:bg-white/[0.1]"
              aria-label="Dismiss update"
            >
              <X className="h-4 w-4" />
            </button>
          )}
        </div>

        <div className="space-y-3.5 p-5">
          <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] text-[#A1A1AA]">
            <span className="truncate">{info.apk_name ?? "Android APK Release"}</span>
            <span className="shrink-0 tabular-nums">{formatBytesMb(info.apk_size_bytes)}</span>
          </div>

          {info.apk_sha256 && (
            <div className="flex items-center gap-1.5 text-[11px] text-emerald-300">
              <ShieldCheck className="h-3.5 w-3.5 shrink-0" />
              <span>SHA-256 verification enabled</span>
            </div>
          )}

          <div className="overscroll-contain max-h-36 overflow-y-auto rounded-2xl border border-white/[0.07] bg-white/[0.03] p-3.5 text-[12px] leading-relaxed text-zinc-200 whitespace-pre-wrap">
            {info.changelog || "Performance improvements, refinements, and live box office fixes."}
          </div>

          {progress && (
            <div className="space-y-2 rounded-2xl border border-white/[0.07] bg-white/[0.03] p-3.5">
              <div className="flex items-center justify-between gap-2 text-[11px]">
                <span className="flex min-w-0 items-center gap-1.5 font-medium text-[#F4F4F5]">
                  {isDone ? (
                    <CheckCircle2 className="h-3.5 w-3.5 shrink-0 text-emerald-400" />
                  ) : (
                    <RefreshCw className="h-3.5 w-3.5 shrink-0 animate-spin text-emerald-300" />
                  )}
                  <span className="truncate">{progress.message}</span>
                </span>
                <span className="shrink-0 font-semibold text-emerald-300 tabular-nums">{pct}%</span>
              </div>
              <div className="h-1.5 w-full overflow-hidden rounded-full bg-white/[0.08]">
                <div
                  className="h-full rounded-full bg-[#10B981] transition-all duration-150"
                  style={{ width: `${Math.max(4, pct)}%` }}
                />
              </div>
              {progress.downloaded_bytes > 0 && (
                <p className="text-[10px] text-[#A1A1AA] tabular-nums">
                  {formatBytesMb(progress.downloaded_bytes)}
                  {progress.total_bytes ? ` / ${formatBytesMb(progress.total_bytes)}` : ""}
                </p>
              )}
            </div>
          )}

          {error && (
            <div className="overscroll-contain max-h-24 overflow-y-auto rounded-xl border border-rose-500/30 bg-rose-500/[0.1] px-3 py-2 text-[11px] leading-snug text-rose-200 break-words">
              {error}
            </div>
          )}

          {/* Primary & Bulletproof Fallback Actions */}
          <div className="space-y-2 pt-1">
            {hasError && browserUrl ? (
              <>
                <button
                  type="button"
                  onClick={() => onDownloadViaBrowser(browserUrl)}
                  className="flex w-full items-center justify-center gap-2 rounded-xl bg-[#10B981] px-4 py-3 text-[13px] font-semibold text-[#052e1e] shadow-[0_8px_24px_rgba(16,185,129,0.28)] active:scale-[0.98]"
                >
                  <ExternalLink className="h-4 w-4 shrink-0" />
                  Download via Browser (Recommended)
                </button>
                <div className="flex gap-2">
                  <button
                    type="button"
                    onClick={onClose}
                    disabled={installing}
                    className="flex-1 rounded-xl border border-white/[0.1] bg-white/[0.04] py-2.5 text-[12px] font-semibold text-zinc-200 active:scale-[0.98]"
                  >
                    Later
                  </button>
                  <button
                    type="button"
                    onClick={onInstall}
                    disabled={installing}
                    className="flex flex-[1.4] items-center justify-center gap-1.5 rounded-xl border border-white/[0.14] bg-white/[0.07] px-3 py-2.5 text-[12px] font-semibold text-[#F4F4F5] active:scale-[0.98] disabled:opacity-60"
                  >
                    <Download className="h-3.5 w-3.5 shrink-0" />
                    Retry In-App
                  </button>
                </div>
              </>
            ) : (
              <>
                <button
                  type="button"
                  onClick={onInstall}
                  disabled={installing}
                  className="flex w-full items-center justify-center gap-2 rounded-xl bg-[#F4F4F5] px-4 py-3 text-[13px] font-semibold text-[#09090B] active:scale-[0.98] disabled:opacity-60"
                >
                  {installing ? (
                    <>
                      <RefreshCw className="h-4 w-4 shrink-0 animate-spin" />
                      {progress?.stage === "verifying" ? "Verifying…" : `Downloading ${pct}%`}
                    </>
                  ) : (
                    <>
                      <Download className="h-4 w-4 shrink-0" />
                      Download &amp; Install
                    </>
                  )}
                </button>

                <div className="flex gap-2">
                  {!installing && (
                    <button
                      type="button"
                      onClick={onClose}
                      className="flex-1 rounded-xl border border-white/[0.1] bg-white/[0.04] py-2.5 text-[12px] font-semibold text-zinc-300 active:scale-[0.98]"
                    >
                      Later
                    </button>
                  )}
                  {browserUrl && (
                    <button
                      type="button"
                      onClick={() => onDownloadViaBrowser(browserUrl)}
                      className="flex flex-[1.5] items-center justify-center gap-1.5 rounded-xl border border-white/[0.1] bg-white/[0.05] px-3 py-2.5 text-[12px] font-medium text-zinc-100 hover:bg-white/[0.08] active:scale-[0.98]"
                    >
                      <ExternalLink className="h-3.5 w-3.5 shrink-0" />
                      Download via Browser
                    </button>
                  )}
                </div>
              </>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
