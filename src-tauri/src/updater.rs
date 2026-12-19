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

pub const GITHUB_LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/Devan920/CineTracker-v2/releases/latest";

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

fn build_github_client() -> AppResult<reqwest::Client> {
    let mut headers = HeaderMap::new();
    let ua = format!("CineTracker-Android/{}", env!("CARGO_PKG_VERSION"));
    headers.insert(
        USER_AGENT,
        HeaderValue::from_str(&ua).unwrap_or_else(|_| HeaderValue::from_static("CineTracker/1.0")),
    );
    headers.insert(
        ACCEPT,
        HeaderValue::from_static("application/vnd.github+json"),
    );
    build_http_client(
        headers,
        Duration::from_secs(10),
        Duration::from_secs(180),
        6,
    )
}

pub fn parse_semver(raw: &str) -> Option<Version> {
    let cleaned = raw
        .trim()
        .strip_prefix('v')
        .or_else(|| raw.trim().strip_prefix('V'))
        .unwrap_or(raw.trim());
    Version::parse(cleaned).ok()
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

/// Checks GitHub Releases (`releases/latest`) and compares semantic versions.
pub async fn check_latest_release() -> AppResult<UpdateInfo> {
    let current_raw = env!("CARGO_PKG_VERSION");
    let current_ver = parse_semver(current_raw)
        .ok_or_else(|| AppError::Updater(format!("Invalid current version '{current_raw}'")))?;

    let client = build_github_client()?;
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
            html_url: Some("https://github.com/Devan920/CineTracker-v2/releases".to_string()),
            message: Some("No published GitHub releases yet.".to_string()),
        });
    }

    if status == reqwest::StatusCode::FORBIDDEN {
        let remaining = resp
            .headers()
            .get("x-ratelimit-remaining")
            .and_then(|v| v.to_str().ok());
        if remaining == Some("0") {
            return Err(AppError::Updater(
                "GitHub API rate limit reached — please try again in a few minutes.".to_string(),
            ));
        }
    }

    if !status.is_success() {
        return Err(AppError::Updater(format!(
            "GitHub Releases API returned HTTP {}",
            status.as_u16()
        )));
    }

    let release: GithubRelease = resp.json().await?;
    let latest_ver = parse_semver(&release.tag_name).ok_or_else(|| {
        AppError::Updater(format!(
            "Could not parse release tag '{}' as semantic version",
            release.tag_name
        ))
    })?;

    let apk = pick_apk_asset(&release.assets);
    let apk_sha256 = apk
        .and_then(|a| a.digest.as_deref())
        .and_then(|d| d.strip_prefix("sha256:"))
        .map(|s| s.to_lowercase());

    let available = latest_ver > current_ver && apk.is_some();
    let message = if latest_ver > current_ver && apk.is_none() {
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
    tokio::fs::create_dir_all(&updates_dir).await?;
    let apk_path = updates_dir.join(&safe_name);
    let tmp_path = updates_dir.join(format!("{safe_name}.part"));

    let client = build_github_client()?;
    let mut resp = client.get(apk_url).send().await?;
    if !resp.status().is_success() {
        return Err(AppError::Updater(format!(
            "APK download failed (HTTP {})",
            resp.status().as_u16()
        )));
    }

    let total_bytes = resp.content_length().or(info.apk_size_bytes);
    let mut file = tokio::fs::File::create(&tmp_path).await?;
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
        while let Some(chunk) = resp.chunk().await? {
            file.write_all(&chunk).await?;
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
        file.flush().await?;
        Ok(())
    }
    .await;

    drop(file);
    if let Err(err) = stream_res {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(err);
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

    use jni::objects::{JClass, JObject, JValue};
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
            "(Landroid/content/Context;Ljava/lang/String;)Z",
            &[JValue::Object(&*context), JValue::Object(&path_obj)],
        )
        .map_err(|e| {
            AppError::Updater(format!("ApkInstaller.installApk invocation failed: {e}"))
        })?;

    let ok = res
        .z()
        .map_err(|e| AppError::Updater(format!("Unexpected JNI return type: {e}")))?;
    if !ok {
        return Err(AppError::Updater(
            "Enable 'Install unknown apps' permission for CineTracker and tap Update again"
                .to_string(),
        ));
    }
    Ok(())
}

#[cfg(not(target_os = "android"))]
fn trigger_android_installer(_apk_path: &str) -> AppResult<()> {
    // Non-Android preview hosts simply download & verify the APK without invoking intents.
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semantic_versions_correctly() {
        let v1 = parse_semver("v1.0.0").unwrap();
        let v2 = parse_semver("v1.0.1").unwrap();
        let v3 = parse_semver("1.2.0").unwrap();
        assert!(v2 > v1);
        assert!(v3 > v2);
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
        assert!(stable > alpha);
    }
}
