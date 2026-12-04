# Entrepôt MacDroid

Les sauvegardes de **Moni-vie**, **MeloDyx** et **NutriFood** partent toutes seules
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
<img src="docs/captures/bureau-graphique.png" width="66%" alt="Calories jour par jour et repères">
<img src="docs/captures/telephone-premier-lancement.png" width="30%" alt="Premier lancement sur le téléphone">
</p>

## Ce que ça fait

| | |
|---|---|
| 📲 **Téléphone** | Surveille les dossiers de sauvegarde des trois applis et envoie ce qui est nouveau : juste après chaque sauvegarde (les applis préviennent Entrepôt), sinon au plus tard dans l'heure. Affiche l'état de l'ordinateur : en ligne, envoi en cours, injoignable, pas sur le Wi-Fi. |
| 💻 **Ordinateur** | Reçoit, range par appli et par date dans `~/Entrepôt MacDroid/` (emplacement réglable, par exemple sur un autre disque), garde tout. Icône dans la barre de menus (Mac, Windows), démarrage avec la session. |
| 📊 **Statistiques** | Par jour, semaine, mois ou année, avec récapitulatif, graphiques et comparaison avec la période d'avant. **NutriFood** : calories, protéines/glucides/lipides, repères, repas, aliments, poids. **MeloDyx** : temps d'écoute, artistes et titres préférés, heures d'écoute, découvertes, playlists. **Moni-vie** : toutes les mesures (sommeil, cœur, poids, activité…) et le sport. |
| 🔒 **Moni-vie chiffré** | Les sauvegardes Moni-vie restent chiffrées sur l'ordinateur ; le mot de passe de sauvegarde est demandé une fois pour afficher les statistiques (et peut être retenu dans le trousseau). |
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
3. Choisis les dossiers où Moni-vie, MeloDyx et NutriFood rangent leurs sauvegardes.

C'est tout : le téléphone et l'ordinateur doivent seulement être sur le même Wi-Fi.

Les mises à jour sont proposées dans chaque appli (téléphone et ordinateur).

## Pour les développeurs

- `android/` : Kotlin + Compose ([détails](android/README.md)).
- `bureau/` : Rust + egui, un seul code pour macOS, Linux et Windows ([détails](bureau/README.md)).
- Conception et protocole : [docs/CONCEPTION.md](docs/CONCEPTION.md).
- Publication : `scripts/release.sh x.y.z "notes"` (APK signé sur le Mac) ; les paquets de l'ordinateur (`.zip` Mac, `.exe`, `.AppImage`) se construisent sur le Mac (voir [bureau/README.md](bureau/README.md)).

## Licence

GPL 3.0.
