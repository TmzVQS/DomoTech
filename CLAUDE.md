# DomoTech (anciennement Entrepôt MacDroid) : notes pour Claude

- Lire d'abord `docs/CONCEPTION.md` : c'est la référence. Les décisions qu'il
  contient ont été validées par l'utilisateur et ne sont pas à rediscuter.
- Depuis 1.0.13 (2026-12-07) l'appli s'appelle **DomoTech** et réunit Dépôt (onglet Apps, code dans
  `android/.../apps/`, copié de TmzVQS/Depot). Identifiants internes inchangés (applicationId `app.entrepot`,
  dossiers de config, trousseau, dossier `Entrepôt MacDroid` des sauvegardes) pour ne rien perdre.
- Dépôt **public** TmzVQS/DomoTech (renommé depuis EntrepotMacDroid ; GitHub redirige l'ancienne adresse) (étiquette `android` pour Dépôt). Conception
  le 2026-12-03 sur le PC Bazzite, v1.0 développée sur le Mac (clé de signature Android
  `android/entrepot-release.jks` sur le Mac seulement).
- Publication : `scripts/release.sh x.y.z "notes"` (même version téléphone et ordinateur ; les fichiers
  d'ordinateur sont signés ici avec `mac/signature-maj.cle` avant que le brouillon soit publié).
- Ne jamais publier de capture de la page « Jumeler » : le QR code contient le jeton secret.
- `bureau/` = Rust + egui (eframe), un seul code pour macOS, Linux et Windows ;
  livrables `.app`/`.dmg`, `.exe`, `.AppImage` + `.zsync`.
- `android/` = Kotlin + Compose, même squelette que Moni-vie et Nuage
  (`scripts/release.sh`, autoupdate). Téléphone : Pixel 6a sous GrapheneOS,
  donc **pas de services Google** (ZXing, pas ML Kit).
- Formats sources : voir la section 3 de la conception. Le code de référence
  est dans les dépôts TmzVQS/Monivie (`data/Backup.kt`, `data/Db.kt`) et
  TmzVQS/MeloDyx (`data/Backup.kt`, `data/AutoBackup.kt`). NutriFood : TmzVQS/Nutrifood,
  `data/Backup.kt` (format décrit section 3 de la conception).
- L'utilisateur veut des applis **noob friendly** : textes en français clair,
  parcours de premier lancement testé comme un débutant avant chaque release.
- Ne jamais committer de sauvegardes réelles ni de clés (`*.monivie`,
  `MeloDyx-*.json`, `Nutrifood-*.json`, `*.jks`, `keystore.properties`).
- **Branche `macOS`** : appli Mac en Swift (`mac/`), voir la dernière section de la conception. Publication :
  `mac/release.sh x.y.z "notes"` (étiquette `macos-v…`, jamais « latest »). Ne jamais committer `mac/*.cle`.
  `bureau/` est commun avec `main` : reporter chaque correction sur les deux branches.
