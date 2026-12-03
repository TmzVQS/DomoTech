#!/usr/bin/env bash
# Construit « Entrepôt MacDroid.app » (Apple Silicon + Intel) et le .dmg à distribuer.
#   packaging/macos.sh            → dist/Entrepot-MacDroid.dmg
set -euo pipefail
cd "$(dirname "$0")/.."
VERSION=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
APP="dist/Entrepôt MacDroid.app"

rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin

rm -rf dist && mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
lipo -create -output "$APP/Contents/MacOS/entrepot" \
  target/aarch64-apple-darwin/release/entrepot target/x86_64-apple-darwin/release/entrepot
cp assets/icon.icns "$APP/Contents/Resources/icon.icns"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>Entrepôt MacDroid</string>
    <key>CFBundleDisplayName</key><string>Entrepôt MacDroid</string>
    <key>CFBundleIdentifier</key><string>app.entrepot.bureau</string>
    <key>CFBundleExecutable</key><string>entrepot</string>
    <key>CFBundleIconFile</key><string>icon.icns</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>${VERSION}</string>
    <key>CFBundleVersion</key><string>${VERSION}</string>
    <key>LSMinimumSystemVersion</key><string>11.0</string>
    <key>NSHighResolutionCapable</key><true/>
    <!-- Appli de barre de menus : pas d'icône dans le Dock -->
    <key>LSUIElement</key><true/>
    <key>NSLocalNetworkUsageDescription</key><string>L'Entrepôt reçoit les sauvegardes de ton téléphone sur le Wi-Fi de la maison.</string>
    <key>NSBonjourServices</key><array><string>_entrepot._tcp</string></array>
</dict>
</plist>
PLIST
# Signature « ad hoc » (sans compte développeur) : nécessaire sur les Mac Apple Silicon
codesign --force --deep --sign - "$APP"

STAGE=dist/dmg && mkdir -p "$STAGE"
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
hdiutil create -quiet -volname "Entrepôt MacDroid" -srcfolder "$STAGE" -ov -format UDZO "dist/Entrepot-MacDroid.dmg"
rm -rf "$STAGE"
echo "dist/Entrepot-MacDroid.dmg ($(du -h dist/Entrepot-MacDroid.dmg | cut -f1))"
