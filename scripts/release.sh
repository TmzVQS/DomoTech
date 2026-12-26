#!/usr/bin/env bash
# Publie une nouvelle version d'Entrepôt MacDroid (téléphone et ordinateur, même numéro).
#
#   scripts/release.sh 1.0.1 "Notes de version (facultatif)"
#
# - compile et signe l'APK localement (la clé ne quitte jamais ce Mac) ;
# - met à jour la version (android/gradle.properties et bureau/Cargo.toml), committe, crée le tag v<version> ;
# - pousse sur GitHub et prépare la release (brouillon, invisible) avec l'APK ; l'action GitHub y ajoute les paquets
#   de l'ordinateur ;
# - télécharge ces paquets, les signe avec mac/signature-maj.cle (sur ce Mac seulement), puis publie la release.
#   Les applis installées refusent une mise à jour sans cette signature.
set -euo pipefail

VERSION="${1:-}"
NOTES="${2:-}"
if [[ ! "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "Usage : $0 <version x.y.z> [notes]" >&2
  exit 1
fi

cd "$(dirname "$0")/.."

[[ -f android/keystore.properties ]] || { echo "android/keystore.properties manquant : impossible de signer." >&2; exit 1; }
[[ -f mac/signature-maj.cle ]] || { echo "mac/signature-maj.cle manquant : impossible de signer les paquets de l'ordinateur." >&2; exit 1; }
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
cp android/app/build/outputs/apk/release/app-release.apk "release/DomoTech-$VERSION.apk"

if ! git diff --quiet; then
  git add android/gradle.properties bureau/Cargo.toml bureau/Cargo.lock
  git commit --quiet -m "Version $VERSION"
fi
git tag -a "v$VERSION" -m "Entrepôt MacDroid $VERSION"

# Dernière vérification avant de publier : seuls des e-mails noreply
if [[ -n "$(git log --format='%ae%n%ce' | sort -u | grep -v '@users.noreply.github.com' || true)" ]]; then
  echo "Un commit contient une adresse non-noreply : publication annulée." >&2
  exit 1
fi

git push --quiet origin HEAD "v$VERSION"
TITRE="DomoTech $VERSION"
gh release view "v$VERSION" >/dev/null 2>&1 || gh release create "v$VERSION" --draft --title "$TITRE" --notes "${NOTES:-$TITRE}"
gh release upload "v$VERSION" "release/DomoTech-$VERSION.apk" --clobber

echo "Paquets de l'ordinateur en construction sur GitHub (une dizaine de minutes)…"
RUN=""
for _ in $(seq 1 30); do
  RUN="$(gh run list --workflow bureau.yml --commit "$(git rev-parse HEAD)" --event push --limit 1 --json databaseId -q '.[0].databaseId')"
  [[ -n "$RUN" ]] && break; sleep 5
done
[[ -n "$RUN" ]] || { echo "La construction n'a pas démarré : release laissée en brouillon." >&2; exit 1; }
# GitHub n'attribue pas toujours de machine (surtout les Mac) : jusqu'à trois essais
for essai in 1 2 3; do
  gh run watch "$RUN" --interval 15 --exit-status >/dev/null && break
  [[ $essai = 3 ]] && { echo "Construction en échec : release laissée en brouillon." >&2; exit 1; }
  gh run rerun "$RUN" --failed; sleep 15
done

PAQUETS=(DomoTech-Mac.zip DomoTech.exe DomoTech-x86_64.AppImage)
DOSSIER="$(mktemp -d)"
for p in "${PAQUETS[@]}"; do gh release download "v$VERSION" --pattern "$p" --dir "$DOSSIER"; done
(cd bureau && cargo run --quiet --example signe -- ../mac/signature-maj.cle "$VERSION" "${PAQUETS[@]/#/$DOSSIER/}")
gh release upload "v$VERSION" "${PAQUETS[@]/#/$DOSSIER/}" "$DOSSIER"/*.sig --clobber
gh release edit "v$VERSION" --draft=false --latest --title "$TITRE" --notes "${NOTES:-$TITRE}" >/dev/null
echo "Release v$VERSION publiée, paquets signés."
