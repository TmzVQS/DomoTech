#ifndef MOTEUR_H
#define MOTEUR_H
/// Démarre le moteur ; `rappel` reçoit les évènements (JSON), depuis n'importe quel fil.
char *dt_demarre(void (*rappel)(const char *));
/// {"m": "méthode", …} → {"r": …} ou {"erreur": …}. À rendre avec dt_libere.
char *dt_appel(const char *texte);
void dt_libere(char *reponse);
#endif
