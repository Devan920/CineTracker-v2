# CineTracker-v2 — Native Android Box Office App (Rust + Tauri 2.0)

**CineTracker-v2** is an exclusively native **Android mobile application** powered by **Rust & Tauri 2.0 Mobile**, built for real-time Indian theatrical box office tracking (**Malayalam**, **Tamil**, and **Pan-India** releases), **Supabase** cloud sync, offline-first local caching, and automated **OTA signed APK delivery** via GitHub Releases.

> The standalone website (`web/`), FastAPI server (`api/`), and Docker hosting configs have been permanently retired.

---

## Download Latest Android APK

Get the latest signed release APK directly from GitHub Releases:
- **https://github.com/Devan920/CineTracker-v2/releases**

The app automatically checks GitHub Releases on launch (and via **Settings → Check for Updates**), displays the changelog, verifies the SHA-256 digest when provided, downloads the `.apk` with live progress, and launches the Android package installer intent via `FileProvider`.

---

## Architecture Overview

```text
.
├── .github/workflows/
│   ├── android_release.yml         # Push tag v* -> Build signed APK (ARM64 + ARMv7) -> GitHub Release
│   ├── data_sync.yml               # Every 2h cron -> Rust Sacnilk scraper -> Supabase upsert
│   └── scrape_pipeline.yml         # Preserved legacy Python scheduled workflow
├── src/                            # Mobile-first dark UI (React + TypeScript + Tailwind, safe-area insets)
│   ├── App.tsx                     # Sticky header, pull-to-refresh, language chips, search, bottom nav
│   └── components/                 # MovieCard (mini trend sparkline), MovieDetailSheet, UpdateModal, SettingsSheet, SyncStatusSheet
├── src-tauri/
│   ├── Cargo.toml                  # rustls+ring+webpki-roots (Android/Linux/Windows safe, no OpenSSL/CMake)
│   ├── tauri.conf.json             # App ID: com.cinetracker.app, CSP for Supabase & GitHub Releases
│   ├── android-config/             # REQUEST_INSTALL_PACKAGES, FileProvider XML, ApkInstaller.kt, patch script
│   └── src/
│       ├── lib.rs                  # Tauri 2.0 mobile entry point, startup hydration, auto-refresh loop, OTA check
│       ├── bin/sync.rs             # Headless CLI binary executed by .github/workflows/data_sync.yml
│       ├── models.rs               # Strongly typed serde structs
│       ├── scraper.rs              # Async reqwest + scraper (UA rotation, backoff retries, rate limiting, quicknews merge)
│       ├── supabase.rs             # Read-only anon client for APK + service_role upsert client for CI/CLI
│       ├── cache.rs                # Atomic offline-first local JSON snapshot cache
│       ├── updater.rs              # GitHub Releases semver check, streaming APK download, SHA-256 check, JNI installer trigger
│       ├── tls.rs                  # Pure-Rust rustls + ring TLS client builder
│       ├── normalizer.rs           # Crores/lakhs, occupancy, dates, verdicts, slugs & UTC/IST timestamps
│       ├── config.rs               # Security-separated public anon vs runtime-only service_role env config
│       ├── error.rs                # Typed AppError + structured UiError
│       └── commands.rs             # IPC: get_box_office_data, sync_now, check_for_update, download_and_install_update, get_last_updated
└── supabase/
    └── migrations/
        └── 002_mobile_sync_and_rls.sql  # Complete tables, indexes, UTC/IST stamps & read-only anon RLS
```

### Security Model
- **Distributed Android APKs never contain `SUPABASE_SERVICE_ROLE_KEY`.** Release builds only embed the optional public read-only `SUPABASE_URL` + `SUPABASE_ANON_KEY` (governed by strict read-only column-level RLS policies excluding `source_urls`).
- All privileged Supabase writes (`on_conflict=movie_slug` upserts) run in **`.github/workflows/data_sync.yml`** (or local dev CLI) using `SUPABASE_SERVICE_ROLE_KEY` from GitHub Secrets.
- On-device **Sync Now** pulls fresh cloud rows first when read-only Supabase is configured and gracefully falls back to direct on-device Sacnilk scraping + offline cache whenever needed.

---

## Required GitHub Repository Secrets

Add these under **GitHub Repo → Settings → Secrets and variables → Actions**:

| Secret | Used By | Purpose |
| --- | --- | --- |
| `SUPABASE_URL` | `data_sync.yml`, `android_release.yml` | Supabase project URL (`https://<id>.supabase.co`) |
| `SUPABASE_ANON_KEY` | `android_release.yml` | Public read-only anon key baked into APK (`CINETRACKER_PUBLIC_SUPABASE_ANON_KEY`) |
| `SUPABASE_SERVICE_ROLE_KEY` | `data_sync.yml` | Privileged write key for CI upserts (**never baked into APK**) |
| `ANDROID_KEYSTORE_BASE64` | `android_release.yml` | Base64-encoded `.jks` release signing keystore |
| `KEYSTORE_PASSWORD` | `android_release.yml` | Password for the `.jks` keystore |
| `KEY_ALIAS` | `android_release.yml` | Key alias inside the keystore |
| `KEY_PASSWORD` | `android_release.yml` | Password for the signing key alias |

*(Generate an Android release keystore once with `keytool -genkeypair -v -keystore cinetracker-release.jks -alias cinetracker -keyalg RSA -keysize 2048 -validity 10000` and encode to Base64 with `[Convert]::ToBase64String([IO.File]::ReadAllBytes("cinetracker-release.jks"))` on PowerShell or `base64 -w0 cinetracker-release.jks` on Linux/macOS.)*

---

## Supabase SQL Setup

Run [`supabase/migrations/002_mobile_sync_and_rls.sql`](supabase/migrations/002_mobile_sync_and_rls.sql) in the **Supabase SQL Editor**. It is idempotent and provisions `movies`, `daily_collections`, `sync_runs`, indexes, `last_updated` (UTC) + `last_updated_ist` (IST), triggers, and hardened read-only `anon` RLS policies.

---

## Local Verification & Release Commands

```powershell
# 1. Install minimal mobile UI dependencies & verify TypeScript/Vite build
npm install
npm run build

# 2. Run Rust unit tests & dry-run headless scraper (requires MSVC Build Tools on Windows)
cd src-tauri
cargo test
cargo run --bin cinetracker-sync -- --dry-run
cd ..

# 3. Optional local Android build (requires Android SDK, NDK 27, Java 17, Android Rust targets)
rustup target add aarch64-linux-android armv7-linux-androideabi
npx tauri android init --ci
bash src-tauri/android-config/apply_android_patches.sh
npx tauri android build --apk --ci --target aarch64 armv7

# 4. Tag & publish the first v1.0.0 signed APK via GitHub Actions
git tag v1.0.0
git push origin main --tags
```
