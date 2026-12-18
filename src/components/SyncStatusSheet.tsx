import { RefreshCw, Square, Terminal, X } from "lucide-react";
import { formatLogTime } from "../formatters";
import type { SyncLogEntry, SyncProgressEvent } from "../types";

interface SyncStatusSheetProps {
  open: boolean;
  logs: SyncLogEntry[];
  progress: SyncProgressEvent;
  isSyncing: boolean;
  onSyncNow: () => void;
  onCancel: () => void;
  onClose: () => void;
}

export function SyncStatusSheet({
  open,
  logs,
  progress,
  isSyncing,
  onSyncNow,
  onCancel,
  onClose,
}: SyncStatusSheetProps) {
  if (!open) return null;

  return (
    <div
      className="fixed inset-0 z-50 flex items-end justify-center bg-black/75 backdrop-blur-sm sm:items-center sm:p-4"
      onClick={onClose}
      role="dialog"
      aria-modal="true"
      aria-label="Sync activity"
    >
      <div
        className="animate-sheet-up safe-bottom flex max-h-[82dvh] w-full max-w-lg flex-col overflow-hidden rounded-t-3xl border border-white/10 bg-[#0E1119] shadow-2xl sm:rounded-3xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-white/[0.07] px-5 py-4">
          <div className="flex items-center gap-2.5">
            <Terminal className="h-4 w-4 text-amber-400" />
            <div>
              <h2 className="font-display text-base font-bold text-zinc-50">Sync Status</h2>
              <p className="font-mono text-[10px] text-zinc-400">{progress.message}</p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="flex h-9 w-9 items-center justify-center rounded-full border border-white/10 text-zinc-400"
            aria-label="Close sync panel"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="h-1 w-full bg-white/[0.05]">
          <div
            className={`h-full transition-all duration-200 ${
              progress.stage === "error"
                ? "bg-rose-500"
                : progress.stage === "done"
                  ? "bg-emerald-400"
                  : "bg-gradient-to-r from-amber-500 to-emerald-400"
            }`}
            style={{ width: `${isSyncing ? Math.max(5, progress.percent) : progress.percent}%` }}
          />
        </div>

        <div className="flex-1 space-y-1.5 overflow-y-auto bg-[#080A10] p-4 font-mono text-[11px]">
          {logs.length === 0 ? (
            <p className="py-10 text-center text-zinc-600">
              No sync events yet. Tap “Sync Now” to refresh live box office figures.
            </p>
          ) : (
            logs.slice().reverse().map((entry, idx) => {
              const color =
                entry.level === "error"
                  ? "text-rose-400"
                  : entry.level === "warn"
                    ? "text-amber-300"
                    : entry.level === "success"
                      ? "text-emerald-400"
                      : "text-sky-400";
              return (
                <div key={`${entry.timestamp}-${idx}`} className="flex gap-2 leading-relaxed">
                  <span className="shrink-0 text-zinc-600 tabular-nums">
                    {formatLogTime(entry.timestamp)}
                  </span>
                  <span className={`w-12 shrink-0 uppercase ${color}`}>{entry.level}</span>
                  <span className="min-w-0 break-words text-zinc-300">{entry.message}</span>
                </div>
              );
            })
          )}
        </div>

        <div className="border-t border-white/[0.07] bg-[#090B12] p-4">
          {isSyncing ? (
            <button
              type="button"
              onClick={onCancel}
              className="flex w-full items-center justify-center gap-2 rounded-2xl border border-rose-500/40 bg-rose-500/15 py-3 text-xs font-bold text-rose-200"
            >
              <Square className="h-3.5 w-3.5 fill-current" />
              Cancel Sync ({progress.percent}%)
            </button>
          ) : (
            <button
              type="button"
              onClick={onSyncNow}
              className="flex w-full items-center justify-center gap-2 rounded-2xl bg-amber-500 py-3 text-xs font-bold text-zinc-950"
            >
              <RefreshCw className="h-3.5 w-3.5" />
              Sync Now
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
