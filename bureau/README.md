# Entrepôt bureau

L'appli de l'ordinateur (macOS, Linux, Windows), en Rust + egui. Voir
[../docs/CONCEPTION.md](../docs/CONCEPTION.md), section 8.

- `server.rs` : serveur HTTPS local (`/v1/etat`, `/v1/inventaire/{source}`,
  `/v1/depot/{source}/{nom}`), jeton + certificat auto-signé épinglé par le téléphone.
- `store.rs` : rangement, doublons, « nom (2) », dossier « À ranger », déplacement de l'Entrepôt.
- `services.rs` : annonce Bonjour `_entrepot._tcp`, surveillance de « À ranger »,
  éveil après le réveil programmé.
- `stats/` : statistiques NutriFood, MeloDyx, Moni-vie (déchiffrement compatible avec
  `BackupCrypto` de Moni-vie, testé avec un fichier chiffré par Java).
- `app.rs`, `look.rs` : la fenêtre (thème clair/sombre du système) et l'icône de la barre de menus.
- `system.rs` : démarrage avec la session, réveil programmé (Mac), mises à jour.

## Compiler

```sh
cargo test
cargo run                        # lance l'Entrepôt
packaging/macos.sh               # dist/Entrepot-MacDroid-Mac.zip (Entrepôt MacDroid.app, Apple Silicon)
packaging/linux.sh               # dist/Entrepot-MacDroid-x86_64.AppImage (+ .zsync), sur Linux

# Depuis le Mac, sans PC Windows ni Linux :
brew install mingw-w64 zig && cargo install cargo-zigbuild
CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc cargo build --release --target x86_64-pc-windows-gnu
cargo zigbuild --release --target x86_64-unknown-linux-gnu.2.31   # puis l'AppImage dans un conteneur ARM (podman), outil appimagetool-aarch64 + runtime-x86_64
```

En développement (`cargo run`) : `ENTREPOT_PAGE=nutrifood|melodyx|monivie|jumeler|journal|reglages`,
`ENTREPOT_PERIODE=jour|mois|annee`, `ENTREPOT_DEFILER=600`, `ENTREPOT_THEME=clair`,
`ENTREPOT_MDP_TEST=…` (mot de passe Moni-vie des tests) servent aux captures d'écran.
Les fichiers de `tests/testdata/` sont fictifs.
