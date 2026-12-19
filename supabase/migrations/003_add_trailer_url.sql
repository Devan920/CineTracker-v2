-- =============================================================================
-- Migration 003: Add optional trailer_url column to public.movies
-- Safe & idempotent to run multiple times.
-- =============================================================================

ALTER TABLE public.movies
    ADD COLUMN IF NOT EXISTS trailer_url TEXT;

DO $$
BEGIN
    IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'anon') THEN
        GRANT SELECT (trailer_url) ON TABLE public.movies TO anon;
    END IF;
END;
$$;

NOTIFY pgrst, 'reload schema';
