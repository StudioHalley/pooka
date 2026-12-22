# pooka-plugin-screenshot : captures d'écran depuis l'avatar

Plugin de Pooka (Windows, macOS, Linux, avec la crate `xcap`) : il ajoute ces éléments au menu
de l'avatar (clic droit, raccourci du menu ou systray ; taper « cap » dans le menu suffit).

- **Capture d'écran** : chaque écran est enregistré en PNG, le principal d'abord :
  `capture-2026-10-22_22-36-27.png`, ou `…_ecran1.png`, `…_ecran2.png` avec plusieurs écrans.
- **Capture d'écran - fenêtre** : la fenêtre au premier plan, seule, entière même si une autre la
  cache en partie (`…_fenetre.png`). Depuis le menu, c'est celle qu'on avait avant de l'ouvrir ;
  jamais une fenêtre de pooka. Sans fenêtre au premier plan (le bureau), la plus haute des fenêtres
  visibles.
- **Capture d'écran - sélection** : comme l'outil Capture de Windows ou Greenshot, on encadre une
  zone à la souris. Les écrans sont figés et assombris ; la zone reprend ses couleurs pendant qu'on
  glisse, et elle est enregistrée au relâchement (`…_zone.png`). **Échap** ou **clic droit** :
  abandon. Les fenêtres de la sélection sont dessinées par le plugin (crates `winit` et
  `softbuffer`) ; sans affichage (Linux sans X11), cet élément n'apparaît pas.

- **Enregistrer l'écran** (Windows, avec ffmpeg) : l'écran où est la souris, en vidéo
  (`capture-….mp4`, H.264, 30 images/s, curseur visible, sans son).
- **Enregistrer l'écran - sélection** : une zone choisie de la même façon (`…_zone.mp4`).

Le menu a le temps de disparaître avant la capture ; l'avatar, lui, y figure. Une carte montre
ensuite la capture, avec :

- **Annoter** : l'ouvre dans l'éditeur des captures (`pooka-annotate`, voir son
  [README](../pooka-annotate/README.md)) : recadrer, flèches, texte, cadres, surligneur, flou,
  pastilles numérotées, puis Copier ou Enregistrer sous. L'image enregistrée prend la place de la
  capture sur la carte ; l'originale n'est jamais modifiée ;
- **Ouvrir** : l'ouvre avec l'appli par défaut ;
- **Dossier** : la montre dans son dossier ;
- **Copier** : la met dans le presse-papier (l'écran principal, avec plusieurs écrans), prête à
  coller dans une autre appli.

## Enregistrer l'écran

Pendant l'enregistrement, une carte montre la durée, avec **Arrêter** ; le menu aussi propose
**Arrêter l'enregistrement**. La carte et l'avatar figurent dans la vidéo s'ils sont dans la zone.
Choisi dans Réglages › Double-clic, « Enregistrer l'écran » lance puis arrête. À la fin, la carte
propose **Ouvrir**, **Dossier** et **Copier** (le fichier, à coller dans un dossier ou une
conversation).

[ffmpeg](https://ffmpeg.org) n'est pas livré avec Pooka. Il prend celui du PATH, ou celui de
Réglages › **ffmpeg** (`ffmpeg:` à la racine de config.yaml). S'il est introuvable, ces
éléments n'apparaissent pas.

ffmpeg capture et encode dans la carte graphique (NVIDIA, AMD) : presque rien pour le processeur.
Sinon, le processeur encode (moins d'un dixième d'un processeur de bureau en 2560×1440). Voir
`src/record.rs`.

## Touche Impr. écran

Réglages › Captures d'écran › **Touche Impr. écran** (`print_screen` dans config.yaml) : ce que
fait la touche, depuis n'importe quelle appli. Au choix : **Rien** (`off`, par défaut), **Capture
d'écran** (`capture`), **Capture d'écran - fenêtre** (`window`) ou **Capture d'écran - sélection**
(`region`). Pooka réserve la touche pour le
plugin (notification `notifications/pooka/hotkeys`) ; si elle est déjà prise, l'avatar le dit.

Sous Windows 11, l'outil Capture de Windows garde la touche (Paramètres › Accessibilité › Clavier,
« Utiliser la touche Impr. écran pour ouvrir la capture d'écran ») : Pooka la réserve, mais ne
reçoit rien. Une carte le dit, avec deux boutons :

- **La donner à Pooka** : Pooka coupe ce réglage de Windows (valeur
  `PrintScreenKeyForSnippingEnabled` de `HKCU\Control Panel\Keyboard`, sans droits
  d'administrateur, prise en compte aussitôt), en retenant la valeur d'avant ;
- **La laisser à Windows** : le réglage de Pooka revient à **Rien**, et la carte ne revient plus.

Revenir à **Rien** rend la touche à Windows : la valeur d'avant revient (seulement si c'est Pooka
qui l'avait changée).

## Activer

1. Compiler : `cargo build --release` dans `plugins/` (le workspace compile tous les plugins ;
   `-p pooka-plugin-screenshot` pour celui-ci seul ; toolchain MSVC sous Windows).
2. Dans `config.yaml` de Pooka :

   ```yaml
   plugins:
     - name: pooka-plugin-screenshot
       dir: D:/captures      # facultatif
       print_screen: region  # facultatif : off, capture, window ou region
   ```

`dir` : dossier des captures, créé au besoin. Un chemin relatif part du dossier de `config.yaml`.
Par défaut : `captures` à côté de `config.yaml` (`%APPDATA%\pooka\captures` sous Windows).
