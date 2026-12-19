package com.cinetracker.app

import android.content.ActivityNotFoundException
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
 */
object ApkInstaller {
    @JvmStatic
    fun installApk(context: Context, apkPath: String): Boolean {
        val sourceFile = File(apkPath)
        if (!sourceFile.exists() || sourceFile.length() == 0L) {
            return false
        }

        // On Android 8.0+ prompt user to grant "Install unknown apps" if missing.
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O &&
            !context.packageManager.canRequestPackageInstalls()
        ) {
            return try {
                val settingsIntent = Intent(
                    Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                    Uri.parse("package:${context.packageName}")
                ).apply {
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                }
                context.startActivity(settingsIntent)
                false
            } catch (_: ActivityNotFoundException) {
                false
            }
        }

        val authority = "${context.packageName}.fileprovider"
        val uri = try {
            FileProvider.getUriForFile(context, authority, sourceFile)
        } catch (_: IllegalArgumentException) {
            // Fallback for OEM storage paths outside `<files-path>`: stage in app cacheDir/updates.
            val fallbackDir = File(context.cacheDir, "updates").apply { mkdirs() }
            val stagedFile = File(fallbackDir, sourceFile.name)
            sourceFile.copyTo(stagedFile, overwrite = true)
            FileProvider.getUriForFile(context, authority, stagedFile)
        }

        return try {
            val installIntent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(uri, "application/vnd.android.package-archive")
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            context.startActivity(installIntent)
            true
        } catch (_: ActivityNotFoundException) {
            false
        }
    }
}
