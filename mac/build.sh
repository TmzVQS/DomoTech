#!/usr/bin/env bash
# Construit « DomoTech.app » en Swift (Mac Apple Silicon, macOS 14 ou plus récent).
#   ./build.sh            → dist/DomoTech.app (développement : variables ENTREPOT_… actives)
#   ./build.sh release    → dist/DomoTech.app et dist/DomoTech-Swift.zip
set -euo pipefail
cd "$(dirname "$0")"
export PATH="/opt/homebrew/opt/rustup/bin:$PATH" CARGO_TARGET_DIR="$PWD/build/cargo"
VERSION=$(grep -m1 '^version' moteur/Cargo.toml | cut -d'"' -f2)
MODE=${1:-debug}
# ESSAI=1 ./build.sh release : version optimisée qui garde les variables d'essai (jamais publiée : pas de .zip)
SWIFT_PLUS=()
# Aucun chemin de ce Mac dans l'appli publiée
[ "$MODE" = release ] && export RUSTFLAGS="--remap-path-prefix=$HOME=/x"
if [ "${ESSAI:-}" = 1 ]; then
    export RUSTFLAGS="$RUSTFLAGS -C debug-assertions=on" CARGO_TARGET_DIR="$PWD/build/cargo-essai"
    SWIFT_PLUS=(-Xswiftc -DDEBUG)
fi
export MACOSX_DEPLOYMENT_TARGET=14.0
# Le SDK inscrit dans l'appli décide de son apparence : sans ça, macOS la croit faite pour la version 14 et lui refuse Liquid Glass
SWIFT_PLUS+=(-Xlinker -platform_version -Xlinker macos -Xlinker 14.0 -Xlinker "$(xcrun --sdk macosx --show-sdk-version)")
(cd moteur && cargo build --quiet --target aarch64-apple-darwin $([ "$MODE" = release ] && echo --release || true))
mkdir -p build/lib
SRC=$CARGO_TARGET_DIR/aarch64-apple-darwin/$MODE/libdomotech_moteur.a
if ! cmp -s "$SRC" build/lib/libdomotech_moteur.a; then
    cp "$SRC" build/lib/libdomotech_moteur.a
    # SwiftPM ne surveille pas la bibliothèque : il faut refaire l'édition des liens
    rm -f ".build/arm64-apple-macosx/$MODE/DomoTech"
fi
swift build -c "$MODE" --arch arm64 ${SWIFT_PLUS[@]+"${SWIFT_PLUS[@]}"}
APP=dist/DomoTech.app
rm -rf dist && mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$(swift build -c "$MODE" --arch arm64 ${SWIFT_PLUS[@]+"${SWIFT_PLUS[@]}"} --show-bin-path)/DomoTech" "$APP/Contents/MacOS/DomoTech"
[ "$MODE" = release ] && strip -x "$APP/Contents/MacOS/DomoTech"
# Icône en couches (Icon Composer) : macOS 26 et plus récent lui donne son verre ; Icone.icns sert aux versions d'avant
actool Icone.icon --compile "$APP/Contents/Resources" --platform macosx --minimum-deployment-target 14.0 --app-icon Icone --output-partial-info-plist build/icone.plist --errors --warnings --output-format human-readable-text
[ -s "$APP/Contents/Resources/Assets.car" ] && [ -s "$APP/Contents/Resources/Icone.icns" ] || { echo "Icône absente." >&2; exit 1; }
sed "s/@VERSION@/$VERSION/g" Info.plist > "$APP/Contents/Info.plist"
# Signature « ad hoc », sans compte développeur ; « runtime » interdit d'injecter du code dans l'appli
codesign --force --options runtime --entitlements DomoTech.entitlements --sign - "$APP"
codesign --verify --strict "$APP"
vtool -show-build "$APP/Contents/MacOS/DomoTech" | grep -q "sdk $(xcrun --sdk macosx --show-sdk-version)" || { echo "SDK inscrit incorrect : pas de Liquid Glass." >&2; exit 1; }
if [ "$MODE" = release ] && [ "${ESSAI:-}" != 1 ]; then
    ditto -c -k --sequesterRsrc --keepParent "$APP" dist/DomoTech-Swift.zip
    echo "dist/DomoTech-Swift.zip ($(du -h dist/DomoTech-Swift.zip | cut -f1))"
fi
