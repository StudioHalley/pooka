"""Icônes de l'appli tirées de la tête de Pooka : python avatars/pooka/icon.py

Écrit dans app/src-tauri/icons/ :
- icon.svg : la tête (avec ses oreilles, sa tignasse et le col de la cape), sans le corps ni la queue ;
  `npx tauri icon src-tauri/icons/icon.svg -o <dossier>` (dans app/) en tire toutes les tailles :
  recopier dans icons/ celles qui y sont déjà (pas les dossiers android et ios).
- tray.svg : la même tête en silhouette noire, yeux évidés, pour l'image modèle de la barre des menus
  de macOS ; `npx tauri icon src-tauri/icons/tray.svg -p 64 -o <dossier>` donne 64x64.png, à
  recopier en icons/tray-template.png.

Part de pooka_neutral.svg (lancer make.py avant) : son sourire en coin dit le farceur.
"""
import re
from pathlib import Path

HERE = Path(__file__).resolve().parent
OUT = HERE.parent.parent / "app" / "src-tauri" / "icons"

# Carré autour de la tête : oreilles de 150 à 1850, mèche du haut vers 70, broche jusqu'à 1352.
BOX = "125 -165 1750 1750"
# Les yeux de make.py : centres, largeur et hauteur des pilules blanches.
EYES = [(823, 770), (1177, 770)]
EYE_W, EYE_H = 140, 236

svg = (HERE / "pooka_neutral.svg").read_text(encoding="utf-8")
# Le corps (queue, cape, jambes, bras) est dessiné entre ces deux commentaires : on le retire.
svg, n = re.subn(r"\s*<!-- queue rousse.*?(?=\s*<!-- capuche)", "", svg, flags=re.S)
assert n == 1, "corps introuvable dans pooka_neutral.svg"
svg = re.sub(r'viewBox="[^"]*" width="\d+" height="\d+"', f'viewBox="{BOX}" width="1024" height="1024"', svg)
assert BOX in svg, "viewBox introuvable"
(OUT / "icon.svg").write_text(svg, encoding="utf-8")

# Silhouette : tout recoloré en noir opaque, yeux percés par un découpage evenodd (le rendu de
# `tauri icon` ne prend ni masque ni filtre sur ce dessin).
body = svg[svg.index("<defs>"):svg.rindex("</svg>")]
body = re.sub(r'(fill|stroke)="#[0-9A-Fa-f]{3,6}"', r'\1="#000"', body)
body = re.sub(r'\s(opacity)="[^"]*"', "", body)
r = EYE_W / 2
holes = "".join(
    f" M{x - r} {y - EYE_H / 2 + r} a{r} {r} 0 0 1 {EYE_W} 0 v{EYE_H - EYE_W} a{r} {r} 0 0 1 {-EYE_W} 0 Z"
    for x, y in EYES)
tray = f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="{BOX}" width="64" height="64">
  <defs>
    <clipPath id="tray-holes"><path clip-rule="evenodd" d="M-1000 -1000 h4000 v4000 h-4000 Z{holes}"/></clipPath>
  </defs>
  <g clip-path="url(#tray-holes)">
  {body}
  </g>
</svg>
"""
(OUT / "tray.svg").write_text(tray, encoding="utf-8")
print("icon.svg et tray.svg écrits dans", OUT)
