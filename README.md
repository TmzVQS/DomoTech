# DomoTech

**Les sauvegardes et les statistiques de tes applis Android, sur ton ordinateur : Mac, Linux (Bazzite compris) et Windows.**

| Tu as… | Prends… |
|---|---|
| un **téléphone Android**, et un Mac, un PC Linux ou Windows | **DomoTech** (cette page) |
| un **iPhone** et un **Mac** | **[DomoTech-Swift](https://github.com/TmzVQS/DomoTech-Swift)**, faite pour macOS, avec Santé, Sport et Repas |

Sur un Mac, les deux se servent des mêmes sauvegardes, mais une seule peut tourner à la fois.

<p>
<img src="docs/captures/bureau-nutrifood.png" width="49%" alt="Statistiques NutriFood sur l'ordinateur">
<img src="docs/captures/bureau-calendrier.png" width="49%" alt="Calendrier sur l'ordinateur">
<img src="docs/captures/bureau-melodyx.png" width="49%" alt="Statistiques MeloDyx sur l'ordinateur">
<img src="docs/captures/bureau-sombre.png" width="49%" alt="Thème sombre">
</p>

*(données inventées)*

Quatre onglets sur le téléphone : **Apps** (installer et mettre à jour les applis), **Envois** (sauvegardes et photos
vers l'ordinateur), **Photos** (choisir des photos à envoyer) et **Statistiques**. Affichage clair ou sombre, au choix
dans Réglages › Apparence.

Les sauvegardes de **Moni-vie**, **Moni-sport**, **MeloDyx**, **NutriFood**, **Medifiche** et **Calendrimoi** partent toutes seules
du téléphone Android vers ton ordinateur (Mac, Linux ou Windows), par le **Wi-Fi de
la maison**. L'ordinateur garde tout l'historique et affiche les **statistiques** de
chaque appli en grand.

Pas de compte, pas de cloud : les fichiers vont directement du téléphone à
l'ordinateur jumelé, chiffrés (HTTPS avec certificat épinglé), et rien ne part en 4G.

<img src="docs/captures/telephone-statistiques.png" width="30%" alt="Statistiques sur le téléphone">

## Ce que ça fait

| | |
|---|---|
| 📲 **Téléphone** | Surveille les dossiers de sauvegarde des applis et envoie ce qui est nouveau. **Quand ?** Au choix dans Réglages : dès qu'une sauvegarde est prête (les applis préviennent DomoTech, sinon au plus tard dans l'heure), toutes les 1, 3, 6 ou 12 heures, une fois par jour à partir d'une heure choisie, ou seulement à la main. Affiche l'état de chaque ordinateur : en ligne, envoi en cours, injoignable, pas sur le Wi-Fi. |
| 🖥️ **Plusieurs ordinateurs** | Deux Mac, un PC sous Windows et Linux… : chaque ordinateur se jumelle avec son QR code (un PC en double démarrage compte pour deux). Chacun peut recevoir les envois automatiques ou seulement ceux faits à la main, et « Envoyer maintenant » demande à qui envoyer. |
| 💻 **Ordinateur** | Reçoit, range par appli et par date dans `~/Entrepôt MacDroid/` (emplacement réglable, par exemple sur un autre disque), garde tout. Icône dans la barre de menus (Mac, Windows), démarrage avec la session. |
| 📊 **Statistiques** | Sur l'ordinateur **et sur le téléphone** (onglet « Statistiques », calculées à partir des sauvegardes du téléphone lui-même, même sans ordinateur ni jumelage), par jour, semaine, mois ou année, avec récapitulatif, chiffres clés et comparaison avec la période d'avant. Graphiques en couleur au choix (barres, ligne, courbe, aire, camembert), avec moyenne et objectif ; un clic (ou un toucher) donne la valeur et mène au détail du jour. Le téléphone garde une copie pour les revoir quand l'ordinateur dort. **NutriFood** : calories, protéines/glucides/lipides, repères, repas, aliments, poids. **MeloDyx** : temps d'écoute, artistes et titres préférés, heures d'écoute, découvertes, playlists. **Moni-vie** : toutes les mesures (sommeil, cœur, poids, activité…) et le sport (distance et dénivelé des sorties GPS, une seule fois même si Health Connect les recopie). **Moni-sport** : le sport en tête (séances, distance, dénivelé, durée, comparés à la période d'avant), puis le détail par activité. |
| 🗂️ **Rangement** | Sur l'ordinateur, chaque sauvegarde est rangée par année, mois et semaine : `NutriFood/2026/12 - Décembre/Semaine 49 (30 nov. - 6 déc.)/`. Moni-vie, MeloDyx (1.4.2) et NutriFood (1.1.4) rangent aussi leurs sauvegardes ainsi sur le téléphone ; DomoTech les retrouve dans les sous-dossiers, même déplacés, et remet à sa place une sauvegarde égarée (par exemple une sauvegarde Moni-vie posée dans le dossier MeloDyx), sur l'ordinateur comme sur le téléphone. |
| 🔒 **Moni-vie et Moni-sport chiffrés** | Les sauvegardes Moni-vie et Moni-sport restent chiffrées sur l'ordinateur ; le mot de passe de sauvegarde de chaque appli est demandé une fois pour afficher les statistiques (et peut être retenu : dans le trousseau de l'ordinateur, et chiffré par le Keystore d'Android sur le téléphone). |
| 📅 **Calendrier** | Page « Calendrier » sur l'ordinateur : les rendez-vous de **Calendrimoi** en vue Mois, Semaine, Jour, Agenda ou Année, avec une recherche. **Temps de trajet** et heure de départ, villes et adresses proposées pendant la frappe, vos habitudes reprises, et des **rappels sur l'ordinateur**. On écrit un rendez-vous **en une phrase**, comme dans Calendrimoi : « Dentiste de Lyon à Paris mardi de 8h à 10h » remplit le titre, le départ, le lieu, le jour et les heures. On peut aussi en **ajouter, modifier ou supprimer** à la main : ils partent au téléphone à son prochain passage (même Wi-Fi), chiffrés avec le mot de passe de sauvegarde de Calendrimoi, et Calendrimoi les applique tout seul. Un rendez-vous modifié entre-temps sur le téléphone garde la version du téléphone. |
| 📂 **Dossier « À ranger »** | Une sauvegarde déposée à la main (clé USB, cloud…) est reconnue et rangée toute seule, même sans téléphone. |
| 🌙 **Quand l'ordinateur dort** | Un ordinateur en veille ne reçoit rien. Sur Mac, DomoTech peut le réveiller chaque nuit à 3 h pour 20 minutes : le téléphone le sait et envoie juste après. |

## Installer

Télécharge la [dernière version](https://github.com/TmzVQS/DomoTech/releases/latest) :

- **Téléphone** : `DomoTech-x.y.z.apk`. Sur GrapheneOS, laisse l'autorisation « Réseau » activée.
- **Mac** (Apple Silicon : M1 et plus récents) : `DomoTech-Mac.zip`. Double-clique dessus : l'appli DomoTech apparaît, glisse-la dans Applications. Elle n'est pas signée par Apple : la première fois, macOS la bloque. Va dans **Réglages Système › Confidentialité et sécurité** et choisis **Ouvrir quand même**.
- **Windows** : `DomoTech.exe`. Windows peut afficher « Windows a protégé votre ordinateur » : **Informations complémentaires → Exécuter quand même**. Autorise-le sur les réseaux privés si le pare-feu le demande.
- **Linux** (Bazzite, Fedora, Ubuntu…) : `DomoTech-x86_64.AppImage`, rends-le exécutable (`chmod +x`) et lance-le.

Ensuite, une seule fois :

1. Sur l'ordinateur, ouvre DomoTech : la page « Jumeler un téléphone » affiche un QR code.
2. Sur le téléphone, ouvre DomoTech et touche « Scanner le QR code ».
3. Choisis les dossiers où Moni-vie, Moni-sport, MeloDyx et NutriFood rangent leurs sauvegardes.

C'est tout : le téléphone et l'ordinateur doivent seulement être sur le même Wi-Fi.

Les mises à jour sont proposées dans chaque appli (téléphone et ordinateur).

Si tu avais **Entrepôt MacDroid** ou **Dépôt** : DomoTech les remplace tous les deux et garde tes réglages et ton jumelage.

## Pour les développeurs

- `android/` : Kotlin + Compose ([détails](android/README.md)).
- `bureau/` : Rust + egui, un seul code pour macOS, Linux et Windows ([détails](bureau/README.md)).
- Conception et protocole : [docs/CONCEPTION.md](docs/CONCEPTION.md).
- Publication : `scripts/release.sh x.y.z "notes"` (APK signé sur le Mac) ; les paquets de l'ordinateur (`.zip` Mac, `.exe`, `.AppImage`) se construisent sur le Mac (voir [bureau/README.md](bureau/README.md)).

## Licence

GPL 3.0.

La police Inter (`bureau/assets/fonts`, réduite aux caractères latins) est sous licence SIL Open Font License 1.1 (`OFL.txt`).
