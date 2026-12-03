#!/usr/bin/env bash
# Construit l'AppImage (et son .zsync pour les mises à jour) : à lancer sur Linux x86_64.
#   packaging/linux.sh            → dist/Entrepot-MacDroid-x86_64.AppImage (+ .zsync)
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release
APPDIR=dist/AppDir
rm -rf dist && mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/icons/hicolor/256x256/apps"
cp target/release/entrepot "$APPDIR/usr/bin/entrepot"
cp assets/icon-256.png "$APPDIR/entrepot-macdroid.png"
cp assets/icon-256.png "$APPDIR/usr/share/icons/hicolor/256x256/apps/entrepot-macdroid.png"
cat > "$APPDIR/entrepot-macdroid.desktop" <<DESK
[Desktop Entry]
Type=Application
Name=Entrepôt MacDroid
Comment=Reçoit les sauvegardes du téléphone par le Wi-Fi
Exec=entrepot
Icon=entrepot-macdroid
Categories=Utility;
StartupWMClass=entrepot
DESK
cat > "$APPDIR/AppRun" <<'RUN'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/entrepot" "$@"
RUN
chmod +x "$APPDIR/AppRun"
TOOL=dist/appimagetool
curl -fsSL -o "$TOOL" https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
chmod +x "$TOOL"
cd dist
ARCH=x86_64 ./appimagetool --appimage-extract-and-run -u "gh-releases-zsync|TmzVQS|EntrepotMacDroid|latest|Entrepot-MacDroid-x86_64.AppImage.zsync" \
  AppDir Entrepot-MacDroid-x86_64.AppImage
ls -la Entrepot-MacDroid-x86_64.AppImage*
