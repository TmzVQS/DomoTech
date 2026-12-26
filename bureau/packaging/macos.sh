#!/usr/bin/env bash
# Construit « DomoTech.app » (Mac Apple Silicon) et le .zip à distribuer
# (un .app est un dossier : il voyage dans un .zip, qui redonne l'appli d'un double-clic).
#   packaging/macos.sh            → dist/DomoTech-Mac.zip
set -euo pipefail
cd "$(dirname "$0")/.."
VERSION=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
APP="dist/DomoTech.app"

rustup target add aarch64-apple-darwin >/dev/null
cargo build --release --target aarch64-apple-darwin

rm -rf dist && mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/aarch64-apple-darwin/release/entrepot "$APP/Contents/MacOS/entrepot"
cp assets/icon.icns "$APP/Contents/Resources/icon.icns"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>DomoTech</string>
    <key>CFBundleDisplayName</key><string>DomoTech</string>
    <key>CFBundleIdentifier</key><string>app.entrepot.bureau</string>
    <key>CFBundleExecutable</key><string>entrepot</string>
    <key>CFBundleIconFile</key><string>icon.icns</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>${VERSION}</string>
    <key>CFBundleVersion</key><string>${VERSION}</string>
    <key>LSMinimumSystemVersion</key><string>11.0</string>
    <key>LSArchitecturePriority</key><array><string>arm64</string></array>
    <key>NSHighResolutionCapable</key><true/>
    <!-- Appli de barre de menus : pas d'icône dans le Dock -->
    <key>LSUIElement</key><true/>
    <!-- Les rappels du calendrier arrivent à l'heure même quand la fenêtre est fermée -->
    <key>LSAppNapIsDisabled</key><true/>
    <key>NSLocalNetworkUsageDescription</key><string>DomoTech reçoit les sauvegardes de ton téléphone sur le Wi-Fi de la maison.</string>
    <key>NSBonjourServices</key><array><string>_entrepot._tcp</string></array>
</dict>
</plist>
PLIST
# Signature « ad hoc » (sans compte développeur) : nécessaire sur les Mac Apple Silicon
codesign --force --deep --sign - "$APP"

# .zip qui garde la signature et les attributs (ditto, comme le Finder)
ditto -c -k --sequesterRsrc --keepParent "$APP" "dist/DomoTech-Mac.zip"
echo "dist/DomoTech-Mac.zip ($(du -h dist/DomoTech-Mac.zip | cut -f1))"
