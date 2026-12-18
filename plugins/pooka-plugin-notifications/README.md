# pooka-plugin-notifications : notifications Windows sur l'avatar

Plugin de Pooka (Windows seulement) : chaque nouvelle notification toast de Windows apparaît
sur une carte de l'avatar (appli, titre, texte complet), qui s'efface après 8 s (pas tant que la
souris est dessus). En haut à droite :

- **×** : ferme la carte, et retire la notification du centre de notifications de Windows ;
- **l'engrenage**, à sa gauche, ouvre un menu : **Ignorer cette appli** n'affiche plus les
  notifications de cette appli. L'appli est ajoutée à `ignore` dans `config.yaml`, que tu peux
  aussi modifier à la main.

Les notifications déjà présentes au lancement ne sont pas montrées, seulement les nouvelles. Au
plus trois cartes à la fois.

## Activer

1. Compiler : `cargo build --release` dans `plugins/` (le workspace compile tous les plugins ;
   `-p pooka-plugin-notifications` pour celui-ci seul ; toolchain MSVC sous Windows).
2. Dans `config.yaml` de Pooka :

   ```yaml
   plugins:
     - name: pooka-plugin-notifications
       ignore:            # facultatif
         - "Suggestions de notification"
   ```

3. Autoriser l'accès : Paramètres > Confidentialité et sécurité > Notifications (accès aux
   notifications). Sans accès, l'avatar le dit.

## Éviter le double affichage

Windows continue d'afficher ses propres bannières. Pour une appli que tu suis sur l'avatar :
Paramètres > Système > Notifications > l'appli > décocher « Afficher les bannières de
notification », en laissant « Afficher les notifications dans le centre de notifications » :
c'est là que le plugin les lit.

## Essai d'accès

`pooka-plugin-notifications --probe` demande l'accès et compte les notifications par appli, sans
afficher leur contenu.
