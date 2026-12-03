#!/usr/bin/env bash
# Publie une nouvelle version d'Entrepôt MacDroid (téléphone et ordinateur, même numéro).
#
#   scripts/release.sh 1.0.1 "Notes de version (facultatif)"
#
# - compile et signe l'APK localement (la clé ne quitte jamais ce Mac) ;
# - met à jour la version (android/gradle.properties et bureau/Cargo.toml), committe, crée le tag v<version> ;
# - pousse sur GitHub et publie la release avec l'APK ; l'action GitHub y ajoute ensuite
#   les paquets de l'ordinateur (.dmg, .exe, .AppImage).
set -euo pipefail

VERSION="${1:-}"
NOTES="${2:-}"
if [[ ! "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "Usage : $0 <version x.y.z> [notes]" >&2
  exit 1
fi

cd "$(dirname "$0")/.."

[[ -f android/keystore.properties ]] || { echo "android/keystore.properties manquant : impossible de signer." >&2; exit 1; }
[[ -z "$(git status --porcelain)" ]] || { echo "Des modifications ne sont pas commitées." >&2; exit 1; }
git rev-parse "v$VERSION" >/dev/null 2>&1 && { echo "Le tag v$VERSION existe déjà." >&2; exit 1; }

# Identité git « noreply » uniquement
EMAIL="$(git config user.email)"
[[ "$EMAIL" == *@users.noreply.github.com ]] || { echo "user.email n'est pas une adresse noreply : $EMAIL" >&2; exit 1; }

if [[ -z "${JAVA_HOME:-}" && -d /opt/homebrew/opt/openjdk@21 ]]; then
  export JAVA_HOME=/opt/homebrew/opt/openjdk@21
  export PATH="$JAVA_HOME/bin:$PATH"
fi
[[ -d /opt/homebrew/opt/rustup/bin ]] && export PATH="/opt/homebrew/opt/rustup/bin:$PATH"

sed -i '' -E "s/^entrepotVersion=.*/entrepotVersion=$VERSION/" android/gradle.properties
sed -i '' -E "1,/^version = /s/^version = \".*\"/version = \"$VERSION\"/" bureau/Cargo.toml

# Vérifications avant de publier
(cd bureau && cargo test --quiet && cargo build --quiet)
(cd android && ./gradlew --quiet clean testDebugUnitTest lintDebug :app:assembleRelease)

mkdir -p release
rm -f release/*.apk
cp android/app/build/outputs/apk/release/app-release.apk "release/Entrepot-$VERSION.apk"

if ! git diff --quiet; then
  git add android/gradle.properties bureau/Cargo.toml bureau/Cargo.lock
  git commit --quiet -m "Version $VERSION"
fi
git tag -a "v$VERSION" -m "Entrepôt MacDroid $VERSION"

# Dernière vérification avant de publier : seuls des e-mails noreply
if git log --format='%ae%n%ce' | grep -vq '@users.noreply.github.com'; then
  echo "Un commit contient une adresse non-noreply : publication annulée." >&2
  exit 1
fi

git push --quiet origin HEAD "v$VERSION"
if gh release view "v$VERSION" >/dev/null 2>&1; then
  gh release upload "v$VERSION" "release/Entrepot-$VERSION.apk" --clobber
  gh release edit "v$VERSION" --title "Entrepôt MacDroid $VERSION" --notes "${NOTES:-Entrepôt MacDroid $VERSION}"
else
  gh release create "v$VERSION" "release/Entrepot-$VERSION.apk" --title "Entrepôt MacDroid $VERSION" --notes "${NOTES:-Entrepôt MacDroid $VERSION}"
fi
echo "Release v$VERSION publiée. Les paquets de l'ordinateur arrivent dans quelques minutes (action GitHub « Appli bureau »)."
