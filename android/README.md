# Entrepôt pour Android

Kotlin + Compose (package `app.entrepot`). Voir
[../docs/CONCEPTION.md](../docs/CONCEPTION.md), section 9.

- Premier lancement : scanner le QR code de l'ordinateur (ZXing, sans services Google) ou
  coller le lien `entrepot://jumeler?…`, puis choisir le dossier de chaque appli.
- Accueil : état de l'ordinateur (rafraîchi toutes les 10 s à l'écran seulement), une ligne
  par appli, « Envoyer maintenant », heure du réveil programmé de l'ordinateur.
- Envoi en HTTPS, certificat épinglé (empreinte du QR code) et jeton ; WorkManager toutes les
  heures sur réseau non facturé, sans connexion s'il n'y a rien de neuf ; signal
  `app.entrepot.SAUVEGARDE_PRETE` ; envoi programmé après le réveil de l'ordinateur ;
  notification si rien n'a pu être envoyé depuis plus d'un jour.
- Mises à jour depuis les releases GitHub.

## Compiler

JDK 21, puis `./gradlew testDebugUnitTest lintDebug assembleDebug`.
La publication passe par `../scripts/release.sh` (clé `entrepot-release.jks` sur le Mac).
