# Entrepôt MacDroid

Sauvegarde automatique, par le Wi-Fi de la maison, des données de
**Moni-vie**, **MeloDyx** et **NutriFood** du téléphone Android vers
l'ordinateur perso (macOS, Linux ou Windows), avec consultation des
statistiques sur l'ordinateur.

- **Téléphone** (`android/`) : lit les dossiers où les trois applis rangent
  leurs sauvegardes, envoie les nouvelles dès que possible (au moins une fois
  par jour) et affiche l'état de l'ordinateur (en ligne, en veille,
  injoignable…).
- **Ordinateur** (`bureau/`) : appli Rust/egui (`.app`, `.exe`, `.AppImage`)
  dans la barre de menus. Elle reçoit les sauvegardes, les range, garde tout
  l'historique, lit aussi un dossier de dépôt manuel et affiche les stats.
- Jumelage en scannant un QR code. Pas de compte, pas de cloud, rien ne sort
  de la maison.

> État : **conception**, pas encore de code. Tout est dans
> [docs/CONCEPTION.md](docs/CONCEPTION.md).
