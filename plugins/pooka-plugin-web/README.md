# pooka-plugin-web : des mini applis web dans des cartes

Plugin de Pooka (Windows, macOS, Linux). Chaque appli web qu'on lui donne a sa carte à côté de
l'avatar : un tableau de bord, un kanban, une météo, une page de domotique… La page tourne dans
la carte, à la taille choisie.

- **Sous-menu Web** du menu de l'avatar : une appli par élément ; la choisir ouvre sa carte, qui
  reste jusqu'à ce qu'on la ferme (×).
- **Engrenage** de la carte : **Recharger**, **Ouvrir dans le navigateur**, puis son mode
  d'affichage (toujours affichée, ou seulement depuis le menu).
- **Bouton clavier** de la carte, à gauche de l'engrenage : la souris marche tout de suite dans la
  page, mais pour y écrire il faut lui donner le clavier, par ce bouton. Le recliquer rend le
  clavier à l'appli d'avant ; cliquer dans une autre fenêtre aussi. Une carte détachée (voir
  **Taille** plus bas) n'en a pas besoin : sa fenêtre prend le clavier comme toute autre.
- La page n'est chargée que la première fois que sa carte se montre ; elle reste ensuite chargée,
  même carte fermée, jusqu'à l'arrêt de Pooka ou du plugin.

## Régler les applis

**Réglages › Web › Applis web…** dans le menu de l'avatar ouvre une grille : **Ajouter** fait une
ligne, on modifie les cellules sur place, et chaque ligne a ses boutons pour monter, descendre ou
être retirée. **Enregistrer** écrit le tout dans `config.yaml`, et les cartes suivent.

| Colonne | Contenu |
|---|---|
| **Nom** | le titre de la carte et l'élément du menu |
| **Adresse** | en `http://` ou `https://` (`192.168.1.10:8097` tout court reçoit `http://`) |
| **Largeur**, **Hauteur** | la taille de la page dans la carte, en pixels (280 × 220 par défaut) |
| **Affichage** | *Depuis le menu* (par défaut) ou *Toujours* |

Ou à la main, dans `config.yaml` :

```yaml
plugins:
  - name: pooka-plugin-web
    apps:
      - name: Kanban
        url: http://192.168.1.10:8097/
        width: 360
        height: 420
      - name: Météo
        url: https://exemple.org/meteo
        display: always      # facultatif ; hidden par défaut : ouverte depuis le menu
```

## Limites

- **Sites qui refusent le cadre.** La page est affichée dans la page de l'avatar (un `iframe`).
  Beaucoup de grands sites l'interdisent (`X-Frame-Options`, `frame-ancestors`) : leur carte reste
  vide. Home Assistant le fait par défaut (`use_x_frame_options: false` dans sa section `http:` le
  lève). Les applis qu'on héberge soi-même passent en général sans rien changer.
- **Taille.** Les cartes vivent dans la fenêtre de l'avatar : une page ne peut guère dépasser
  380 × 520 pixels, selon la taille de l'avatar. Ce sont des *mini* applis. Pour plus grand,
  détacher la carte (engrenage › **Normal** ou **Au premier plan**) : elle a alors sa fenêtre, qu'on
  pose où on veut et qu'on agrandit par son coin en bas à droite ; Pooka retient sa place et sa
  taille.
- **Isolement.** La page ne peut ni appeler Pooka ni remplacer la page qui l'affiche ; ses liens qui
  ouvrent une nouvelle fenêtre en ouvrent une vraie, à part. Elle garde ses cookies et son
  stockage d'une fois à l'autre, comme dans un navigateur, mais ce n'est pas le vôtre : il faut
  s'y reconnecter une fois.
- **macOS** : la page de l'avatar y est sûre (`tauri://`) ; une appli en `http://` simple peut y
  être refusée comme contenu mixte. Jamais essayé.

Compiler : `cargo build --release` dans `plugins/` (`-p pooka-plugin-web` pour celui-ci seul) ;
Pooka trouve l'exe dans `plugins/target/release/`, et l'installeur le livre.
