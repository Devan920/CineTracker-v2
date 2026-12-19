#!/usr/bin/env bash
set -euo pipefail

# Idempotently applies CineTracker's Android OTA APK installer permissions,
# FileProvider, Kotlin helper, release signing configuration, and API-safe
# dark obsidian system bar themes to `src-tauri/gen/android`.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ANDROID_DIR="${SCRIPT_DIR}/../gen/android"
APP_MAIN="${ANDROID_DIR}/app/src/main"
MANIFEST="${APP_MAIN}/AndroidManifest.xml"
GRADLE_FILE="${ANDROID_DIR}/app/build.gradle.kts"

if [ ! -f "${MANIFEST}" ]; then
  echo "Error: ${MANIFEST} not found. Run 'npx tauri android init' first." >&2
  exit 1
fi

# 1. Copy scoped FileProvider paths and Kotlin ApkInstaller helper
mkdir -p "${APP_MAIN}/res/xml" "${APP_MAIN}/java/com/cinetracker/app"
cp "${SCRIPT_DIR}/file_paths.xml" "${APP_MAIN}/res/xml/file_paths.xml"
cp "${SCRIPT_DIR}/ApkInstaller.kt" "${APP_MAIN}/java/com/cinetracker/app/ApkInstaller.kt"

# 2. Patch AndroidManifest.xml with INTERNET, ACCESS_NETWORK_STATE, REQUEST_INSTALL_PACKAGES, and FileProvider
python3 - "${MANIFEST}" <<'PY'
import sys
from pathlib import Path

manifest_path = Path(sys.argv[1])
text = manifest_path.read_text(encoding="utf-8")

for perm in (
    "android.permission.INTERNET",
    "android.permission.ACCESS_NETWORK_STATE",
    "android.permission.REQUEST_INSTALL_PACKAGES",
):
    if perm not in text:
        text = text.replace(
            "<application",
            f'    <uses-permission android:name="{perm}" />\n\n    <application',
            1,
        )

provider_block = """
        <provider
            android:name="androidx.core.content.FileProvider"
            android:authorities="${applicationId}.fileprovider"
            android:exported="false"
            android:grantUriPermissions="true">
            <meta-data
                android:name="android.support.FILE_PROVIDER_PATHS"
                android:resource="@xml/file_paths" />
        </provider>
    </application>"""

if "androidx.core.content.FileProvider" not in text:
    text = text.replace("</application>", provider_block, 1)

manifest_path.write_text(text, encoding="utf-8")
print("Patched AndroidManifest.xml successfully.")
PY

# 3. Patch app/build.gradle.kts to load optional keystore.properties for release signing
python3 - "${GRADLE_FILE}" <<'PY'
import sys
from pathlib import Path

gradle_path = Path(sys.argv[1])
text = gradle_path.read_text(encoding="utf-8")

if "keystorePropertiesFile" in text:
    print("build.gradle.kts already patched for release signing.")
    sys.exit(0)

lines = text.splitlines(keepends=True)

# Keep all import statements strictly at the top of the Kotlin script (required by Gradle Kotlin DSL).
last_import_idx = -1
has_fis = False
has_props = False
for idx, line in enumerate(lines):
    stripped = line.strip()
    if stripped.startswith("import "):
        last_import_idx = idx
        if "java.io.FileInputStream" in stripped:
            has_fis = True
        if "java.util.Properties" in stripped:
            has_props = True

extra_imports = []
if not has_fis:
    extra_imports.append("import java.io.FileInputStream\n")
if not has_props:
    extra_imports.append("import java.util.Properties\n")

props_loader = """
val keystorePropertiesFile = rootProject.file("keystore.properties")
val keystoreProperties = Properties()
if (keystorePropertiesFile.exists()) {
    FileInputStream(keystorePropertiesFile).use { keystoreProperties.load(it) }
}
"""

insert_at = last_import_idx + 1
text = "".join(lines[:insert_at] + extra_imports + [props_loader] + lines[insert_at:])

signing_block = """    signingConfigs {
        create("release") {
            val sf = keystoreProperties.getProperty("storeFile")
            if (!sf.isNullOrBlank()) {
                storeFile = file(sf)
                storePassword = keystoreProperties.getProperty("storePassword")
                keyAlias = keystoreProperties.getProperty("keyAlias")
                keyPassword = keystoreProperties.getProperty("keyPassword")
            }
        }
    }

    buildTypes {"""

if 'create("release")' not in text and "buildTypes {" in text:
    text = text.replace("    buildTypes {", signing_block, 1)

release_marker = 'getByName("release") {'
if release_marker in text and "signingConfig =" not in text:
    text = text.replace(
        release_marker,
        release_marker + '\n            if (keystorePropertiesFile.exists()) {\n                signingConfig = signingConfigs.getByName("release")\n            }',
        1,
    )

gradle_path.write_text(text, encoding="utf-8")
print("Patched build.gradle.kts for release keystore signing.")
PY

# 4. Polish Android dark obsidian status bar & navigation bar colors (#09090B), API-safe!
for THEME_FILE in "${APP_MAIN}/res/values/themes.xml" "${APP_MAIN}/res/values-night/themes.xml"; do
  if [ -f "${THEME_FILE}" ]; then
    python3 - "${THEME_FILE}" <<'PY'
import sys
from pathlib import Path

theme_path = Path(sys.argv[1])
text = theme_path.read_text(encoding="utf-8")
if "cinetracker_dark_bars" in text:
    print(f"{theme_path.name} already patched for dark system bars.")
    sys.exit(0)

# Base attributes safe on API 23+ (windowLightNavigationBar goes in values-v27 below).
items = """        <!-- cinetracker_dark_bars -->
        <item name="android:windowBackground">#09090B</item>
        <item name="android:statusBarColor">#09090B</item>
        <item name="android:navigationBarColor">#09090B</item>
        <item name="android:windowLightStatusBar">false</item>
    </style>"""

if "</style>" in text:
    text = text.replace("</style>", items, 1)
    theme_path.write_text(text, encoding="utf-8")
    print(f"Patched {theme_path} with API 23+ dark system bars.")
PY
  fi
done

# API 27+: light navigation bar icon control (preserve all base theme items)
if [ -f "${APP_MAIN}/res/values/themes.xml" ]; then
  mkdir -p "${APP_MAIN}/res/values-v27" "${APP_MAIN}/res/values-v29"
  python3 - "${APP_MAIN}/res/values/themes.xml" "${APP_MAIN}/res/values-v27/themes.xml" "${APP_MAIN}/res/values-v29/themes.xml" <<'PY'
import sys
from pathlib import Path

base_text = Path(sys.argv[1]).read_text(encoding="utf-8")
if "</style>" not in base_text:
    print("Could not find </style> in base themes.xml; skipping v27/v29 overrides.")
    sys.exit(0)

v27_extra = '        <item name="android:windowLightNavigationBar">false</item>\n    </style>'
v29_extra = (
    '        <item name="android:windowLightNavigationBar">false</item>\n'
    '        <item name="android:enforceStatusBarContrast">false</item>\n'
    '        <item name="android:enforceNavigationBarContrast">false</item>\n'
    '    </style>'
)

Path(sys.argv[2]).write_text(base_text.replace("</style>", v27_extra, 1), encoding="utf-8")
Path(sys.argv[3]).write_text(base_text.replace("</style>", v29_extra, 1), encoding="utf-8")
print("Wrote values-v27 and values-v29 dark bar overrides preserving base theme items.")
PY
fi
