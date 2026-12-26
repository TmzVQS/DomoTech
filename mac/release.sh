#!/usr/bin/env bash
# Publie l'appli Mac en Swift (branche macOS), à part des versions v… du téléphone et de l'appli Rust.
#   mac/release.sh 2.0.1 "Notes"
# Le fichier est signé (Ed25519) avec mac/signature-maj.cle : les applis installées refusent une mise à jour sans cette
# signature. Perdre cette clé oblige à retélécharger l'appli à la main ; elle ne doit jamais aller sur GitHub.
set -euo pipefail
cd "$(dirname "$0")/.."
VERSION="${1:-}"; NOTES="${2:-}"
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Usage : $0 <version x.y.z> [notes]" >&2; exit 1; }
[[ "$(git branch --show-current)" = macOS ]] || { echo "À lancer sur la branche macOS." >&2; exit 1; }
[[ -f mac/signature-maj.cle ]] || { echo "mac/signature-maj.cle manquant : impossible de signer." >&2; exit 1; }
[[ -z "$(git status --porcelain)" ]] || { echo "Des modifications ne sont pas commitées." >&2; exit 1; }
[[ "$(git config user.email)" == *@users.noreply.github.com ]] || { echo "user.email n'est pas une adresse noreply." >&2; exit 1; }
TAG="macos-v$VERSION"
git rev-parse "$TAG" >/dev/null 2>&1 && { echo "$TAG existe déjà." >&2; exit 1; }
export PATH="/opt/homebrew/opt/rustup/bin:$PATH"

sed -i '' -E "1,/^version = /s/^version = \".*\"/version = \"$VERSION\"/" mac/moteur/Cargo.toml
(cd bureau && cargo test --quiet)
(cd mac/moteur && CARGO_TARGET_DIR="$PWD/../build/cargo" cargo test --quiet)
mac/build.sh release
(cd mac/moteur && CARGO_TARGET_DIR="$PWD/../build/cargo" cargo run --quiet --example signe -- ../signature-maj.cle "$VERSION" ../dist/DomoTech-Swift.zip)
# Rien des essais ni de ce Mac dans l'appli publiée
if strings mac/dist/DomoTech.app/Contents/MacOS/DomoTech | grep -E "ENTREPOT_|/Users/$USER"; then echo "Traces d'essai ou chemins de ce Mac dans l'appli." >&2; exit 1; fi

if ! git diff --quiet; then git add mac/moteur/Cargo.toml mac/moteur/Cargo.lock; git commit --quiet -m "Appli Mac en Swift $VERSION"; fi
AUTRES="$(git log --format='%ae%n%ce' | sort -u | grep -v '@users.noreply.github.com' || true)"
[[ -z "$AUTRES" ]] || { echo "Un commit contient une adresse non-noreply." >&2; exit 1; }
git tag -a "$TAG" -m "DomoTech pour Mac $VERSION"
git push --quiet origin macOS "$TAG"
# Jamais « latest » : le téléphone et l'appli Rust y cherchent leurs propres fichiers
gh release create "$TAG" --latest=false --title "DomoTech pour Mac $VERSION (Swift)" --notes "$NOTES" mac/dist/DomoTech-Swift.zip mac/dist/DomoTech-Swift.zip.sig
