use std::path::Path;
use std::time::Duration;

use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, USER_AGENT};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use crate::error::{AppError, AppResult};
use crate::models::{UpdateInfo, UpdateProgressEvent};
use crate::tls::build_http_client;

pub const GITHUB_RELEASES_BASE_URL: &str = "https://github.com/Devan920/CineTracker-v2/releases";
pub const GITHUB_LATEST_MANIFEST_URL: &str =
    "https://github.com/Devan920/CineTracker-v2/releases/latest/download/latest.json";
pub const GITHUB_LATEST_PAGE_URL: &str =
    "https://github.com/Devan920/CineTracker-v2/releases/latest";
pub const GITHUB_LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/Devan920/CineTracker-v2/releases/latest";

const BUSY_UPDATE_SERVER_MSG: &str = "Update server is temporarily busy. Please try again later.";

#[derive(Debug, Deserialize)]
struct ReleaseManifest {
    version: String,
    tag_name: Option<String>,
    release_name: Option<String>,
    published_at: Option<String>,
    changelog: Option<String>,
    apk_name: Option<String>,
    apk_url: Option<String>,
    apk_size_bytes: Option<u64>,
    apk_sha256: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    published_at: Option<String>,
    html_url: Option<String>,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    size: Option<u64>,
    digest: Option<String>,
}

fn build_github_client(is_api: bool) -> AppResult<reqwest::Client> {
    let mut headers = HeaderMap::new();
    let ua = format!("CineTracker-v2-App/{}", env!("CARGO_PKG_VERSION"));
    headers.insert(
        USER_AGENT,
        HeaderValue::from_str(&ua)
            .unwrap_or_else(|_| HeaderValue::from_static("CineTracker-v2-App/1.0")),
    );
    let accept = if is_api {
        "application/vnd.github+json"
    } else {
        "application/json, */*"
    };
    headers.insert(ACCEPT, HeaderValue::from_static(accept));
    build_http_client(
        headers,
        Duration::from_secs(15),
        Duration::from_secs(240),
        10,
    )
}

fn friendly_http_error(status: reqwest::StatusCode) -> AppError {
    if status == reqwest::StatusCode::FORBIDDEN || status == reqwest::StatusCode::TOO_MANY_REQUESTS
    {
        return AppError::Updater(BUSY_UPDATE_SERVER_MSG.to_string());
    }
    AppError::Updater(format!(
        "Could not reach update server (HTTP {}). Please try again later.",
        status.as_u16()
    ))
}

fn extract_tag_from_release_url(url: &str) -> Option<String> {
    let without_frag = url.split('#').next().unwrap_or(url);
    let without_query = without_frag.split('?').next().unwrap_or(without_frag);
    let trimmed = without_query.trim_end_matches('/');
    let (_, tag) = trimmed.rsplit_once("/releases/tag/")?;
    let clean = tag.trim();
    if clean.is_empty() || clean.contains('/') {
        None
    } else {
        Some(clean.to_string())
    }
}

fn build_direct_apk_url(tag: &str, apk_name: &str) -> String {
    format!("{GITHUB_RELEASES_BASE_URL}/download/{tag}/{apk_name}")
}

fn normalize_sha256(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.strip_prefix("sha256:").unwrap_or(s).to_lowercase())
}

fn manifest_to_update_info(
    manifest: ReleaseManifest,
    current_raw: &str,
    current_ver: &Version,
) -> AppResult<UpdateInfo> {
    let tag_or_ver = manifest.tag_name.as_deref().unwrap_or(&manifest.version);
    let latest_ver = parse_semver(&manifest.version)
        .or_else(|| parse_semver(tag_or_ver))
        .ok_or_else(|| {
            AppError::Updater(format!(
                "Could not parse release manifest version '{}'",
                manifest.version
            ))
        })?;

    let tag = manifest
        .tag_name
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| format!("v{latest_ver}"));
    let apk_name = manifest
        .apk_name
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| format!("CineTracker-{tag}-android.apk"));
    let apk_url = manifest
        .apk_url
        .filter(|u| !u.trim().is_empty())
        .unwrap_or_else(|| build_direct_apk_url(&tag, &apk_name));

    let available = is_update_available(current_ver, &latest_ver);
    let message = if available {
        None
    } else {
        Some("You are running the latest version.".to_string())
    };

    Ok(UpdateInfo {
        available,
        current_version: current_raw.to_string(),
        latest_version: latest_ver.to_string(),
        release_name: manifest
            .release_name
            .or_else(|| Some(format!("CineTracker-v2 {tag}"))),
        published_at: manifest.published_at,
        changelog: manifest.changelog.unwrap_or_default().trim().to_string(),
        apk_name: Some(apk_name),
        apk_url: Some(apk_url),
        apk_size_bytes: manifest.apk_size_bytes,
        apk_sha256: normalize_sha256(manifest.apk_sha256.as_deref()),
        html_url: Some(format!("{GITHUB_RELEASES_BASE_URL}/tag/{tag}")),
        message,
    })
}

pub fn parse_semver(raw: &str) -> Option<Version> {
    let trimmed = raw.trim();
    let cleaned = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    Version::parse(cleaned).ok()
}

/// Strictly checks whether `latest` is newer than `current` (never `!=`).
pub fn is_update_available(current: &Version, latest: &Version) -> bool {
    latest > current
}

fn pick_apk_asset(assets: &[GithubAsset]) -> Option<&GithubAsset> {
    let apks: Vec<&GithubAsset> = assets
        .iter()
        .filter(|a| a.name.to_lowercase().ends_with(".apk"))
        .collect();
    if apks.is_empty() {
        return None;
    }
    apks.iter()
        .copied()
        .find(|a| {
            let n = a.name.to_lowercase();
            n.contains("universal") || n.contains("arm64") || n.contains("aarch64")
        })
        .or_else(|| Some(apks[0]))
}

/// Checks for updates without hitting unauthenticated GitHub REST API rate limits:
/// 1. Primary: direct `latest.json` release asset (`releases/latest/download/latest.json`).
/// 2. Secondary: HTTP redirect on `releases/latest` -> `/releases/tag/<tag>` direct APK URL.
/// 3. Final fallback: GitHub REST API with proper `User-Agent` & `Accept` headers.
pub async fn check_latest_release() -> AppResult<UpdateInfo> {
    let current_raw = env!("CARGO_PKG_VERSION");
    let current_ver = parse_semver(current_raw)
        .ok_or_else(|| AppError::Updater(format!("Invalid current version '{current_raw}'")))?;

    let web_client = build_github_client(false)?;

    // Tier 1: Direct static latest.json asset (no API rate limit, includes changelog + SHA-256).
    if let Some(info) = check_via_manifest(&web_client, current_raw, &current_ver).await {
        return Ok(info);
    }

    // Tier 2: GitHub web redirect to `/releases/tag/vX.Y.Z` (no API rate limit).
    if let Some(info) = check_via_redirect(&web_client, current_raw, &current_ver).await {
        return Ok(info);
    }

    // Tier 3: Authenticated-style header GitHub REST API fallback.
    check_via_github_api(current_raw, &current_ver).await
}

async fn check_via_manifest(
    client: &reqwest::Client,
    current_raw: &str,
    current_ver: &Version,
) -> Option<UpdateInfo> {
    let resp = client
        .get(GITHUB_LATEST_MANIFEST_URL)
        .header(reqwest::header::CACHE_CONTROL, "no-cache")
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let manifest: ReleaseManifest = resp.json().await.ok()?;
    manifest_to_update_info(manifest, current_raw, current_ver).ok()
}

async fn check_via_redirect(
    client: &reqwest::Client,
    current_raw: &str,
    current_ver: &Version,
) -> Option<UpdateInfo> {
    let resp = client
        .get(GITHUB_LATEST_PAGE_URL)
        .header(reqwest::header::CACHE_CONTROL, "no-cache")
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }

    let final_url = resp.url().as_str().to_string();
    drop(resp);

    let Some(tag) = extract_tag_from_release_url(&final_url) else {
        // GitHub redirects `/releases/latest` -> `/releases` when no public release exists.
        if final_url.trim_end_matches('/').ends_with("/releases") {
            return Some(UpdateInfo {
                available: false,
                current_version: current_raw.to_string(),
                latest_version: current_raw.to_string(),
                release_name: None,
                published_at: None,
                changelog: String::new(),
                apk_name: None,
                apk_url: None,
                apk_size_bytes: None,
                apk_sha256: None,
                html_url: Some(GITHUB_RELEASES_BASE_URL.to_string()),
                message: Some("No published GitHub releases yet.".to_string()),
            });
        }
        return None;
    };

    let latest_ver = parse_semver(&tag)?;
    let apk_name = format!("CineTracker-{tag}-android.apk");
    let apk_url = build_direct_apk_url(&tag, &apk_name);
    let available = is_update_available(current_ver, &latest_ver);

    let mut apk_size_bytes: Option<u64> = None;
    if available {
        if let Ok(head_resp) = client.head(&apk_url).send().await {
            if head_resp.status() == reqwest::StatusCode::NOT_FOUND {
                // Fall back to API tier in case an older release used a different APK filename.
                return None;
            }
            if head_resp.status().is_success() {
                apk_size_bytes = head_resp.content_length();
            }
        }
    }

    Some(UpdateInfo {
        available,
        current_version: current_raw.to_string(),
        latest_version: latest_ver.to_string(),
        release_name: Some(format!("CineTracker-v2 {tag}")),
        published_at: None,
        changelog: if available {
            format!("CineTracker-v2 {tag} is ready to install.")
        } else {
            String::new()
        },
        apk_name: Some(apk_name),
        apk_url: Some(apk_url),
        apk_size_bytes,
        apk_sha256: None,
        html_url: Some(format!("{GITHUB_RELEASES_BASE_URL}/tag/{tag}")),
        message: if available {
            None
        } else {
            Some("You are running the latest version.".to_string())
        },
    })
}

async fn check_via_github_api(current_raw: &str, current_ver: &Version) -> AppResult<UpdateInfo> {
    let client = build_github_client(true)?;
    let resp = client.get(GITHUB_LATEST_RELEASE_URL).send().await?;
    let status = resp.status();

    if status == reqwest::StatusCode::NOT_FOUND {
        return Ok(UpdateInfo {
            available: false,
            current_version: current_raw.to_string(),
            latest_version: current_raw.to_string(),
            release_name: None,
            published_at: None,
            changelog: String::new(),
            apk_name: None,
            apk_url: None,
            apk_size_bytes: None,
            apk_sha256: None,
            html_url: Some(GITHUB_RELEASES_BASE_URL.to_string()),
            message: Some("No published GitHub releases yet.".to_string()),
        });
    }

    if !status.is_success() {
        return Err(friendly_http_error(status));
    }

    let release: GithubRelease = resp.json().await?;
    let latest_ver = parse_semver(&release.tag_name).ok_or_else(|| {
        AppError::Updater(format!(
            "Could not parse release tag '{}' as semantic version",
            release.tag_name
        ))
    })?;

    let apk = pick_apk_asset(&release.assets);
    let apk_sha256 = normalize_sha256(apk.and_then(|a| a.digest.as_deref()));

    let newer_available = is_update_available(current_ver, &latest_ver);
    let available = newer_available && apk.is_some();
    let message = if newer_available && apk.is_none() {
        Some(format!(
            "Release {} found, but no .apk asset is attached yet.",
            release.tag_name
        ))
    } else if !available {
        Some("You are running the latest version.".to_string())
    } else {
        None
    };

    Ok(UpdateInfo {
        available,
        current_version: current_raw.to_string(),
        latest_version: latest_ver.to_string(),
        release_name: release.name,
        published_at: release.published_at,
        changelog: release.body.unwrap_or_default().trim().to_string(),
        apk_name: apk.map(|a| a.name.clone()),
        apk_url: apk.map(|a| a.browser_download_url.clone()),
        apk_size_bytes: apk.and_then(|a| a.size),
        apk_sha256,
        html_url: release.html_url,
        message,
    })
}

/// Downloads the APK asset with real streaming progress, verifies SHA-256 when provided
/// by GitHub Releases, and invokes the Android package installer intent via FileProvider.
pub async fn download_and_install_apk<FProg>(
    info: &UpdateInfo,
    cache_dir: &Path,
    on_progress: FProg,
) -> AppResult<String>
where
    FProg: Fn(UpdateProgressEvent),
{
    let apk_url = info
        .apk_url
        .as_deref()
        .ok_or_else(|| AppError::Updater("Release does not contain an APK download URL".into()))?;
    let safe_name = sanitize_filename(info.apk_name.as_deref().unwrap_or("CineTracker-update.apk"));

    let updates_dir = cache_dir.join("updates");
    tokio::fs::create_dir_all(&updates_dir).await.map_err(|e| {
        AppError::Updater(format!(
            "Could not create update folder '{}': {e}",
            updates_dir.display()
        ))
    })?;
    let apk_path = updates_dir.join(&safe_name);
    let tmp_path = updates_dir.join(format!("{safe_name}.part"));
    tracing::info!(
        "OTA download starting: url={apk_url} -> dest={}",
        apk_path.display()
    );

    let client = build_github_client(false)?;
    let mut resp = client.get(apk_url).send().await.map_err(|e| {
        let reason = if e.is_redirect() {
            "too many HTTP redirects"
        } else if e.is_timeout() {
            "connection timed out"
        } else if e.is_connect() {
            "network connection failed"
        } else {
            "request error"
        };
        tracing::error!("OTA download send failed ({reason}) for {apk_url}: {e}");
        AppError::Updater(format!(
            "Download failed ({reason}) for {apk_url}: {e}. Try Download via Browser."
        ))
    })?;

    let final_url = resp.url().as_str().to_string();
    let status = resp.status();
    tracing::info!(
        "OTA download response: HTTP {} from {final_url}",
        status.as_u16()
    );

    if !status.is_success() {
        let hint = if status == reqwest::StatusCode::FORBIDDEN
            || status == reqwest::StatusCode::TOO_MANY_REQUESTS
        {
            " — update server temporarily limited requests"
        } else {
            ""
        };
        tracing::error!(
            "OTA download HTTP error {} for {apk_url} (final={final_url})",
            status.as_u16()
        );
        return Err(AppError::Updater(format!(
            "Download failed (HTTP {}){hint} at {final_url}. Use Download via Browser to install directly.",
            status.as_u16()
        )));
    }

    if let Some(ct) = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
    {
        if ct.to_lowercase().contains("text/html") {
            tracing::error!("OTA download returned unexpected HTML ({ct}) from {final_url}");
            return Err(AppError::Updater(format!(
                "Server returned a web page ({ct}) instead of the APK from {final_url}. Use Download via Browser."
            )));
        }
    }

    let total_bytes = resp.content_length().or(info.apk_size_bytes);
    let mut file = tokio::fs::File::create(&tmp_path).await.map_err(|e| {
        AppError::Updater(format!(
            "Could not create temp file '{}': {e}",
            tmp_path.display()
        ))
    })?;
    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;

    on_progress(UpdateProgressEvent {
        stage: "downloading".to_string(),
        downloaded_bytes: 0,
        total_bytes,
        percent: 0,
        message: format!("Downloading {safe_name}…"),
    });

    let stream_res: AppResult<()> = async {
        while let Some(chunk) = resp.chunk().await.map_err(|e| {
            AppError::Updater(format!(
                "Download interrupted after {downloaded} bytes from {final_url}: {e}"
            ))
        })? {
            file.write_all(&chunk).await.map_err(|e| {
                AppError::Updater(format!(
                    "Failed writing APK to '{}': {e}",
                    tmp_path.display()
                ))
            })?;
            hasher.update(&chunk);
            downloaded += chunk.len() as u64;
            let percent = total_bytes
                .filter(|&t| t > 0)
                .map(|t| ((downloaded.saturating_mul(100)) / t).min(99) as u8)
                .unwrap_or(0);
            on_progress(UpdateProgressEvent {
                stage: "downloading".to_string(),
                downloaded_bytes: downloaded,
                total_bytes,
                percent,
                message: format!("Downloading {safe_name}…"),
            });
        }
        file.flush().await.map_err(|e| {
            AppError::Updater(format!(
                "Failed flushing APK file '{}': {e}",
                tmp_path.display()
            ))
        })?;
        Ok(())
    }
    .await;

    drop(file);
    if let Err(err) = stream_res {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        tracing::error!("OTA stream failed: {err}");
        return Err(err);
    }

    if downloaded == 0 {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(AppError::Updater(format!(
            "Downloaded APK was empty (0 bytes) from {final_url}. Use Download via Browser."
        )));
    }

    // Optional cryptographic integrity check against GitHub Releases SHA-256 digest.
    if let Some(expected_hex) = info.apk_sha256.as_deref() {
        on_progress(UpdateProgressEvent {
            stage: "verifying".to_string(),
            downloaded_bytes: downloaded,
            total_bytes: Some(downloaded),
            percent: 100,
            message: "Verifying SHA-256 checksum…".to_string(),
        });
        let actual_hex = hex::encode(hasher.finalize());
        if !actual_hex.eq_ignore_ascii_case(expected_hex) {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return Err(AppError::Updater(
                "APK checksum mismatch — download aborted for security".to_string(),
            ));
        }
    }

    if let Err(err) = tokio::fs::rename(&tmp_path, &apk_path).await {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(err.into());
    }

    on_progress(UpdateProgressEvent {
        stage: "installing".to_string(),
        downloaded_bytes: downloaded,
        total_bytes: Some(downloaded),
        percent: 100,
        message: "Launching Android package installer…".to_string(),
    });

    let apk_path_str = apk_path.to_string_lossy().to_string();
    trigger_android_installer(&apk_path_str)?;

    on_progress(UpdateProgressEvent {
        stage: "ready".to_string(),
        downloaded_bytes: downloaded,
        total_bytes: Some(downloaded),
        percent: 100,
        message: if cfg!(target_os = "android") {
            "Confirm installation in the Android prompt to update and restart.".to_string()
        } else {
            format!("APK downloaded to {apk_path_str} (install on an Android device).")
        },
    });

    Ok(apk_path_str)
}

fn sanitize_filename(raw: &str) -> String {
    let base = Path::new(raw)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("CineTracker-update.apk");
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.to_lowercase().ends_with(".apk") {
        cleaned
    } else {
        format!("{cleaned}.apk")
    }
}

#[cfg(target_os = "android")]
fn trigger_android_installer(apk_path: &str) -> AppResult<()> {
    use std::mem::ManuallyDrop;

    use jni::objects::{JClass, JObject, JString, JValue};
    use jni::JavaVM;

    let ctx_handle = ndk_context::android_context();
    let vm = unsafe { JavaVM::from_raw(ctx_handle.vm().cast()) }
        .map_err(|e| AppError::Updater(format!("Failed to access Android JVM: {e}")))?;
    let mut env = vm
        .attach_current_thread()
        .map_err(|e| AppError::Updater(format!("Failed to attach JVM thread: {e}")))?;

    // IMPORTANT: Never drop the borrowed global Context reference held by `ndk_context`.
    let context = ManuallyDrop::new(unsafe { JObject::from_raw(ctx_handle.context().cast()) });

    // Load app class through the Context's ClassLoader (FindClass on a Tokio thread only
    // searches the boot ClassLoader and fails with ClassNotFoundException on Android).
    let class_loader = env
        .call_method(
            &*context,
            "getClassLoader",
            "()Ljava/lang/ClassLoader;",
            &[],
        )
        .and_then(|v| v.l())
        .map_err(|e| AppError::Updater(format!("Failed to obtain app ClassLoader: {e}")))?;

    let class_name = env
        .new_string("com.cinetracker.app.ApkInstaller")
        .map_err(|e| AppError::Updater(format!("JNI class name error: {e}")))?;
    let class_name_obj = JObject::from(class_name);

    let class_obj = env
        .call_method(
            &class_loader,
            "loadClass",
            "(Ljava/lang/String;)Ljava/lang/Class;",
            &[JValue::Object(&class_name_obj)],
        )
        .and_then(|v| v.l())
        .map_err(|e| {
            AppError::Updater(format!(
                "ApkInstaller Kotlin bridge missing (run apply_android_patches.sh): {e}"
            ))
        })?;
    let class = JClass::from(class_obj);

    let path_jstr = env
        .new_string(apk_path)
        .map_err(|e| AppError::Updater(format!("JNI string error: {e}")))?;
    let path_obj = JObject::from(path_jstr);

    let res = env
        .call_static_method(
            &class,
            "installApk",
            "(Landroid/content/Context;Ljava/lang/String;)Ljava/lang/String;",
            &[JValue::Object(&*context), JValue::Object(&path_obj)],
        )
        .map_err(|e| {
            AppError::Updater(format!("ApkInstaller.installApk invocation failed: {e}"))
        })?;

    let status_obj = res
        .l()
        .map_err(|e| AppError::Updater(format!("Unexpected JNI return type: {e}")))?;
    let status_jstr = JString::from(status_obj);
    let status: String = env
        .get_string(&status_jstr)
        .map_err(|e| AppError::Updater(format!("Failed to read installer status string: {e}")))?
        .into();

    map_installer_status(&status)
}

#[cfg(any(target_os = "android", test))]
fn map_installer_status(status: &str) -> AppResult<()> {
    if status == "OK" {
        return Ok(());
    }
    if status == "PERMISSION_REQUIRED" || status.starts_with("PERMISSION_REQUIRED:") {
        return Err(AppError::Updater(
            "Install permission required: enable 'Install unknown apps' for CineTracker in Settings, then tap Retry Update."
                .to_string(),
        ));
    }
    if status == "FILE_MISSING" || status == "FILE_EMPTY" {
        return Err(AppError::Updater(
            "Downloaded APK file is missing or incomplete. Please tap Retry Update.".to_string(),
        ));
    }
    if status == "NO_INSTALLER_APP" {
        return Err(AppError::Updater(
            "No Android package installer was found to open the downloaded APK.".to_string(),
        ));
    }
    if let Some(detail) = status.strip_prefix("FILE_PROVIDER_ERROR:") {
        return Err(AppError::Updater(format!(
            "Could not grant installer access to the APK ({detail})."
        )));
    }
    if let Some(detail) = status.strip_prefix("INSTALL_ERROR:") {
        return Err(AppError::Updater(format!(
            "Failed to launch Android package installer ({detail})."
        )));
    }
    Err(AppError::Updater(format!(
        "Android installer returned an unexpected status: {status}"
    )))
}

#[cfg(not(target_os = "android"))]
fn trigger_android_installer(_apk_path: &str) -> AppResult<()> {
    // Non-Android preview hosts simply download & verify the APK without invoking intents.
    Ok(())
}

/// Opens a strictly validated `https://` URL via the Android native Intent system so YouTube
/// trailers and GitHub links open directly in their native app or browser.
#[cfg(target_os = "android")]
pub fn open_external_url(url: &str) -> AppResult<()> {
    use std::mem::ManuallyDrop;

    use jni::objects::{JClass, JObject, JValue};
    use jni::JavaVM;

    let trimmed = url.trim();
    let parsed = url::Url::parse(trimmed)
        .map_err(|_| AppError::Updater("Refused to open invalid URL".to_string()))?;
    if parsed.scheme() != "https" {
        return Err(AppError::Updater(
            "Refused to open non-HTTPS URL".to_string(),
        ));
    }

    let ctx_handle = ndk_context::android_context();
    let vm = unsafe { JavaVM::from_raw(ctx_handle.vm().cast()) }
        .map_err(|e| AppError::Updater(format!("Failed to access Android JVM: {e}")))?;
    let mut env = vm
        .attach_current_thread()
        .map_err(|e| AppError::Updater(format!("Failed to attach JVM thread: {e}")))?;

    let context = ManuallyDrop::new(unsafe { JObject::from_raw(ctx_handle.context().cast()) });
    let class_loader = env
        .call_method(
            &*context,
            "getClassLoader",
            "()Ljava/lang/ClassLoader;",
            &[],
        )
        .and_then(|v| v.l())
        .map_err(|e| AppError::Updater(format!("Failed to obtain app ClassLoader: {e}")))?;

    let class_name = env
        .new_string("com.cinetracker.app.ApkInstaller")
        .map_err(|e| AppError::Updater(format!("JNI class name error: {e}")))?;
    let class_name_obj = JObject::from(class_name);
    let class_obj = env
        .call_method(
            &class_loader,
            "loadClass",
            "(Ljava/lang/String;)Ljava/lang/Class;",
            &[JValue::Object(&class_name_obj)],
        )
        .and_then(|v| v.l())
        .map_err(|e| AppError::Updater(format!("ApkInstaller bridge missing: {e}")))?;
    let class = JClass::from(class_obj);

    let url_jstr = env
        .new_string(trimmed)
        .map_err(|e| AppError::Updater(format!("JNI string error: {e}")))?;
    let url_obj = JObject::from(url_jstr);

    let res = env
        .call_static_method(
            &class,
            "openExternalUrl",
            "(Landroid/content/Context;Ljava/lang/String;)Z",
            &[JValue::Object(&*context), JValue::Object(&url_obj)],
        )
        .map_err(|e| AppError::Updater(format!("openExternalUrl invocation failed: {e}")))?;

    let ok = res
        .z()
        .map_err(|e| AppError::Updater(format!("Unexpected JNI return type: {e}")))?;
    if !ok {
        return Err(AppError::Updater(
            "Could not open link — no compatible app found.".to_string(),
        ));
    }
    Ok(())
}

#[cfg(not(target_os = "android"))]
pub fn open_external_url(url: &str) -> AppResult<()> {
    let trimmed = url.trim();
    let parsed = url::Url::parse(trimmed)
        .map_err(|_| AppError::Updater("Refused to open invalid URL".to_string()))?;
    if parsed.scheme() != "https" {
        return Err(AppError::Updater(
            "Refused to open non-HTTPS URL".to_string(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semantic_versions_correctly() {
        let v100 = parse_semver("v1.0.0").unwrap();
        let v101 = parse_semver("v1.0.1").unwrap();
        let v101_plain = parse_semver(" 1.0.1 ").unwrap();
        let v102_upper = parse_semver("V1.0.2").unwrap();
        let v120 = parse_semver("1.2.0").unwrap();

        assert!(is_update_available(&v100, &v101));
        assert!(!is_update_available(&v101, &v101_plain));
        assert!(!is_update_available(&v101, &v100));
        assert!(is_update_available(&v101, &v102_upper));
        assert!(is_update_available(&v102_upper, &v120));
        assert!(parse_semver("not-a-version").is_none());
    }

    #[test]
    fn picks_preferred_universal_or_arm64_apk() {
        let assets = vec![
            GithubAsset {
                name: "CineTracker-x86_64.apk".into(),
                browser_download_url: "https://example.com/x86.apk".into(),
                size: Some(10),
                digest: None,
            },
            GithubAsset {
                name: "CineTracker-universal-release.apk".into(),
                browser_download_url: "https://example.com/univ.apk".into(),
                size: Some(20),
                digest: Some("sha256:abcd".into()),
            },
        ];
        assert_eq!(
            pick_apk_asset(&assets).map(|a| a.name.as_str()),
            Some("CineTracker-universal-release.apk")
        );
    }

    #[test]
    fn sanitizes_apk_filename() {
        assert_eq!(
            sanitize_filename("../../evil/CineTracker v1.0.1.apk"),
            "CineTracker_v1.0.1.apk"
        );
    }

    #[test]
    fn handles_prerelease_semver_ordering() {
        let alpha = parse_semver("v1.0.1-alpha.1").unwrap();
        let stable = parse_semver("v1.0.1").unwrap();
        assert!(is_update_available(&alpha, &stable));
        assert!(!is_update_available(&stable, &alpha));
    }

    #[test]
    fn maps_android_installer_status_codes_cleanly() {
        assert!(map_installer_status("OK").is_ok());
        assert!(map_installer_status("PERMISSION_REQUIRED")
            .unwrap_err()
            .to_string()
            .contains("Install unknown apps"));
        assert!(map_installer_status("FILE_MISSING")
            .unwrap_err()
            .to_string()
            .contains("missing or incomplete"));
        assert!(map_installer_status("NO_INSTALLER_APP")
            .unwrap_err()
            .to_string()
            .contains("No Android package installer"));
        assert!(map_installer_status("FILE_PROVIDER_ERROR:bad root")
            .unwrap_err()
            .to_string()
            .contains("bad root"));
    }

    #[test]
    fn extracts_tag_from_redirect_url() {
        assert_eq!(
            extract_tag_from_release_url(
                "https://github.com/Devan920/CineTracker-v2/releases/tag/v1.0.2"
            ),
            Some("v1.0.2".to_string())
        );
        assert_eq!(
            extract_tag_from_release_url(
                "https://github.com/Devan920/CineTracker-v2/releases/tag/v1.0.3/?ref=ota#top"
            ),
            Some("v1.0.3".to_string())
        );
        assert_eq!(
            extract_tag_from_release_url("https://github.com/Devan920/CineTracker-v2/releases"),
            None
        );
    }

    #[test]
    fn parses_latest_json_manifest_and_builds_apk_url() {
        let raw = r#"{
            "version": "1.0.2",
            "tag_name": "v1.0.2",
            "changelog": "Liquid-glass UI and OTA fix",
            "apk_size_bytes": 16550458,
            "apk_sha256": "sha256:ABCDEF1234"
        }"#;
        let manifest: ReleaseManifest = serde_json::from_str(raw).unwrap();
        let current = parse_semver("1.0.1").unwrap();
        let info = manifest_to_update_info(manifest, "1.0.1", &current).unwrap();
        assert!(info.available);
        assert_eq!(info.latest_version, "1.0.2");
        assert_eq!(
            info.apk_name.as_deref(),
            Some("CineTracker-v1.0.2-android.apk")
        );
        assert_eq!(
            info.apk_url.as_deref(),
            Some(
                "https://github.com/Devan920/CineTracker-v2/releases/download/v1.0.2/CineTracker-v1.0.2-android.apk"
            )
        );
        assert_eq!(info.apk_sha256.as_deref(), Some("abcdef1234"));
    }

    #[test]
    fn maps_rate_limit_statuses_to_friendly_message() {
        for status in [
            reqwest::StatusCode::FORBIDDEN,
            reqwest::StatusCode::TOO_MANY_REQUESTS,
        ] {
            let msg = friendly_http_error(status).to_string();
            assert_eq!(msg, format!("Updater error: {BUSY_UPDATE_SERVER_MSG}"));
            assert!(!msg.contains("403") && !msg.contains("429"));
        }
    }
}
