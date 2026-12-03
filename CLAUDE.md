# Entrepôt MacDroid : notes pour Claude

- Lire d'abord `docs/CONCEPTION.md` : c'est la référence. Les décisions qu'il
  contient ont été validées par l'utilisateur et ne sont pas à rediscuter.
- Dépôt **privé** TmzVQS/EntrepotMacDroid. Créé le 2026-12-03 depuis le PC
  Bazzite (conception seulement). Le développement se fait depuis le Mac.
- `bureau/` = Rust + egui (eframe), un seul code pour macOS, Linux et Windows ;
  livrables `.app`/`.dmg`, `.exe`, `.AppImage` + `.zsync`.
- `android/` = Kotlin + Compose, même squelette que Moni-vie et Nuage
  (`scripts/release.sh`, autoupdate). Téléphone : Pixel 6a sous GrapheneOS,
  donc **pas de services Google** (ZXing, pas ML Kit).
- Formats sources : voir la section 3 de la conception. Le code de référence
  est dans les dépôts TmzVQS/Monivie (`data/Backup.kt`, `data/Db.kt`) et
  TmzVQS/MeloDyx (`data/Backup.kt`, `data/AutoBackup.kt`). NutriFood n'existe
  que sur le Mac : regarder son format là-bas.
- L'utilisateur veut des applis **noob friendly** : textes en français clair,
  parcours de premier lancement testé comme un débutant avant chaque release.
- Ne jamais committer de sauvegardes réelles ni de clés (`*.monivie`,
  `MeloDyx-*.json`, `*.jks`, `keystore.properties`).
