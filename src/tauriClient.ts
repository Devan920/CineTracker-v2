import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppSettings,
  DashboardSnapshot,
  LastUpdatedInfo,
  SyncLogEntry,
  SyncProgressEvent,
  SyncReport,
  UiError,
  UpdateInfo,
  UpdateProgressEvent,
} from "./types";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function normalizeUiError(err: unknown): UiError {
  if (err && typeof err === "object" && "message" in err && "code" in err) {
    const e = err as Partial<UiError>;
    return {
      code: String(e.code ?? "UNKNOWN_ERROR"),
      message: String(e.message ?? "Unexpected error"),
      retryable: Boolean(e.retryable),
    };
  }
  if (err instanceof Error) {
    return { code: "RUNTIME_ERROR", message: err.message, retryable: false };
  }
  return { code: "UNKNOWN_ERROR", message: String(err), retryable: false };
}

export async function getBoxOfficeData(): Promise<DashboardSnapshot> {
  return invoke<DashboardSnapshot>("get_box_office_data");
}

export async function getLastUpdated(): Promise<LastUpdatedInfo> {
  return invoke<LastUpdatedInfo>("get_last_updated");
}

export async function syncNow(): Promise<SyncReport> {
  return invoke<SyncReport>("sync_now");
}

export async function cancelSync(): Promise<boolean> {
  return invoke<boolean>("cancel_sync");
}

export async function checkForUpdate(): Promise<UpdateInfo> {
  return invoke<UpdateInfo>("check_for_update");
}

export async function downloadAndInstallUpdate(): Promise<string> {
  return invoke<string>("download_and_install_update");
}

export async function updateSettings(settings: AppSettings): Promise<DashboardSnapshot> {
  return invoke<DashboardSnapshot>("update_settings", { settings });
}

export async function subscribeAppEvents(handlers: {
  onLog: (entry: SyncLogEntry) => void;
  onSyncProgress: (event: SyncProgressEvent) => void;
  onDataUpdated: (snapshot: DashboardSnapshot) => void;
  onSyncComplete: (snapshot: DashboardSnapshot) => void;
  onUpdateAvailable: (info: UpdateInfo) => void;
  onUpdateProgress: (event: UpdateProgressEvent) => void;
}): Promise<() => void> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  const unlisteners: UnlistenFn[] = await Promise.all([
    listen<SyncLogEntry>("sync://log", (e) => handlers.onLog(e.payload)),
    listen<SyncProgressEvent>("sync://progress", (e) => handlers.onSyncProgress(e.payload)),
    listen<DashboardSnapshot>("data://updated", (e) => handlers.onDataUpdated(e.payload)),
    listen<DashboardSnapshot>("sync://complete", (e) => handlers.onSyncComplete(e.payload)),
    listen<UpdateInfo>("updater://available", (e) => handlers.onUpdateAvailable(e.payload)),
    listen<UpdateProgressEvent>("updater://progress", (e) => handlers.onUpdateProgress(e.payload)),
  ]);
  return () => {
    for (const fn of unlisteners) fn();
  };
}
