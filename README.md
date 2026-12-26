# DomoTech

> ## 🍎 Branche `macOS` : DomoTech pour Mac, en Swift
>
> Une vraie appli Mac (SwiftUI) avec tes données de l'**iPhone et de l'Apple Watch** : **Santé** (anneaux, sommeil,
> cœur, poids, tendances…), **Sport** (séances, tracés, records), **Repas** (NutriFood, ou une appli qui écrit dans Santé comme MyFitnessPal), **Musique** (MéloDyx) et
> **Calendrier** (Calendrimoi). L'onglet **Analyses** dit où tu en es (récupération, sommeil, charge d'entraînement, énergie), ce
> qui a changé cette semaine et ce qui va ensemble dans tes habitudes. Rien ne passe par Internet : l'iPhone envoie au Mac par le Wi-Fi, chiffré.
>
> <img src="docs/captures/mac-resume.png" width="49%" alt="Résumé"> <img src="docs/captures/mac-analyses.png" width="49%" alt="Analyses">
> <img src="docs/captures/mac-sante.png" width="49%" alt="Santé"> <img src="docs/captures/mac-nuit.png" width="49%" alt="Une nuit">
> <img src="docs/captures/mac-sport.png" width="49%" alt="Sport"> <img src="docs/captures/mac-repas.png" width="49%" alt="Repas">
> <img src="docs/captures/mac-calendrier.png" width="49%" alt="Calendrier"> *(données inventées)*
>
> **Installer** (Mac Apple Silicon, macOS 14 ou plus récent)
> 1. Dans les [versions](../../releases), prends `DomoTech-Swift.zip` de la plus récente version « pour Mac (Swift) », ouvre-le et
>    glisse DomoTech dans Applications.
> 2. Elle n'est pas signée par Apple : à la première ouverture macOS la bloque. Va dans **Réglages Système ›
>    Confidentialité et sécurité** et choisis **Ouvrir quand même**.
> 3. Quitte l'ancienne DomoTech (elles ne peuvent pas tourner ensemble). Réglages, sauvegardes et téléphones reliés sont repris.
> 4. Si macOS demande l'accès au **trousseau**, choisis **Toujours autoriser** (tes mots de passe de sauvegarde y sont). Il
>    peut le redemander après une mise à jour.
> 5. Pour la santé : sur l'iPhone, installe [Moni-vie](https://github.com/TmzVQS/Monivie/tree/iOS) 1.7.0 ou plus récent. Sur le
>    Mac : **Relier › Relier l'iPhone** ; sur l'iPhone : **Ajouter un appareil › DomoTech sur Mac** (à faire pour chaque Mac). Vérifie que les deux codes sont identiques.
>    Tes rendez-vous iront aussi dans un calendrier « DomoTech » de l'iPhone, et **Demander à l'iPhone** met tes données à jour
>    (accepte le Bluetooth sur les deux appareils).
>
> L'appli Rust (Mac, Linux, Windows) décrite ci-dessous **continue d'exister** ; elle est sur la branche `main`.

> **Entrepôt MacDroid s'appelle maintenant DomoTech**, et il réunit aussi **Dépôt** : un onglet **Apps** installe et
> met à jour les applis Android de [TmzVQS](https://github.com/TmzVQS). Si tu avais Entrepôt, il suffit de le mettre à
> jour (tes réglages et ton jumelage sont gardés) ; tu peux ensuite désinstaller Dépôt. Sur l'ordinateur, télécharge
> DomoTech une fois depuis la [dernière version](../../releases/latest) : il se mettra ensuite à jour tout seul.

> 🍎 **iPhone et Mac ?** Une version Mac en Swift, avec Santé, Sport, Repas, Musique et Calendrier, est sur la
> [branche macOS](https://github.com/TmzVQS/DomoTech/tree/macOS) (fichier `DomoTech-Swift.zip` des versions « pour Mac (Swift) »).

Quatre onglets sur le téléphone : **Apps** (installer et mettre à jour les applis), **Envois** (sauvegardes et photos
vers l'ordinateur), **Photos** (choisir des photos à envoyer) et **Statistiques**. Affichage clair ou sombre, au choix
dans Réglages › Apparence.

Les sauvegardes de **Moni-vie**, **Moni-sport**, **MeloDyx**, **NutriFood**, **Medifiche** et **Calendrimoi** partent toutes seules
du téléphone Android vers ton ordinateur (Mac, Linux ou Windows), par le **Wi-Fi de
la maison**. L'ordinateur garde tout l'historique et affiche les **statistiques** de
chaque appli en grand.

Pas de compte, pas de cloud : les fichiers vont directement du téléphone à
l'ordinateur jumelé, chiffrés (HTTPS avec certificat épinglé), et rien ne part en 4G.

<p>
<img src="docs/captures/bureau-nutrifood.png" width="49%" alt="Statistiques NutriFood sur l'ordinateur">
<img src="docs/captures/bureau-melodyx-clair.png" width="49%" alt="Statistiques MeloDyx, thème clair">
</p>
<p>
<img src="docs/captures/bureau-graphique.png" width="66%" alt="Statistiques Moni-vie sur l'ordinateur">
<img src="docs/captures/telephone-statistiques.png" width="30%" alt="Statistiques sur le téléphone">
</p>

## Ce que ça fait

| | |
|---|---|
| 📲 **Téléphone** | Surveille les dossiers de sauvegarde des trois applis et envoie ce qui est nouveau. **Quand ?** Au choix dans Réglages : dès qu'une sauvegarde est prête (les applis préviennent Entrepôt, sinon au plus tard dans l'heure), toutes les 1, 3, 6 ou 12 heures, une fois par jour à partir d'une heure choisie, ou seulement à la main. Affiche l'état de chaque ordinateur : en ligne, envoi en cours, injoignable, pas sur le Wi-Fi. |
| 🖥️ **Plusieurs ordinateurs** | Deux Mac, un PC sous Windows et Linux… : chaque ordinateur se jumelle avec son QR code (un PC en double démarrage compte pour deux). Chacun peut recevoir les envois automatiques ou seulement ceux faits à la main, et « Envoyer maintenant » demande à qui envoyer. |
| 💻 **Ordinateur** | Reçoit, range par appli et par date dans `~/Entrepôt MacDroid/` (emplacement réglable, par exemple sur un autre disque), garde tout. Icône dans la barre de menus (Mac, Windows), démarrage avec la session. |
| 📊 **Statistiques** | Sur l'ordinateur **et sur le téléphone** (onglet « Statistiques », calculées à partir des sauvegardes du téléphone lui-même, même sans ordinateur ni jumelage), par jour, semaine, mois ou année, avec récapitulatif, chiffres clés et comparaison avec la période d'avant. Graphiques en couleur au choix (barres, ligne, courbe, aire, camembert), avec moyenne et objectif ; un clic (ou un toucher) donne la valeur et mène au détail du jour. Le téléphone garde une copie pour les revoir quand l'ordinateur dort. **NutriFood** : calories, protéines/glucides/lipides, repères, repas, aliments, poids. **MeloDyx** : temps d'écoute, artistes et titres préférés, heures d'écoute, découvertes, playlists. **Moni-vie** : toutes les mesures (sommeil, cœur, poids, activité…) et le sport (distance et dénivelé des sorties GPS, une seule fois même si Health Connect les recopie). **Moni-sport** : le sport en tête (séances, distance, dénivelé, durée, comparés à la période d'avant), puis le détail par activité. |
| 🗂️ **Rangement** | Sur l'ordinateur, chaque sauvegarde est rangée par année, mois et semaine : `NutriFood/2026/12 - Décembre/Semaine 49 (30 nov. - 6 déc.)/`. Moni-vie, MeloDyx (1.4.2) et NutriFood (1.1.4) rangent aussi leurs sauvegardes ainsi sur le téléphone ; Entrepôt les retrouve dans les sous-dossiers, même déplacés, et remet à sa place une sauvegarde égarée (par exemple une sauvegarde Moni-vie posée dans le dossier MeloDyx), sur l'ordinateur comme sur le téléphone. |
| 🔒 **Moni-vie et Moni-sport chiffrés** | Les sauvegardes Moni-vie et Moni-sport restent chiffrées sur l'ordinateur ; le mot de passe de sauvegarde de chaque appli est demandé une fois pour afficher les statistiques (et peut être retenu : dans le trousseau de l'ordinateur, et chiffré par le Keystore d'Android sur le téléphone). |
| 📅 **Calendrier** | Page « Calendrier » sur l'ordinateur : les rendez-vous de **Calendrimoi** en vue Mois, Semaine, Jour, Agenda ou Année, avec une recherche. **Temps de trajet** et heure de départ, villes et adresses proposées pendant la frappe, vos habitudes reprises, et des **rappels sur l'ordinateur**. On écrit un rendez-vous **en une phrase**, comme dans Calendrimoi : « Dentiste de Lyon à Paris mardi de 8h à 10h » remplit le titre, le départ, le lieu, le jour et les heures. On peut aussi en **ajouter, modifier ou supprimer** à la main : ils partent au téléphone à son prochain passage (même Wi-Fi), chiffrés avec le mot de passe de sauvegarde de Calendrimoi, et Calendrimoi les applique tout seul. Un rendez-vous modifié entre-temps sur le téléphone garde la version du téléphone. |
| 📂 **Dossier « À ranger »** | Une sauvegarde déposée à la main (clé USB, cloud…) est reconnue et rangée toute seule, même sans téléphone. |
| 🌙 **Quand l'ordinateur dort** | Un ordinateur en veille ne reçoit rien. Sur Mac, l'Entrepôt peut le réveiller chaque nuit à 3 h pour 20 minutes : le téléphone le sait et envoie juste après. |

## Installer

Télécharge la [dernière version](https://github.com/TmzVQS/EntrepotMacDroid/releases/latest) :

- **Téléphone** : `Entrepot-x.y.z.apk` (ou avec [Dépôt](https://github.com/TmzVQS/Depot)). Sur GrapheneOS, laisse l'autorisation « Réseau » activée.
- **Mac** (Apple Silicon : M1 et plus récents) : `Entrepot-MacDroid-Mac.zip`. Double-clique dessus : l'appli « Entrepôt MacDroid » apparaît, glisse-la dans Applications. Elle n'est pas signée par Apple : la première fois, **clic droit sur l'appli → Ouvrir → Ouvrir**.
- **Windows** : `Entrepot-MacDroid.exe`. Windows peut afficher « Windows a protégé votre ordinateur » : **Informations complémentaires → Exécuter quand même**. Autorise-le sur les réseaux privés si le pare-feu le demande.
- **Linux** : `Entrepot-MacDroid-x86_64.AppImage`, rends-le exécutable (`chmod +x`) et lance-le.

Ensuite, une seule fois :

1. Sur l'ordinateur, ouvre l'Entrepôt : la page « Jumeler un téléphone » affiche un QR code.
2. Sur le téléphone, ouvre Entrepôt et touche « Scanner le QR code ».
3. Choisis les dossiers où Moni-vie, Moni-sport, MeloDyx et NutriFood rangent leurs sauvegardes.

C'est tout : le téléphone et l'ordinateur doivent seulement être sur le même Wi-Fi.

Les mises à jour sont proposées dans chaque appli (téléphone et ordinateur).

## Pour les développeurs

- `android/` : Kotlin + Compose ([détails](android/README.md)).
- `bureau/` : Rust + egui, un seul code pour macOS, Linux et Windows ([détails](bureau/README.md)).
- Conception et protocole : [docs/CONCEPTION.md](docs/CONCEPTION.md).
- Publication : `scripts/release.sh x.y.z "notes"` (APK signé sur le Mac) ; les paquets de l'ordinateur (`.zip` Mac, `.exe`, `.AppImage`) se construisent sur le Mac (voir [bureau/README.md](bureau/README.md)).

## Licence

GPL 3.0.

La police Inter (`bureau/assets/fonts`, réduite aux caractères latins) est sous licence SIL Open Font License 1.1 (`OFL.txt`).
