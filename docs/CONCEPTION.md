# Entrepôt MacDroid — conception

> Rédigé le 2026-12-03 depuis le PC Bazzite ; **v1.0 développée depuis le Mac** le même jour
> (téléphone + ordinateur, statistiques des trois applis). Les écarts avec la conception
> d'origine sont notés dans la section 12.

## 1. Le besoin

- Moni-vie, MeloDyx et NutriFood font déjà des **sauvegardes locales**, chacune
  dans **son propre dossier** du téléphone (Pixel 6a, GrapheneOS).
- On veut que ces sauvegardes partent **toutes seules, par le Wi-Fi de la
  maison**, vers l'ordinateur perso (le Mac d'abord, mais aussi le PC Linux
  ou un PC Windows), qui sert d'« entrepôt ».
- Quand ? **Dès que possible** : juste après une sauvegarde locale, sinon au
  moins **une fois par jour**.
- Le téléphone doit **montrer l'état de l'ordinateur** : allumé, en veille,
  injoignable, envoi en cours, erreur…
- Sur l'ordinateur, on veut **garder l'historique** des sauvegardes et pouvoir
  **consulter les données** (statistiques santé, écoute, nutrition).
- Règle de la maison : **noob friendly**. Pas de compte, pas d'IP à taper, pas
  de mot de passe à inventer pour le jumelage. On scanne un QR code et c'est fini.

## 2. Vue d'ensemble

```
 Téléphone (Android)                         Ordinateur (Mac / Linux / Windows)
 ┌──────────────────────────────┐            ┌─────────────────────────────────┐
 │ Moni-vie  → dossier A         │            │ Entrepôt (Rust/egui)              │
 │ MeloDyx   → dossier B         │   Wi-Fi    │  • icône barre de menus / tray    │
 │ NutriFood → dossier C         │  HTTPS     │  • serveur HTTPS local (Bonjour)  │
 │                               │ ────────▶  │  • rangement + historique         │
 │ Entrepôt (Android)            │            │  • fenêtre de stats               │
 │  • lit A, B, C (accès SAF)    │ ◀────────  │                                   │
 │  • envoie ce qui est nouveau  │   état     │ ~/Entrepôt MacDroid/              │
 │  • affiche l'état du Mac      │            │   Moni-vie/  MeloDyx/  NutriFood/ │
 └──────────────────────────────┘            └─────────────────────────────────┘
```

Deux applis :

| Appli | Techno | Rôle |
|---|---|---|
| **Entrepôt pour Android** (`android/`) | Kotlin + Compose, comme Moni-vie, MeloDyx et Nuage | Surveille les 3 dossiers, envoie, affiche l'état |
| **Entrepôt bureau** (`bureau/`) | **Rust + egui (eframe)**, un seul code pour macOS, Linux et Windows | Reçoit, range, garde l'historique, affiche les stats |

### Pourquoi une appli Android séparée marche ici

Une appli Android ne peut pas lire les données **privées** des autres applis.
Mais ici, chaque appli écrit déjà ses sauvegardes dans un **dossier choisi par
l'utilisateur** (Storage Access Framework). Entrepôt demande simplement
l'accès en **lecture** à ces trois dossiers : on ne touche pas aux trois applis,
et elles n'ont pas à connaître Entrepôt.

## 3. Ce qu'on envoie (formats déjà existants)

| Source | Dossier | Fichiers | Fréquence actuelle | Chiffré ? |
|---|---|---|---|---|
| Moni-vie | choisi dans Réglages › Sauvegarde | `Moni-vie-AAAA-MM-JJ_HHhMM.monivie` (garde 7) | 1×/jour après une synchro | **Oui** : `MONIVIE1` + PBKDF2-SHA256 (210 000 it.) → AES-256-GCM, dans un zip `info.json` + `prefs.json` + `monivie.db` (SQLite) |
| Moni-sport | choisi dans Réglages › Sauvegarde | `Moni-sport-AAAA-MM-JJ_HHhMM.monivie` (garde 7) | comme Moni-vie | **Oui**, même format que Moni-vie (`"edition": "sport"` dans `info.json`), son propre mot de passe ; reconnu à son **nom** (même en-tête `MONIVIE1`) |
| MeloDyx | choisi dans Réglages (sauvegarde auto) | `MeloDyx-auto-AAAA-MM-JJ.json` (garde 4) | **1×/semaine**, à l'ouverture de l'appli | **Non** : JSON en clair (`format: "melodyx-backup"`) |
| NutriFood | choisi dans Profil › Sauvegarde (sauvegarde automatique, depuis la 1.1.2) | `Nutrifood-AAAA-MM-JJ.json` (garde 14, celle du jour est remplacée) | **1×/jour** (WorkManager) + à la main | **Non** : JSON en clair (`"type": "nutrifood-sauvegarde"`, `version: 1`) |

Remarques :
- Le téléphone ne garde que les 7 ou 4 dernières sauvegardes. **L'ordinateur
  garde tout** : c'est lui l'historique.
- MeloDyx en clair : le transport est en HTTPS, et sur l'ordinateur le disque
  est chiffré (FileVault, LUKS ou BitLocker). Option pour plus tard : passer
  MeloDyx en sauvegarde **quotidienne**, sinon l'objectif « 1×/jour » ne vaut
  pas pour lui.
- Entrepôt envoie les fichiers **tels quels**, octet pour octet. Il ne les
  ouvre jamais.

### Format NutriFood (`nutrifood-sauvegarde`, v1)

Code de référence : TmzVQS/Nutrifood, `data/Backup.kt` (et `data/Stats.kt` pour
les calculs de stats déjà faits sur le téléphone).

```json
{ "type": "nutrifood-sauvegarde", "version": 1, "date": "2026-12-03T20:00:00",
  "tables": {
    "journal": [{ "id", "day": "AAAA-MM-JJ", "meal": 0-3, "name", "grams",
                  "json": "{\"kcal\":…,\"p\":…,\"g\":…,\"s\":…,\"l\":…,\"ags\":…,\"f\":…,\"sel\":…}",
                  "source": "ciqual:<code>" | "produit:<code-barres>" | "recette:<id>" | null, "added" }],
    "weight":  [{ "day", "kg" }],
    "product": [{ "barcode", "json", "seen", "fav" }],
    "shopping", "pantry", "plan": …
  },
  "reglages": { "profil": {…}, "objectifs": { "kcal", "p", "g", "l" }, "recettes": {…} },
  "mesRecettes": [ … ] }
```

- Repas : 0 petit-déjeuner, 1 déjeuner, 2 dîner, 3 collations.
- `json` d'une ligne du journal = valeurs **pour la quantité mangée** (pas pour
  100 g), clés courtes : `p` protéines, `g` glucides, `s` sucres, `l` lipides,
  `ags` acides gras saturés, `f` fibres, `sel`.
- Une recette mangée a `grams = 0` et un nom en « Titre (×1,5) ».
- Les objectifs sont des réglages typés : `{"kcal": {"t": "i", "v": 2210}}`.

## 4. Jumelage (une seule fois, par QR code)

1. Au premier lancement, l'appli bureau crée :
   - un **certificat TLS auto-signé** (rcgen) ;
   - un **jeton secret** de 32 octets aléatoires.
2. Elle affiche un QR code :
   ```
   entrepot://jumeler?n=<nom de l'ordi>&h=<hôte.local>&ip=<IP>&p=<port>
                     &t=<jeton base64url>&fp=<SHA-256 du certificat>&mac=<adresse MAC>
   ```
3. Le téléphone le scanne avec **ZXing** (`zxing-android-embedded`), pas ML Kit
   qui a besoin des services Google, absents de GrapheneOS.
4. Le téléphone **épingle le certificat** (`fp`) et envoie le jeton dans chaque
   requête (`Authorization: Bearer …`). Personne d'autre sur le Wi-Fi ne peut
   envoyer ni lire.
5. Ensuite, le téléphone choisit les 3 dossiers (un bouton par appli, avec le
   nom de fichier attendu indiqué pour ne pas se tromper).

Plusieurs ordinateurs possibles plus tard (le Mac + le PC), mais la v1 n'en
gère qu'un.

## 5. Protocole (HTTPS, JSON)

Découverte : Bonjour/mDNS `_entrepot._tcp` (bureau : crate `mdns-sd` ;
Android : `NsdManager`). Si Bonjour échoue, on essaie la dernière IP connue.

| Requête | Réponse |
|---|---|
| `GET /v1/etat` | `{ nom, version, os, espaceLibre, derniersDepots: {source: date}, reveilProgramme: "03:00"?, wolPossible: bool }` |
| `GET /v1/inventaire/{source}` | `[{ nom, taille, sha256 }]` : ce que l'ordinateur a déjà |
| `PUT /v1/depot/{source}/{nom}` + en-tête `X-SHA256` | `201` reçu, `200` déjà présent (identique), `409` même nom mais contenu différent (gardé sous `nom (2)`), `507` disque plein |

Côté bureau, à la réception :
- écriture dans `nom.part`, vérification du SHA-256, puis renommage, pour ne
  jamais garder un fichier à moitié reçu ;
- l'ordinateur est **empêché de dormir pendant le transfert** (crate
  `keepawake` : IOPMAssertion sur Mac, `SetThreadExecutionState` sur Windows,
  inhibit logind sur Linux).

## 6. Quand envoyer (côté téléphone)

Trois déclencheurs, tous via **WorkManager** avec la contrainte
« réseau non facturé » (= Wi-Fi), donc rien ne part en 4G :

1. **Vérification périodique toutes les heures** : on liste les 3 dossiers et
   on compare (nom, taille, date) au journal local des envois. C'est quasi
   gratuit en batterie : **aucune connexion réseau s'il n'y a rien de neuf**.
2. **Retour sur le Wi-Fi** : quand un envoi attend, WorkManager le relance tout
   seul dès que le Wi-Fi revient.
3. **Signal immédiat (facultatif)** : une ligne à ajouter dans Moni-vie,
   MeloDyx et NutriFood après leur sauvegarde locale :
   ```kotlin
   sendBroadcast(Intent("app.entrepot.SAUVEGARDE_PRETE").setPackage("app.entrepot"))
   ```
   Entrepôt lance alors l'envoi tout de suite. Sans cette ligne, le fichier part
   au plus tard dans l'heure.

Garantie « 1×/jour » : si aucun contact réussi depuis 24 h, une notification
discrète le signale (« Le Mac n'a rien reçu depuis hier : il dort ? »).

Le serveur garde aussi l'inventaire : si le journal du téléphone est perdu
(réinstallation), on compare avec `GET /v1/inventaire` et on n'envoie que ce
qui manque.

## 7. Afficher l'état de l'ordinateur sur le téléphone

| Pastille | Signification | Comment on le sait |
|---|---|---|
| 🟢 **En ligne** | répond | `GET /v1/etat` OK |
| ⏫ **Envoi en cours** | « Moni-vie 2/3… » | WorkManager en cours |
| 🌙 **En veille** | ne répond plus, mais il est toujours annoncé sur le réseau | annonce Bonjour toujours présente (proxy de veille Apple : Apple TV ou HomePod) mais connexion refusée |
| ⚪ **Injoignable** | en veille, éteint ou hors réseau, impossible de savoir lequel | ni annonce ni réponse ; on affiche « vu pour la dernière fois à 23 h 10 » |
| 📵 **Pas sur le Wi-Fi** | c'est le téléphone qui n'est pas à la maison | pas de réseau non facturé |
| ⚠️ **Erreur** | jeton refusé (rejumeler), disque plein, fichier refusé… | code HTTP, avec le message en clair |

Il faut être honnête dans l'affichage : sans proxy de veille, **un ordi qui
dort et un ordi éteint sont indiscernables** depuis le téléphone. On n'affiche
« en veille » que quand on en est sûr.

Pour que ça marche quand même la nuit :
- **Bouton « Réveiller l'ordi »** : paquet Wake-on-LAN vers l'adresse MAC du QR.
  Ça ne marche qu'en Ethernet, avec « Réactiver pour l'accès au réseau » sur
  le Mac (l'appli bureau vérifie ce réglage et le dit via `wolPossible`). En
  Wi-Fi seul, c'est le proxy de veille Apple qui peut réveiller le Mac.
- **Réveil programmé (option)** : l'appli bureau peut programmer un réveil
  quotidien (Mac : `pmset repeat wake`, avec mot de passe admin une fois ;
  Linux : `rtcwake`, comme BazziteAutoUpdater ; Windows : tâche planifiée
  « réveiller l'ordinateur »). Elle annonce l'heure dans `reveilProgramme`, et
  le téléphone vise ce créneau.

## 8. L'appli bureau (Rust + egui)

### Icône barre de menus / zone de notification (crate `tray-icon`)
- Pastille d'état : « Prêt », « Réception… », « Erreur ».
- « Dernière réception : Moni-vie il y a 2 h ».
- « Jumeler un téléphone… » : affiche le QR.
- « Ouvrir l'Entrepôt » : ouvre la fenêtre de stats.
- Lancement à l'ouverture de session (LaunchAgent sur Mac, `.desktop` autostart
  sur Linux, clé Run sur Windows).

### Rangement
```
~/Entrepôt MacDroid/
  Moni-vie/2026/12/Moni-vie-2026-12-03_08h30.monivie
  MeloDyx/2026/MeloDyx-auto-2026-12-01.json
  NutriFood/…
  journal.log
```
Conservation, réglable : **tout garder** par défaut. Option d'élagage : tout
sur 30 jours, puis 1 par semaine sur 1 an, puis 1 par mois.

### Fenêtre de consultation (onglets)
On lit toujours **la sauvegarde la plus récente** de chaque appli (plus les
anciennes si on veut remonter loin). L'historique complet de MeloDyx et de
Moni-vie est de toute façon dans la dernière sauvegarde.

**Tableau de bord** : une carte par appli (dernière sauvegarde, taille, état)
et les chiffres clés du jour et de la semaine.

**Moni-vie**
- Déchiffrement : mot de passe de sauvegarde demandé une fois, rangé dans le
  trousseau du système (crate `keyring` : Trousseau macOS, Secret Service sous
  Linux, Gestionnaire d'identifiants sous Windows). Algorithme identique à
  `BackupCrypto` (crates `pbkdf2`, `aes-gcm`). Format à respecter : magic
  `MONIVIE1` (aussi utilisé comme AAD), itérations sur 4 octets big-endian,
  sel 16, IV 12, données + tag GCM 128 bits.
- Base SQLite ouverte **en lecture seule** depuis un fichier temporaire effacé
  ensuite (crate `rusqlite`, feature `bundled`).
  - `daily(metric, day, source, value)` : valeurs par jour.
  - `samples(metric, time, source, value)` : mesures horodatées (poids,
    fréquence cardiaque…).
  - `workouts(id, source, sport, start, end_time, distance, kcal, avg_hr, max_hr, title)`, plus `ascent` (D+, m)
    et `track` depuis Moni-vie 1.4 (séances GPS, source `gps`, et importées, source `fichier` ; traces dans
    `track_points`, parcours dans `routes`/`route_points`). Une même séance vue par plusieurs sources (sortie GPS
    recopiée dans Health Connect…) est fusionnée comme dans Moni-vie (`WorkoutMerge` : chevauchement ≥ 50 %,
    source prioritaire complétée par l'autre).
  - Priorité des sources, comme dans l'appli : manuel > withings > hc > apple > calcul.
- Vues : chaque mesure en jour, semaine, mois et année avec comparaison à la
  période précédente (comme sur le téléphone, en grand), sport (séances,
  durée, kcal, distance), poids et composition corporelle. Graphiques avec
  `egui_plot`.
- Plus tard : export PDF pour le médecin depuis l'ordinateur.

**MeloDyx**
- JSON `melodyx-backup` : `listens` = `[horodatage, id, titre, artiste, durée_s]`,
  plus `history`, `playlists`, `prefs`, `edits`, `downloads`.
- Vues : temps d'écoute par jour, semaine, mois et année ; top artistes et top
  titres sur une période ; heures de la journée où tu écoutes ; nouvelles
  découvertes (premier passage) ; playlists et leur contenu.

**NutriFood**
- JSON `nutrifood-sauvegarde` (section 3), tout l'historique dans la dernière
  sauvegarde.
- Vues : mêmes que les statistiques de l'appli (jour, semaine, mois, année,
  récapitulatif, calories par jour, protéines/glucides/lipides, repères fibres,
  sucres, sel, fruits et légumes, repas, aliments fréquents, nouveaux aliments,
  poids, comparatif), en grand.

### Crates prévues
`eframe`/`egui`, `egui_plot`, `tray-icon`, `mdns-sd`, `axum` + `tokio` +
`rustls` (serveur HTTPS), `rcgen` (certificat), `qrcode`, `rusqlite`
(bundled), `serde_json`, `aes-gcm`, `pbkdf2` + `sha2`, `keyring`, `keepawake`,
`directories`, `notify`, `cargo-packager`. Pièges egui connus sous Linux : voir la mémoire « egui Linux
ports pitfalls » (rfd et tokio, icône Wayland via `.desktop`, etc.).

### Distribution : un seul code, trois paquets
| Système | Paquet | Où le construire |
|---|---|---|
| macOS | `Entrepôt MacDroid.app` dans un `.dmg` (Apple Silicon + Intel) | sur le Mac, ou GitHub Actions `macos-latest` |
| Windows | `Entrepot-MacDroid.exe` portable (plus tard, un installateur) | GitHub Actions `windows-latest`, ou depuis Linux (`x86_64-pc-windows-gnu`) |
| Linux | `Entrepot-MacDroid-x86_64.AppImage` + `.zsync` | sur le PC Bazzite (même méthode que DoomLauncher et MinimalSteam) |

- Le paquetage se fait avec `cargo-packager` (ou `cargo-bundle`) : icône, nom,
  `Info.plist`, `LSUIElement` pour une appli de barre de menus sans icône dans
  le Dock.
- Le plus simple : **une GitHub Action qui construit les trois à chaque tag**
  et les attache à la release. Dépôt privé = 2 000 minutes gratuites par mois,
  et une minute macOS en compte 10, donc ça reste largement suffisant pour
  quelques releases par mois.
- `.app` non signé au début : clic droit → Ouvrir la première fois.
  `.exe` non signé : SmartScreen affiche « Informations complémentaires →
  Exécuter quand même ». À expliquer dans le README, pour les débutants.
- Mise à jour automatique depuis les releases GitHub, comme les autres applis.
  Comme le dépôt est **privé**, il faudra soit un jeton, soit des releases
  publiques ailleurs. À décider.

### Le dossier de dépôt : tout ce qui y arrive est lu
L'appli bureau ne dépend pas que du téléphone : elle **surveille un dossier**
(crate `notify`), par défaut `~/Entrepôt MacDroid/`, réglable.
- Tout ce que le téléphone envoie y est rangé.
- Tout fichier de sauvegarde **déposé à la main** (glisser-déposer, Proton
  Drive, Syncthing, clé USB…) dans `~/Entrepôt MacDroid/À ranger/` est
  **reconnu tout seul** : par le magic `MONIVIE1` ou le nom `Moni-vie-*.monivie`,
  par `"format": "melodyx-backup"` pour MeloDyx, et par `"type": "nutrifood-sauvegarde"`
  (ou le nom `Nutrifood-*.json`) pour NutriFood. Il est alors rangé au bon endroit et pris en compte dans les stats.
- Un fichier non reconnu reste où il est et l'appli l'indique (« fichier
  inconnu »).

Résultat : même sans le téléphone, ou sur un ordi pas jumelé, il suffit de
mettre les sauvegardes dans ce dossier pour les consulter.

## 9. L'appli Android

- Package `app.entrepot` (debug `app.entrepot.debug`), Kotlin + Compose, même
  squelette que Nuage et Moni-vie (release.sh, autoupdate, R8).
- Écrans :
  1. **Accueil** : grosse pastille d'état de l'ordinateur (section 7), puis une
     ligne par appli : « Dernière sauvegarde locale : ce matin 08:30 · envoyée
     ✓ » ou « en attente (Mac en veille) ». Bouton **Envoyer maintenant**.
  2. **Premier lancement (assistant)** : ① ouvre l'Entrepôt sur ton ordi et
     clique « Jumeler » ; ② scanne le QR ; ③ choisis le dossier de Moni-vie
     (avec le nom attendu, `Moni-vie-….monivie`) ; ④ pareil pour MeloDyx et
     NutriFood (« passer » possible). Tester le parcours en débutant avant de
     publier.
  3. **Réglages** : ordinateur jumelé (rejumeler / oublier), dossiers,
     fréquence, notifications, Réveiller l'ordi.
  4. **Journal** : les 50 derniers événements, en clair.
- Batterie : pas de service permanent, seulement WorkManager. Pas de
  connexion s'il n'y a rien à envoyer, sauf quand l'écran Accueil est ouvert
  (on rafraîchit l'état toutes les 10 s, uniquement à l'écran).
- Pas de Google Play Services (GrapheneOS) : ZXing pour le QR, `NsdManager`
  pour Bonjour, OkHttp avec `CertificatePinner` ou un `TrustManager` maison
  qui épingle l'empreinte du certificat auto-signé.

## 10. Feuille de route

1. **v0.1 bureau** : serveur HTTPS + Bonjour + QR + rangement + dossier
   surveillé + icône de barre de menus (sans stats). Testable avec `curl`.
   GitHub Action qui produit `.dmg`, `.exe` et `.AppImage`.
2. **v0.1 Android** : jumelage + 1 dossier (Moni-vie) + envoi manuel + état.
3. **v0.2** : 3 dossiers, WorkManager horaire, journal, notifications.
4. **v0.3** : signal immédiat dans Moni-vie, MeloDyx et NutriFood
   (`SAUVEGARDE_PRETE`) ; MeloDyx en sauvegarde quotidienne.
5. **v0.4 bureau** : stats MeloDyx (JSON simple, bon premier essai).
6. **v0.5 bureau** : stats Moni-vie (déchiffrement + SQLite).
7. **v0.6** : stats NutriFood (format connu, section 3).
8. **Plus tard** : Wake-on-LAN, réveil programmé, élagage, plusieurs
   ordinateurs, PDF médecin depuis l'ordinateur.

## 11. Questions encore ouvertes

- ~~Format et emplacement des sauvegardes de NutriFood~~ : réglé (section 3).
- ~~Ethernet ou Wi-Fi ?~~ **Wi-Fi** : pas de Wake-on-LAN. → réveil programmé (section 12).
- ~~Apple TV ou HomePod ?~~ **Non** : pas de proxy de veille, donc « en veille » et « éteint »
  sont indiscernables ; le téléphone affiche « injoignable ».
- ~~Mises à jour avec un dépôt privé ?~~ Le dépôt est **public** : mises à jour depuis les
  releases GitHub (téléphone : installation directe ; ordinateur : bandeau « Télécharger »).

## 12. Ce qui a été fait (v1.0)

- **Version unique** pour le téléphone et l'ordinateur (tag `vX.Y.Z`) ; `scripts/release.sh`
  signe l'APK sur le Mac ; les paquets de l'ordinateur sont construits sur le Mac : `.app`
  Apple Silicon dans un `.zip` (pas de `.dmg`, pas d'Intel : choix de l'utilisateur), `.exe`
  (MinGW), `.AppImage` + `.zsync` (zig + conteneur ARM).
- **Réveil programmé** (Mac seulement pour l'instant) : `pmset repeat wakeorpoweron` à 3 h ;
  l'Entrepôt empêche la veille pendant 20 min après ; `reveilProgramme` est annoncé dans
  `/v1/etat` et le téléphone programme un envoi à l'heure du réveil + 5 min.
- **Signal immédiat** : NutriFood 1.1.3, MeloDyx 1.4.1 (qui passe aussi en sauvegarde
  quotidienne) ; Moni-vie : code poussé, à publier depuis le PC (clé de signature). Il faut
  déclarer `<queries><package android:name="app.entrepot"/></queries>` dans l'appli qui
  envoie, sinon Android 11+ bloque la diffusion.
- **Dépôt** (≥ 1.0.6) trouve ce dépôt grâce à l'étiquette GitHub `android` (langage
  principal : Rust).
- **Emplacement du dossier** réglable : tout est déplacé (renommage, ou copie vérifiée vers
  un autre disque), sans redémarrer.
- **Pas d'icône de zone de notification sous Linux** (elle demanderait GTK) : la fenêtre
  reste ouverte.
- Écart : `zxing-android-embedded` comme prévu ; jumelage aussi possible par le lien
  `entrepot://jumeler?…` (copié depuis l'ordinateur), pratique sans caméra.

## 13. Version 1.0.2 (2026-12-04)

- **Statistiques interactives** : chaque graphique se dessine en barres, ligne, courbe, aire ou
  camembert (choix retenu) ; couleurs fixes par mesure (palette validée pour les daltonismes) ;
  répartitions (repas, artistes, sport, phases de sommeil, origine des calories) en anneau.
- **Statistiques sur le téléphone** : `GET /v1/stats/{appli}?periode=day|week|month|year&date=AAAA-MM-JJ`
  renvoie le rapport calculé par l'ordinateur (même code que sa fenêtre, `bureau/src/datasets.rs`).
  Les sauvegardes Moni-vie étant chiffrées, seul l'ordinateur sait les lire (mot de passe retenu dans
  son trousseau, sinon réponse 423). Le téléphone garde les 60 dernières réponses pour l'hors-ligne.
- **Plusieurs ordinateurs** : le téléphone garde une liste (clé `ordis`), avec par empreinte son
  journal d'envois, son IP, son dernier contact, son réveil et « envois automatiques » oui/non.
  Les données 1.0.x (un seul ordinateur) sont reprises au premier lancement.
- **Quand envoyer** : dès que possible (défaut), toutes les 1/3/6/12 h, une fois par jour à partir
  d'une heure, ou à la main (`Schedule` dans `Model.kt`, testé). « Envoyer maintenant » ignore ce
  réglage et propose « Tous les ordinateurs » ou l'un d'eux.

## 14. Version 1.0.3 (2026-12-04)

- **Statistiques sur le téléphone sans ordinateur** : les calculs de `bureau/src/stats` sont portés en
  Kotlin (`android/.../stats/`). Le test `StatsParityTest` compare 48 rapports à ceux de l'ordinateur
  (`android/app/src/test/resources/reference`, régénérés par
  `ENTREPOT_REFERENCE=1 TZ=Europe/Paris cargo test reference_reports` dans `bureau/`) : toute
  modification d'un calcul se fait des deux côtés, puis on régénère les références.
  Le téléphone lit la dernière sauvegarde de chaque appli dans son dossier (chacune contient tout
  l'historique) ; sans sauvegarde sur le téléphone, il demande à l'ordinateur jumelé.
  Mot de passe Moni-vie retenu chiffré (clé AES du Keystore d'Android, `data/Secret.kt`).
- **Deux onglets** sur le téléphone : Envois (jumelage, état, envois) et Statistiques.
- **Rangement par année / mois / semaine** : `2026/12 - Décembre/Semaine 49 (30 nov. - 6 déc.)/`
  (semaine ISO, du lundi au dimanche ; le numéro garde l'ordre). L'ordinateur y déplace au démarrage
  les fichiers des versions précédentes ; Moni-vie, MeloDyx et NutriFood rangent de même dans leur
  dossier (`CalendarFolder.kt`, identique dans les trois). Entrepôt lit les dossiers et leurs
  sous-dossiers (4 niveaux).

## 15. Version 1.0.6 (2026-12-04)

- **Rangement des fichiers égarés** : sur l'ordinateur (`Store::reorganize`, au démarrage puis toutes les
  10 min), toute sauvegarde reconnue (nom ou contenu) qui n'est pas dans `appli / année / mois / semaine`
  y est déplacée, y compris une sauvegarde d'une autre appli ou posée à la racine ; doublon identique
  effacé, fichiers inconnus jamais touchés. Sur le téléphone (`data/Tidy.kt`, avant chaque envoi), même
  rangement dans les dossiers choisis, s'ils ont été choisis avec le droit d'écriture (depuis la 1.0.6 ;
  les anciens sont signalés dans Réglages, à choisir de nouveau). Entre deux dossiers d'applis : copie,
  vérification de la taille, puis effacement.
- **Fenêtre de l'ordinateur** : contenu centré (1 240 px au plus ; les marges d'egui étant limitées à
  127 px, on centre par un espace), menu plus étroit sous 900 px, navigation de période sous les boutons
  sous 620 px, graphiques sur 1 à 3 colonnes de même hauteur, sections réparties en colonnes (chaque
  section sous la plus courte).
- Les 3 applis : une sauvegarde **par jour** (vérifiée toutes les 6 h, faite si celle du jour manque),
  rangée dans sa semaine ; MeloDyx ≥ 1.4.5, NutriFood ≥ 1.1.7, Moni-vie ≥ 1.3.3.


## Photos et vidéos (1.0.11)

Demandé le 2026-12-04 : copier les photos du téléphone sur l'ordinateur, chiffrées « au cas où ».

- **Envoyées par l'Entrepôt** (pas par Pellicule) : même jumelage, mêmes ordinateurs, Wi-Fi seulement.
  Lecture par MediaStore (photos et vidéos, avec `ACCESS_MEDIA_LOCATION` pour garder le lieu de prise
  de vue). Rien n'est jamais effacé du téléphone.
- **Chiffrées sur le téléphone avant l'envoi** (`data/PhotoCrypto.kt`) : l'ordinateur ne les voit jamais
  en clair. Mot de passe choisi sur le téléphone ; seule la clé dérivée y est gardée (chiffrée par le
  Keystore). Format `ENTPHOT1` | itérations | sel | taille de bloc | préfixe de nonce, puis blocs
  AES-256-GCM de 1 Mo (détail dans `bureau/src/photos.rs`). PBKDF2-SHA256, 210 000 itérations.
- **Quand** : dès qu'une photo est prise (surveillance de la galerie par WorkManager, envoi 2 min après
  pour grouper une rafale), ou avec les sauvegardes selon « Quand envoyer ».
- **Ordinateur** : `Photos/AAAA/MM - Mois/<nom>.chiffre`, `GET /v1/photos` (noms déjà reçus),
  `PUT /v1/photos/{nom}?date=` (refusé si non chiffré). Page « Photos » : nombre, taille, et
  « Déchiffrer vers un dossier… » avec le mot de passe (même rangement, déjà copiées passées).
- Suivi des envois par ordinateur : `photos-envoyees-<empreinte>.txt` (clé = id:taille:date de modif.,
  une photo modifiée repart).

### Galerie sur l'ordinateur, onglet Photos sur le téléphone (1.0.20)

Demandé le 2026-12-08 : voir les photos **dans** DomoTech plutôt que tout déchiffrer dans un dossier.
- **Ordinateur** (`bureau/src/gallery.rs`) : page Photos verrouillée ; le mot de passe (vérifié sur la photo la plus
  récente) n'est gardé qu'en mémoire. Déverrouillée : Photos / Vidéos, vignettes par mois (déchiffrées et décodées en
  mémoire par 1 à 5 fils, orientation EXIF appliquée, 500 au plus gardées), photo en grand (← →, Échap), sélection
  (rond en haut à gauche ou Cmd/Ctrl + clic), « Enregistrer vers… » (copie lisible, « nom (2).jpg » si déjà pris),
  « Supprimer… » (fichier chiffré effacé, après confirmation). Vidéos et formats inconnus (HEIC) : déchiffrés dans
  `<temp>/DomoTech-lecture` et ouverts par l'appli de l'ordinateur ; ce dossier est vidé au verrouillage et au
  démarrage. Fermer la fenêtre reverrouille. L'ancien « Déchiffrer vers un dossier » est remplacé par la sélection.
- **Téléphone** (`ui/PhotosScreen.kt`) : onglet Photos entre Envois et Statistiques ; Photos / Vidéos (même choix
  que les applis dans Statistiques), ordinateur (s'il y en a plusieurs), filtre « Pas sur l'ordinateur ». Chaque
  vignette dit si l'ordinateur l'a **vraiment** (`GET /v1/photos`, sinon d'après le suivi du téléphone) ou si elle
  attend. Les photos choisies vont dans `photos-choisies-<empreinte>.txt` et partent même si l'envoi automatique
  est coupé (et vers un ordinateur sans envois automatiques : photos seulement), en arrière-plan sur le Wi-Fi.
  Déjà sur l'ordinateur : `PUT /v1/photos/{nom}?remplacer=1` remplace la copie.
- Une photo effacée sur l'ordinateur n'est **pas** renvoyée d'elle-même (sauf « Renvoyer celles effacées » ou un
  nouveau choix dans l'onglet Photos).

## DomoTech (1.0.13)

Demandé le 2026-12-07 : fusionner Entrepôt et Dépôt sous le nom **DomoTech** (c'est Entrepôt qui devient DomoTech,
une simple mise à jour).
- Téléphone : onglets **Apps** (le code de Dépôt, `apps/`), **Envois**, **Statistiques** ; réglages en sous-menus.
  « Actualiser » relit toujours les versions (le cache « rien poussé depuis » de Dépôt cachait une version publiée
  tard). Dépôt 1.0.8 propose d'installer DomoTech puis de se désinstaller.
- Envois : carte Photos (envoyées / restantes, bouton), envoi en arrière-plan avec notification (service de premier
  plan `dataSync` de WorkManager). Nouvelles sources **Medifiche** (`Medifiche-*.medifiche`, `MEDIFIC1`) et
  **Calendrimoi** (un seul fichier `Calendrimoi.sauvegarde`, `CALMOI01`, jamais déplacé ; envoyé sous
  `Calendrimoi-AAAA-MM-JJ.sauvegarde` pour garder un fichier par jour sur l'ordinateur). Pas de statistiques pour elles.
- **Calendrier (1.0.23)** : page « Calendrier » sur l'ordinateur (`bureau/src/calendar.rs`, `calview.rs`) qui lit la
  dernière sauvegarde Calendrimoi (mot de passe dans le trousseau, `("Entrepot MacDroid","calendrimoi")`) ; RRULE et
  jours fériés recopiés de Calendrimoi. Ajouts / modifications / suppressions gardés dans `calendrier-modifs.json`
  (dossier de config ; `pc` = identifiant de l'ordinateur, `ops` numérotées), servis chiffrés (`CALMOI01`, même mot de
  passe) par `GET /v1/calendrier/modifs` (204 si rien). Le téléphone ne fait que relayer (il ne peut pas lire) :
  broadcast explicite `app.calendrimoi.MODIFS_ORDINATEUR` (extra `donnees`, octets) à chaque passage, à l'ouverture de
  l'accueil (une fois par minute au plus) et quand Calendrimoi le prévient (`SAUVEGARDE_PRETE`, aussi à son ouverture).
  Calendrimoi applique les ops d'id > dernier appliqué (la version la plus récente gagne, `updated`), puis sa
  sauvegarde porte `"ordinateurs": {pc: dernier id}` : l'ordinateur oublie alors ces ops.
- **Rendez-vous en une phrase (1.2.0)** : `bureau/src/phrase.rs` = même logique que `QuickParse.kt` + `Villes.kt` de
  Calendrimoi, **à garder identiques** (mêmes phrases d'essai dans `phrase.rs` et `PlaceParseTest.kt`). « de X à Y » n'est
  un trajet que si X est une ville connue (`bureau/assets/villes.txt`), a la forme d'un nom de lieu, ou si la phrase a un
  mot de voyage (« Train ») : sinon « Anniversaire de Paul à Nice » partirait de Paul. Sans jour écrit : le jour choisi.
- **Calendrimoi embarqué (1.3.0)** : `calview.rs` (page, vues, recherche, options), `caledit.rs` (formulaire, une date d'une
  série), `habits.rs` (= habitudes et recherche de Calendrimoi, à garder identiques), `travel.rs` (= `net/Travel.kt`),
  `tripui.rs` (trajet et adresses à l'écran), `calsettings.rs` (réglages propres à l'ordinateur ; vides = ceux du téléphone).
  - Trajets : OpenStreetMap (Nominatim puis Photon pour les adresses, OSRM pour la route), hors circulation. Seuls le
    départ et le lieu partent. Rien n'est demandé tant qu'une ville est en train d'être écrite.
  - Rappels (`reminders.rs`) : Linux = notification du bureau avec boutons. Mac et Windows = **notre propre petite
    fenêtre** (second exemplaire lancé avec `--rappel`), car macOS refuse les notifications d'une appli sans compte
    développeur Apple. Il faut que DomoTech tourne ; sous Linux, pas d'icône de zone de notification, donc fenêtre
    ouverte ou réduite.
  - Restent sur le téléphone : import et export `.ics`, création de calendriers et abonnements, position GPS.
  - Essais : `cargo run --example calendrier_demo` fabrique un calendrier inventé ; `ENTREPOT_CAPTURE=<png>` (version
    de développement) enregistre la fenêtre, même écran verrouillé.
  - Tailles de fenêtre (1.3.1) : cases du mois calculées sur la largeur **et** la hauteur (`columns`, `weeks`, `room`),
    détail du jour à côté seulement s'il reste 900 px, sinon dessous ; un texte trop long finit par « … »
    (`look::elided`), jamais coupé au bord. À vérifier avec `ENTREPOT_TAILLE=640x480,900x700,1080x760,1400x900`, qui
    redimensionne la même fenêtre et enregistre une capture par taille (`ENTREPOT_JOUR_ESSAI=AAAA-MM-JJ` : jour montré).
- Ordinateur : nom DomoTech, fichiers `DomoTech-Mac.zip`, `DomoTech.exe`, `DomoTech-x86_64.AppImage`. La mise à jour
  se télécharge et s'installe (AppImage remplacée, .exe renommé puis remplacé, .app remplacée dans son dossier),
  puis l'appli se relance ; le lancement automatique est repointé à chaque démarrage.
  Mac : la commande qui relance l'appli doit rester dans **son propre groupe** (`process_group(0)`). Lancée par macOS à
  l'ouverture de session, l'appli voit tout son groupe arrêté dès qu'elle se ferme (relance tuée jusqu'à la 1.1.2).


## MeloDyx sur iPhone (2026-12-07)

MeloDyx pour iPhone envoie lui-même sa sauvegarde à l'ordinateur (pas de DomoTech sur iPhone) : il scanne le QR
« Jumeler un téléphone », épingle le certificat et appelle `PUT /v1/depot/melodyx/MeloDyx-iPhone-AAAA-MM-JJ.json`.
L'ordinateur garde une sauvegarde par jour **et par appareil** (`store::device_of` : le nom avant la date) et, pour
les statistiques, fusionne la plus récente de chaque appareil (`melodyx::merge_texts`, mêmes règles que
`docs/SYNCHRO.md` de MeloDyx : écoutes réunies par date + titre, totaux au plus grand, playlists réunies).


## Mises à jour signées de l'appli Rust (1.3.3)

Demande de l'utilisateur (2026-12-26) : l'appli Rust doit vérifier ses mises à jour. Chaque fichier d'ordinateur d'une version
a son `.sig` : signature Ed25519 de « DomoTech {fichier} {version} » suivi du SHA-256 du contenu (`bureau/src/signature.rs`).
Sans signature valable, rien n'est installé. La clé `mac/signature-maj.cle` est **sur le Mac de publication seulement** (jamais
dans le dépôt ni dans GitHub Actions, à sauvegarder : perdue, plus aucune mise à jour automatique). `scripts/release.sh` crée
donc un brouillon, attend les fichiers de GitHub Actions, les signe ici, puis publie. La 1.3.3 elle-même est encore installée
par l'ancien code, qui ne vérifie pas ; la protection commence à la version suivante.

## DomoTech pour Mac en Swift (branche `macOS`, 2026-12-26)

Demande de l'utilisateur : une appli Mac native, au visuel proche de Santé, pour suivre santé, sport et repas depuis
l'iPhone. Elle remplace seulement Moni-vie et Moni-sport ; Calendrimoi, NutriFood et MéloDyx restent. **Pas d'onglet
Photos** (AirDrop suffit). L'appli Rust reste l'appli de Mac/Linux/Windows sur `main`.

- **Découpage** : `bureau/` (crate `entrepot`) sert de moteur sans sa fenêtre (`default-features = false`) ; `mac/moteur`
  ajoute santé, sport et iPhone, et s'expose en C (`dt_demarre`, `dt_appel` en JSON, `dt_libere`) ; `mac/Sources` =
  SwiftUI, Swift Charts, MapKit. Une correction du moteur va d'abord dans `bureau/`, sur les deux branches.
- **Même dossier de réglages, trousseau, port et sauvegardes** que l'appli Rust : les téléphones restent reliés, mais une
  seule des deux peut tourner (verrou `instance`).
- **Santé** : HealthKit n'existe pas sur Mac, donc c'est Moni-vie iPhone (≥ 1.7.0) qui envoie. Rangée dans
  `sante/sante.dat` et `sante/traces/`, AES-256-GCM, clé dans le trousseau. Clé perdue = renvoyer depuis l'iPhone.
- **Protocole iPhone v2** (port 47823, `_domotech._tcp`, écrit en tête de `mac/moteur/src/iphone.rs`, côté iPhone dans
  `MacLink.swift`) : l'iPhone s'engage sur sa clé (empreinte) avant de voir celle du Mac, puis code à 6 chiffres à
  comparer ; chaque message a un numéro croissant et un sceau HMAC vérifié **avant** de lire le corps. 32 connexions au plus,
  coupées après 3 min de silence.
- **Mises à jour** : versions `macos-vX.Y.Z`, jamais « latest » (le téléphone et l'appli Rust y cherchent les leurs).
  Fichier signé Ed25519 par `mac/signature-maj.cle` (**sur le Mac de publication seulement, à sauvegarder**) ; l'appli refuse
  un fichier non signé. Publier : `mac/release.sh x.y.z "notes"`.
- **Signature Apple** : aucune (ad hoc, avec « hardened runtime »). Le certificat de développement contient l'adresse
  e-mail : ne jamais l'utiliser pour une version publique. Conséquences : « Ouvrir quand même » à la première ouverture,
  accès au trousseau redemandé après une mise à jour, rappels dans notre propre petite fenêtre.
- **Ce qui sort du Mac** : GitHub (mises à jour), OpenStreetMap (adresses et trajets, si demandé), Apple Plans (fond de
  carte d'une séance : Apple voit la zone affichée). Jamais les données de santé.
- **Audit (2.0.0)** : `cargo audit` sans vulnérabilité (`quick-xml` et `serde_json` mis à jour ; restent des paquets « non
  maintenus », dont chrono). Requêtes sans sceau, tailles et numéros absurdes, chemins inconnus refusés sur l'appli en marche.
  Mesuré : fenêtre ouverte en 0,65 s ; 64 Mo fenêtre ouverte, 49 Mo fermée ; processeur à 0,3-0,4 % au repos.
- **Protocole v2 partout (2.1.0)** : Moni-vie Android ≥ 1.11.0 et Moni-sport ≥ 1.5.0 parlent le même (`LinkV2.kt`), avec
  Moni-vie iPhone ≥ 1.6.0. Les anciens jumelages Android sont abandonnés : relier une fois. Des valeurs de test identiques
  sont vérifiées dans les trois codes (`valeurs_communes_aux_trois_applis`, `testSharedValues`, `sharedValues`).
- **Calendrier de l'iPhone (2.1.0)** : `POST /v2/agenda`, un sens (Mac → iPhone), 30 jours en arrière et un an en avant,
  chaque date d'une série à part, sans jours fériés ni abonnements. L'iPhone les range dans un calendrier « DomoTech » à lui
  et ne touche qu'aux évènements qu'il a marqués (`domotech://rdv/…`). Rien n'est renvoyé si l'empreinte n'a pas changé.
- **Réveil de l'iPhone (2.1.0)** : un compte Apple gratuit n'a pas les notifications push. Le Mac est donc un périphérique
  Bluetooth (`Reveil.swift`) auquel Moni-vie reste abonnée ; il n'envoie qu'un octet (1 santé, 2 calendrier), avec des
  identifiants tirés de la clé du jumelage. iPhone verrouillé : Santé est illisible, la demande est refaite toutes les
  2 minutes pendant 30 minutes. Impossible à essayer au simulateur (pas de Bluetooth).
- **Plusieurs Mac (Moni-vie iPhone ≥ 1.7.0)** : l'iPhone garde un jumelage par Mac et envoie à chacun ; un seul Mac remplit son
  calendrier. Relier de nouveau le même Mac remplace l'ancien jumelage.
- **Repas venus de Santé (2.2.0)** : MyFitnessPal, Bevel, Yazio… écrivent dans Santé ; Moni-vie envoie chaque aliment
  (`<Food …/>`) et les totaux du jour. `mac/moteur/src/repas.rs` ; les totaux de Santé font foi, les aliments servent au détail.
  La page Repas choisit entre Santé et NutriFood quand les deux existent.
- **Analyses (2.2.0, `mac/moteur/src/analyse.rs`)** : récupération, sommeil, charge (TRIMP de Banister, 7 jours contre 28), énergie
  et poids, faits de la semaine, liens entre habitudes et mesures. Règles : comparer la personne à elle-même ; ne rien afficher
  sans assez de jours ; un lien doit résister au hasard (Spearman sur l'écart à la tendance de 4 semaines, nombre de jours corrigé
  de l'autocorrélation, Benjamini-Hochberg à 5 %) et se dit « va ensemble », jamais « cause ».
- **Apparence (2.2.0)** : barre d'outils de SwiftUI (`sceneBridgingOptions`), donc le verre de macOS 26 et plus. Dans cette
  fenêtre gérée à la main, ni le bouton de la barre latérale ni celui de retour ne sont fournis : `BoutonBarre` et `PageOuverte`.
- **Essais** : `ESSAI=1 mac/build.sh release` garde les variables `ENTREPOT_*` (`PAGE`, `TAILLE`, `CAPTURE`, `MESURE`,
  `PERIODE`, `JUMELAGE`…) ; toujours avec un `HOME` à part. `cargo run --example sante_demo` invente 400 jours de santé.
  Les tests ne doivent jamais lire le vrai trousseau (macOS ouvre une fenêtre et le test attend).
