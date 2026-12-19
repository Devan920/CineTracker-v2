package com.cinetracker.app

import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.FileProvider
import java.io.File

/**
 * Native Android package installer bridge invoked via JNI from `src-tauri/src/updater.rs`.
 * Uses a scoped FileProvider content:// URI (required on Android 7.0+) and checks
 * REQUEST_INSTALL_PACKAGES permission on Android 8.0+.
 *
 * Returns `"OK"` on success or a structured diagnostic error string for the Rust UI layer.
 */
object ApkInstaller {
    @JvmStatic
    fun installApk(context: Context, apkPath: String): String {
        val sourceFile = File(apkPath)
        if (!sourceFile.exists()) {
            return "FILE_MISSING"
        }
        if (sourceFile.length() == 0L) {
            return "FILE_EMPTY"
        }

        // On Android 8.0+ prompt user to grant "Install unknown apps" if missing.
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O &&
            !context.packageManager.canRequestPackageInstalls()
        ) {
            try {
                val settingsIntent = Intent(
                    Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                    Uri.parse("package:${context.packageName}")
                ).apply {
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                }
                context.startActivity(settingsIntent)
            } catch (_: ActivityNotFoundException) {
                try {
                    val fallback = Intent(Settings.ACTION_SECURITY_SETTINGS).apply {
                        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    }
                    context.startActivity(fallback)
                } catch (_: Exception) {
                    // Caller still receives PERMISSION_REQUIRED message.
                }
            } catch (_: SecurityException) {
                // Caller still receives PERMISSION_REQUIRED message.
            }
            return "PERMISSION_REQUIRED"
        }

        val authority = "${context.packageName}.fileprovider"
        val uri = try {
            FileProvider.getUriForFile(context, authority, sourceFile)
        } catch (_: IllegalArgumentException) {
            // Fallback for OEM storage paths outside `<files-path>`: stage in app cacheDir/updates.
            try {
                val fallbackDir = File(context.cacheDir, "updates").apply { mkdirs() }
                val stagedFile = File(fallbackDir, sourceFile.name)
                sourceFile.copyTo(stagedFile, overwrite = true)
                FileProvider.getUriForFile(context, authority, stagedFile)
            } catch (e: Exception) {
                return "FILE_PROVIDER_ERROR:${e.message ?: e.javaClass.simpleName}"
            }
        } catch (e: Exception) {
            return "FILE_PROVIDER_ERROR:${e.message ?: e.javaClass.simpleName}"
        }

        return try {
            val installIntent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(uri, "application/vnd.android.package-archive")
                // Explicit ClipData ensures URI read permission propagates reliably across OEMs.
                clipData = ClipData.newRawUri("APK", uri)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            context.startActivity(installIntent)
            "OK"
        } catch (_: ActivityNotFoundException) {
            "NO_INSTALLER_APP"
        } catch (e: SecurityException) {
            "PERMISSION_REQUIRED:${e.message ?: "SecurityException"}"
        } catch (e: Exception) {
            "INSTALL_ERROR:${e.message ?: e.javaClass.simpleName}"
        }
    }

    /**
     * Opens an http/https URL (e.g., official YouTube trailer or search) via Android's native
     * Intent system so YouTube links open directly in the YouTube app when installed.
     */
    @JvmStatic
    fun openExternalUrl(context: Context, url: String): Boolean {
        val trimmed = url.trim()
        if (!trimmed.startsWith("https://") && !trimmed.startsWith("http://")) {
            return false
        }
        return try {
            val intent = Intent(Intent.ACTION_VIEW, Uri.parse(trimmed)).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            context.startActivity(intent)
            true
        } catch (_: ActivityNotFoundException) {
            false
        } catch (_: SecurityException) {
            false
        } catch (_: Exception) {
            false
        }
    }
}
