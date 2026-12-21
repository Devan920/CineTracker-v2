import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppSettings,
  DashboardSnapshot,
  LastUpdatedInfo,
  MovieRecord,
  OttRelease,
  SyncLogEntry,
  SyncProgressEvent,
  SyncReport,
  TrailerInfo,
  UiError,
  UpdateInfo,
  UpdateProgressEvent,
} from "./types";
import { sanitizeHttpsUrl } from "./formatters";

export function devLog(...args: unknown[]): void {
  if (import.meta.env.DEV) {
    // eslint-disable-next-line no-console
    console.debug("[CineTracker]", ...args);
  }
}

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

export async function getOttReleases(): Promise<OttRelease[]> {
  return invoke<OttRelease[]>("get_ott_releases");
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

export async function lookupOfficialTrailer(
  title: string,
  releaseDate: string | null,
  tmdbId: number | null
): Promise<TrailerInfo | null> {
  if (!isTauriRuntime()) return null;
  try {
    return await invoke<TrailerInfo | null>("lookup_official_trailer", {
      title,
      releaseDate,
      tmdbId,
    });
  } catch (err) {
    devLog("TMDB trailer lookup skipped:", err);
    return null;
  }
}

/**
 * Optional browser-preview fetch strictly reading public `VITE_SUPABASE_URL` and
 * `VITE_SUPABASE_ANON_KEY` (never hardcoded keys) with `cache: "no-store"` and max 2 retries.
 */
export async function fetchPreviewSupabaseMovies(): Promise<MovieRecord[] | null> {
  const url = sanitizeHttpsUrl(import.meta.env.VITE_SUPABASE_URL as string | undefined);
  const anonKey = String(import.meta.env.VITE_SUPABASE_ANON_KEY ?? "").trim();
  if (!url || !anonKey) return null;

  const baseCols =
    "id,movie_slug,title,language,original_language,release_date,tmdb_id,poster_url,backdrop_url,trailer_youtube_id,trailer_url,cast_summary,budget_cr,india_net_cr,india_gross_cr,overseas_cr,worldwide_gross_cr,verdict,day_count,daily_breakdown,primary_source,variance_flag,manual_override,last_scraped_at,last_updated,last_updated_ist";
  const endpoint = `${url.replace(/\/+$/, "")}/rest/v1/movies?select=${baseCols}&order=last_scraped_at.desc.nullslast,release_date.desc.nullslast,worldwide_gross_cr.desc.nullslast&limit=250`;

  let lastErr: unknown;
  for (let attempt = 0; attempt <= 2; attempt++) {
    try {
      const resp = await fetch(endpoint, {
        method: "GET",
        cache: "no-store",
        headers: {
          apikey: anonKey,
          Authorization: `Bearer ${anonKey}`,
          "Cache-Control": "no-store, no-cache",
          Pragma: "no-cache",
        },
      });
      if (!resp.ok) {
        if ((resp.status >= 500 || resp.status === 429) && attempt < 2) {
          await new Promise((r) => setTimeout(r, 400 * 2 ** attempt));
          continue;
        }
        throw new Error(`Supabase preview fetch failed (HTTP ${resp.status})`);
      }
      const rows = (await resp.json()) as MovieRecord[];
      devLog(`Loaded ${rows.length} live preview movies from Supabase`);
      return Array.isArray(rows) ? rows : [];
    } catch (err) {
      lastErr = err;
      if (attempt < 2) {
        await new Promise((r) => setTimeout(r, 400 * 2 ** attempt));
        continue;
      }
    }
  }
  throw lastErr instanceof Error ? lastErr : new Error("Failed to fetch live Supabase movies");
}

/**
 * Optional browser-preview fetch for live `public.ott_releases` using only public
 * `VITE_SUPABASE_URL` / `VITE_SUPABASE_ANON_KEY`. Returns `[]` cleanly if absent.
 */
export async function fetchPreviewOttReleases(): Promise<OttRelease[]> {
  const url = sanitizeHttpsUrl(import.meta.env.VITE_SUPABASE_URL as string | undefined);
  const anonKey = String(import.meta.env.VITE_SUPABASE_ANON_KEY ?? "").trim();
  if (!url || !anonKey) return [];

  const cols =
    "id,slug,title,platform,expected_release_date,language,genre,poster_url,tmdb_id,trailer_url,trailer_youtube_id,last_updated";
  const endpoint = `${url.replace(/\/+$/, "")}/rest/v1/ott_releases?select=${cols}&order=expected_release_date.desc.nullslast,last_updated.desc.nullslast,title.asc&limit=24`;
  try {
    const resp = await fetch(endpoint, {
      method: "GET",
      cache: "no-store",
      headers: {
        apikey: anonKey,
        Authorization: `Bearer ${anonKey}`,
        "Cache-Control": "no-store, no-cache",
        Pragma: "no-cache",
      },
    });
    if (!resp.ok) return [];
    const rows = (await resp.json()) as OttRelease[];
    return Array.isArray(rows) ? rows : [];
  } catch (err) {
    devLog("Preview OTT fetch skipped:", err);
    return [];
  }
}

export async function openExternalUrl(url: string): Promise<void> {
  const safe = sanitizeHttpsUrl(url);
  if (!safe) {
    throw new Error("Blocked unsafe non-HTTPS URL");
  }
  if (!isTauriRuntime()) {
    window.open(safe, "_blank", "noopener,noreferrer");
    return;
  }
  await invoke<void>("open_external_url", { url: safe });
}

export async function subscribeAppEvents(handlers: {
  onLog?: (entry: SyncLogEntry) => void;
  onSyncProgress?: (event: SyncProgressEvent) => void;
  onDataUpdated: (snapshot: DashboardSnapshot) => void;
  onSyncComplete: (snapshot: DashboardSnapshot) => void;
  onUpdateAvailable: (info: UpdateInfo) => void;
  onUpdateProgress: (event: UpdateProgressEvent) => void;
}): Promise<() => void> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  const tasks: Promise<UnlistenFn>[] = [
    listen<DashboardSnapshot>("data://updated", (e) => handlers.onDataUpdated(e.payload)),
    listen<DashboardSnapshot>("sync://complete", (e) => handlers.onSyncComplete(e.payload)),
    listen<UpdateInfo>("updater://available", (e) => handlers.onUpdateAvailable(e.payload)),
    listen<UpdateProgressEvent>("updater://progress", (e) => handlers.onUpdateProgress(e.payload)),
  ];
  if (handlers.onLog) {
    const fn = handlers.onLog;
    tasks.push(listen<SyncLogEntry>("sync://log", (e) => fn(e.payload)));
  }
  if (handlers.onSyncProgress) {
    const fn = handlers.onSyncProgress;
    tasks.push(listen<SyncProgressEvent>("sync://progress", (e) => fn(e.payload)));
  }
  const unlisteners: UnlistenFn[] = await Promise.all(tasks);
  return () => {
    for (const fn of unlisteners) fn();
  };
}
