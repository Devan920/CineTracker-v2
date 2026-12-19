-- =============================================================================
-- Migration 002: CineTracker-v2 Mobile Schema, Indexes & Hardened Read-Only RLS
-- Idempotent & safe to execute multiple times in Supabase SQL Editor.
-- Compatible with existing scraper/database/schema.sql AND fresh projects.
-- =============================================================================

CREATE EXTENSION IF NOT EXISTS pgcrypto;

-- 1. Automatic updated_at maintenance trigger
CREATE OR REPLACE FUNCTION public.set_updated_at()
RETURNS TRIGGER
LANGUAGE plpgsql
AS $$
BEGIN
    NEW.updated_at = NOW();
    RETURN NEW;
END;
$$;

-- 2. Master movies table
CREATE TABLE IF NOT EXISTS public.movies (
    id                      UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    movie_slug              TEXT NOT NULL UNIQUE,
    title                   TEXT NOT NULL,
    language                TEXT NOT NULL,
    original_language       TEXT,
    release_date            DATE,
    tmdb_id                 BIGINT,
    poster_url              TEXT,
    backdrop_url            TEXT,
    trailer_youtube_id      TEXT,
    trailer_url             TEXT,
    director                TEXT,
    synopsis                TEXT,
    cast_summary            TEXT,
    budget_cr               NUMERIC(12, 4) CHECK (budget_cr IS NULL OR budget_cr >= 0),
    india_net_cr            NUMERIC(12, 4) NOT NULL DEFAULT 0 CHECK (india_net_cr >= 0),
    india_gross_cr          NUMERIC(12, 4) CHECK (india_gross_cr IS NULL OR india_gross_cr >= 0),
    overseas_cr             NUMERIC(12, 4) CHECK (overseas_cr IS NULL OR overseas_cr >= 0),
    worldwide_gross_cr      NUMERIC(12, 4) CHECK (worldwide_gross_cr IS NULL OR worldwide_gross_cr >= 0),
    verdict                 TEXT,
    day_count               INTEGER NOT NULL DEFAULT 0 CHECK (day_count >= 0),
    daily_breakdown         JSONB NOT NULL DEFAULT '[]'::jsonb,
    primary_source          TEXT NOT NULL DEFAULT 'cinetracker_bo',
    source_urls             TEXT[] NOT NULL DEFAULT '{}'::text[],
    variance_flag           BOOLEAN NOT NULL DEFAULT FALSE,
    manual_override         BOOLEAN NOT NULL DEFAULT FALSE,
    latest_shows            INTEGER CHECK (latest_shows IS NULL OR latest_shows >= 0),
    latest_occupancy_pct    NUMERIC(5, 2) CHECK (latest_occupancy_pct IS NULL OR (latest_occupancy_pct >= 0 AND latest_occupancy_pct <= 100)),
    last_scraped_at         TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    last_updated            TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    last_updated_ist        TEXT,
    created_at              TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at              TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- Additive upgrades for existing CineTracker tables
ALTER TABLE public.movies
    ADD COLUMN IF NOT EXISTS last_updated TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    ADD COLUMN IF NOT EXISTS last_updated_ist TEXT,
    ADD COLUMN IF NOT EXISTS latest_occupancy_pct NUMERIC(5, 2),
    ADD COLUMN IF NOT EXISTS latest_shows INTEGER,
    ADD COLUMN IF NOT EXISTS trailer_youtube_id TEXT,
    ADD COLUMN IF NOT EXISTS trailer_url TEXT,
    ADD COLUMN IF NOT EXISTS director TEXT,
    ADD COLUMN IF NOT EXISTS synopsis TEXT;

UPDATE public.movies
SET last_updated = COALESCE(last_scraped_at, updated_at, NOW())
WHERE last_updated IS NULL;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conname = 'chk_movies_latest_occupancy_pct'
          AND conrelid = 'public.movies'::regclass
    ) THEN
        ALTER TABLE public.movies
            ADD CONSTRAINT chk_movies_latest_occupancy_pct
            CHECK (latest_occupancy_pct IS NULL OR (latest_occupancy_pct >= 0 AND latest_occupancy_pct <= 100));
    END IF;

    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conname = 'chk_movies_latest_shows'
          AND conrelid = 'public.movies'::regclass
    ) THEN
        ALTER TABLE public.movies
            ADD CONSTRAINT chk_movies_latest_shows
            CHECK (latest_shows IS NULL OR latest_shows >= 0);
    END IF;
END;
$$;

-- 3. Normalized day-wise collections table
CREATE TABLE IF NOT EXISTS public.daily_collections (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    movie_id            UUID NOT NULL REFERENCES public.movies(id) ON DELETE CASCADE,
    movie_slug          TEXT NOT NULL,
    day_number          INTEGER NOT NULL CHECK (day_number >= 0),
    collection_date     DATE,
    india_net_cr        NUMERIC(12, 4) NOT NULL DEFAULT 0 CHECK (india_net_cr >= 0),
    change_pct          NUMERIC(8, 2),
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_daily_collections_movie_day UNIQUE (movie_id, day_number)
);

-- 4. CI/CD sync audit log table (service_role write, authenticated read)
CREATE TABLE IF NOT EXISTS public.sync_runs (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    started_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    finished_at         TIMESTAMPTZ,
    trigger_mode        TEXT NOT NULL DEFAULT 'cli',
    status              TEXT NOT NULL DEFAULT 'running',
    movies_scraped      INTEGER NOT NULL DEFAULT 0,
    movies_upserted     INTEGER NOT NULL DEFAULT 0,
    daily_rows_synced   INTEGER NOT NULL DEFAULT 0,
    manual_locked       INTEGER NOT NULL DEFAULT 0,
    error_count         INTEGER NOT NULL DEFAULT 0,
    duration_ms         BIGINT,
    client_version      TEXT,
    summary             TEXT,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- 5. Performance indexes
CREATE INDEX IF NOT EXISTS idx_movies_slug ON public.movies (movie_slug);
CREATE INDEX IF NOT EXISTS idx_movies_language ON public.movies (language);
CREATE INDEX IF NOT EXISTS idx_movies_worldwide_gross ON public.movies (worldwide_gross_cr DESC NULLS LAST);
CREATE INDEX IF NOT EXISTS idx_movies_india_net ON public.movies (india_net_cr DESC);
CREATE INDEX IF NOT EXISTS idx_movies_last_updated_desc ON public.movies (last_updated DESC);
CREATE INDEX IF NOT EXISTS idx_movies_release_date ON public.movies (release_date DESC NULLS LAST);
CREATE INDEX IF NOT EXISTS idx_daily_collections_movie_day ON public.daily_collections (movie_id, day_number);
CREATE INDEX IF NOT EXISTS idx_daily_collections_slug ON public.daily_collections (movie_slug);
CREATE INDEX IF NOT EXISTS idx_sync_runs_started_at_desc ON public.sync_runs (started_at DESC);

-- 6. Triggers
DROP TRIGGER IF EXISTS trg_movies_set_updated_at ON public.movies;
CREATE TRIGGER trg_movies_set_updated_at
    BEFORE UPDATE ON public.movies
    FOR EACH ROW
    EXECUTE FUNCTION public.set_updated_at();

DROP TRIGGER IF EXISTS trg_daily_collections_set_updated_at ON public.daily_collections;
CREATE TRIGGER trg_daily_collections_set_updated_at
    BEFORE UPDATE ON public.daily_collections
    FOR EACH ROW
    EXECUTE FUNCTION public.set_updated_at();

-- 7. Strict Column-Level Grants & Row Level Security (Read-only for Android app `anon` key)
ALTER TABLE public.movies ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.daily_collections ENABLE ROW LEVEL SECURITY;
ALTER TABLE public.sync_runs ENABLE ROW LEVEL SECURITY;

REVOKE ALL ON TABLE public.movies FROM PUBLIC, anon, authenticated;
GRANT SELECT (
    id,
    movie_slug,
    title,
    language,
    original_language,
    release_date,
    tmdb_id,
    poster_url,
    backdrop_url,
    trailer_youtube_id,
    trailer_url,
    director,
    synopsis,
    cast_summary,
    budget_cr,
    india_net_cr,
    india_gross_cr,
    overseas_cr,
    worldwide_gross_cr,
    verdict,
    day_count,
    daily_breakdown,
    primary_source,
    variance_flag,
    manual_override,
    latest_shows,
    latest_occupancy_pct,
    last_scraped_at,
    last_updated,
    last_updated_ist,
    created_at,
    updated_at
) ON TABLE public.movies TO anon;
GRANT SELECT, INSERT, UPDATE, DELETE ON TABLE public.movies TO authenticated, service_role;

REVOKE ALL ON TABLE public.daily_collections FROM PUBLIC, anon, authenticated;
GRANT SELECT ON TABLE public.daily_collections TO anon;
GRANT SELECT, INSERT, UPDATE, DELETE ON TABLE public.daily_collections TO authenticated, service_role;

REVOKE ALL ON TABLE public.sync_runs FROM PUBLIC, anon, authenticated;
GRANT SELECT ON TABLE public.sync_runs TO authenticated;
GRANT ALL ON TABLE public.sync_runs TO service_role;

-- Policies: Movies (anon/authenticated read-only; service_role full write via CI)
DROP POLICY IF EXISTS "Allow public read access on movies" ON public.movies;
CREATE POLICY "Allow public read access on movies"
    ON public.movies FOR SELECT TO anon, authenticated USING (true);

DROP POLICY IF EXISTS "Allow service_role full access on movies" ON public.movies;
CREATE POLICY "Allow service_role full access on movies"
    ON public.movies FOR ALL TO service_role USING (true) WITH CHECK (true);

-- Policies: Daily collections
DROP POLICY IF EXISTS "Allow public read access on daily_collections" ON public.daily_collections;
CREATE POLICY "Allow public read access on daily_collections"
    ON public.daily_collections FOR SELECT TO anon, authenticated USING (true);

DROP POLICY IF EXISTS "Allow service_role full access on daily_collections" ON public.daily_collections;
CREATE POLICY "Allow service_role full access on daily_collections"
    ON public.daily_collections FOR ALL TO service_role USING (true) WITH CHECK (true);

-- Policies: Sync runs audit log
DROP POLICY IF EXISTS "Allow authenticated read sync_runs" ON public.sync_runs;
CREATE POLICY "Allow authenticated read sync_runs"
    ON public.sync_runs FOR SELECT TO authenticated USING (auth.role() = 'authenticated');

DROP POLICY IF EXISTS "Allow service_role full access on sync_runs" ON public.sync_runs;
CREATE POLICY "Allow service_role full access on sync_runs"
    ON public.sync_runs FOR ALL TO service_role USING (true) WITH CHECK (true);

-- Ensure Realtime publication includes movies
DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1
        FROM pg_publication_tables
        WHERE pubname = 'supabase_realtime'
          AND schemaname = 'public'
          AND tablename = 'movies'
    ) THEN
        ALTER PUBLICATION supabase_realtime ADD TABLE public.movies;
    END IF;
END;
$$;

NOTIFY pgrst, 'reload schema';
