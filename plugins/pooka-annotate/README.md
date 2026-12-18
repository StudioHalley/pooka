# pooka-annotate : annoter une capture

Éditeur des captures de Pooka, ouvert par le bouton **Annoter** de la carte de capture
(`pooka-plugin-screenshot`). Une fenêtre `egui` (Rust, Windows, macOS, Linux) montre la capture à
la taille de la fenêtre ; on y trace ses annotations.

| Outil | Touche | Comment |
|---|---|---|
| Choisir | V | clic : choisir une annotation ; glisser : la déplacer ; Suppr : l'effacer ; double-clic sur un texte : le modifier |
| Recadrer | C | glisser : la partie à garder (le reste est assombri) ; clic : toute l'image |
| Flèche | A | glisser : de la queue à la pointe |
| Cadre | R | glisser : le rectangle |
| Surligneur | H | glisser : la zone (jaune transparent au départ) |
| Texte | T | clic : écrire, Entrée pour finir ; clic sur un texte : le modifier |
| Flou | B | glisser : la zone à cacher (pixélisée, pour un jeton, un courriel…) |
| Pastille | N | clic : la pastille suivante (1, 2, 3…) |

- **Couleur** (rouge, jaune, vert, bleu, noir, blanc) et **épaisseur** (fin, moyen, épais) :
  celles du prochain tracé, et de l'annotation choisie. Les épaisseurs suivent la taille de
  l'image : une petite zone et un écran entier ont des traits à leur mesure.
- **Ctrl+Z** annule, **Ctrl+Y** (ou Ctrl+Maj+Z) rétablit.
- **Copier** (Ctrl+C) : l'image annotée dans le presse-papiers.
- **Enregistrer sous…** (Ctrl+S) : la boîte de dialogue du système propose
  `<capture>_annotee.png` à côté de la capture. L'originale n'est jamais modifiée d'office.
- Fermer avec des annotations ni enregistrées ni copiées demande confirmation.

## Fonctionnement

- `pooka-annotate image.png` : le plugin le lance avec la capture, et lui passe la langue de Pooka
  (`POOKA_LANG`). Chaque image enregistrée : son chemin sur une ligne de la sortie standard ; le
  plugin la montre sur sa carte.
- Un exe à part, et pas une fenêtre du plugin : un programme n'a qu'une boucle de fenêtres
  (`winit`), et le plugin a déjà la sienne pour la sélection d'une zone.
- Ce qu'on voit est ce qui s'enregistre : les formes sont gardées en pixels de l'image
  (`src/doc.rs`) ; la fenêtre les met à l'échelle, l'image enregistrée les dessine avec
  `tiny-skia` et le texte avec `ab_glyph`, dans la police d'egui (`src/export.rs`).
- Rendu OpenGL (`glow`) plutôt que `wgpu` : 8 Mo au lieu de 16.
- Textes : `locales/` (voir `LOCALES.md` à la racine du dépôt).

## Compiler

`cargo build --release` dans `plugins/` (ou `-p pooka-annotate`). L'exe va dans
`plugins/target/release/`, à côté du plugin de capture qui le lance ; l'installeur le livre avec
les plugins (`HELPERS` de `app/scripts/bundle.mjs`).
