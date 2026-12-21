-- =============================================================================
-- Migration 004: Add public.ott_releases table for live Coming Soon OTT feed
-- Safe & idempotent to run multiple times.
-- =============================================================================

CREATE TABLE IF NOT EXISTS public.ott_releases (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    slug TEXT NOT NULL UNIQUE,
    title TEXT NOT NULL,
    platform TEXT NOT NULL,
    expected_release_date DATE,
    language TEXT,
    genre TEXT,
    poster_url TEXT,
    tmdb_id BIGINT,
    trailer_url TEXT,
    trailer_youtube_id TEXT,
    last_updated TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_ott_releases_expected_date
    ON public.ott_releases (expected_release_date DESC NULLS LAST);

CREATE INDEX IF NOT EXISTS idx_ott_releases_platform
    ON public.ott_releases (platform);

ALTER TABLE public.ott_releases ENABLE ROW LEVEL SECURITY;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1
        FROM pg_policies
        WHERE schemaname = 'public'
          AND tablename = 'ott_releases'
          AND policyname = 'Public read ott_releases'
    ) THEN
        CREATE POLICY "Public read ott_releases"
            ON public.ott_releases
            FOR SELECT
            TO anon, authenticated
            USING (true);
    END IF;
END;
$$;

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'anon') THEN
        GRANT SELECT (
            id,
            slug,
            title,
            platform,
            expected_release_date,
            language,
            genre,
            poster_url,
            tmdb_id,
            trailer_url,
            trailer_youtube_id,
            last_updated
        ) ON TABLE public.ott_releases TO anon;
    END IF;
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'authenticated') THEN
        GRANT SELECT ON TABLE public.ott_releases TO authenticated;
    END IF;
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'service_role') THEN
        GRANT ALL ON TABLE public.ott_releases TO service_role;
    END IF;
END;
$$;

NOTIFY pgrst, 'reload schema';
