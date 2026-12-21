export interface DailyCollectionEntry {
  day: number;
  date: string | null;
  india_net_cr: number;
  change_pct: number | null;
  shows: number | null;
  occupancy_pct: number | null;
}

export interface MovieRecord {
  id?: string;
  movie_slug: string;
  title: string;
  language: string;
  original_language: string | null;
  release_date: string | null;
  tmdb_id: number | null;
  poster_url: string | null;
  backdrop_url: string | null;
  trailer_youtube_id: string | null;
  trailer_url: string | null;
  director: string | null;
  synopsis: string | null;
  cast_summary: string | null;
  budget_cr: number | null;
  india_net_cr: number;
  india_gross_cr: number | null;
  overseas_cr: number | null;
  worldwide_gross_cr: number | null;
  verdict: string | null;
  day_count: number;
  daily_breakdown: DailyCollectionEntry[];
  primary_source: string;
  source_urls: string[];
  variance_flag: boolean;
  manual_override: boolean;
  latest_shows: number | null;
  latest_occupancy_pct: number | null;
  last_scraped_at: string;
  last_updated: string | null;
  last_updated_ist: string | null;
}

export interface SupabaseSyncStats {
  upserted: number;
  daily_rows_synced: number;
  manual_override_locked: number;
  skipped_read_only: boolean;
  optional_columns_missing: string[];
}

export interface SyncReport {
  started_at: string;
  finished_at: string;
  finished_at_ist: string;
  duration_ms: number;
  trigger_mode: string;
  source_mode: string;
  status: string;
  listings_discovered: number;
  movies_scraped: number;
  scrape_errors: number;
  sync_stats: SupabaseSyncStats;
  warnings: string[];
  error_message: string | null;
}

export interface LastUpdatedInfo {
  last_updated_utc: string | null;
  last_updated_ist: string | null;
  cache_count: number;
}

export interface AppSettings {
  auto_refresh_minutes: number;
  languages: string[];
  max_movies: number;
  whitelabel_sources: boolean;
}

export interface ConfigStatus {
  supabase_read_configured: boolean;
  supabase_write_configured: boolean;
  supabase_host: string | null;
  app_version: string;
  platform: string;
}

export interface SyncLogEntry {
  timestamp: string;
  level: "info" | "warn" | "error" | "success" | string;
  stage: string;
  message: string;
}

export interface SyncProgressEvent {
  stage: string;
  message: string;
  current: number;
  total: number;
  percent: number;
}

export interface OttRelease {
  id?: string;
  slug: string;
  title: string;
  platform: string;
  expected_release_date: string | null;
  language: string | null;
  genre: string | null;
  poster_url: string | null;
  tmdb_id: number | null;
  trailer_url: string | null;
  trailer_youtube_id: string | null;
  last_updated: string | null;
}

export interface DashboardSnapshot {
  movies: MovieRecord[];
  ott_releases: OttRelease[];
  last_updated: string | null;
  last_updated_ist: string | null;
  last_report: SyncReport | null;
  recent_logs: SyncLogEntry[];
  settings: AppSettings;
  config_status: ConfigStatus;
  is_syncing: boolean;
  is_offline_cache: boolean;
  next_auto_refresh_at: string | null;
}

export interface UpdateInfo {
  available: boolean;
  current_version: string;
  latest_version: string;
  release_name: string | null;
  published_at: string | null;
  changelog: string;
  apk_name: string | null;
  apk_url: string | null;
  apk_size_bytes: number | null;
  apk_sha256: string | null;
  html_url: string | null;
  message: string | null;
}

export interface UpdateProgressEvent {
  stage: "downloading" | "verifying" | "installing" | "ready" | "error" | string;
  downloaded_bytes: number;
  total_bytes: number | null;
  percent: number;
  message: string;
}

export interface UiError {
  code: string;
  message: string;
  retryable: boolean;
}

export interface TrailerInfo {
  youtube_id: string | null;
  watch_url: string | null;
  embed_url: string | null;
  thumbnail_url: string | null;
  search_url: string;
  is_direct: boolean;
}
