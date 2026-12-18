"""Génère les variantes de Claudette, la petite robote : python avatars/claudette/make.py

source.svg est écrit par draw.py (le lancer d'abord après une retouche du dessin).
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from avatar_gen import Spec, generate  # noqa: E402
from mouths import standard_mouths  # noqa: E402

GLOW = "#8FD8FF"      # yeux, traits dessinés et bouche : la lumière de l'écran
SCREEN = "#1F2A50"    # fond de l'écran = couleur des paupières
INNER = "#3B2A7A"     # intérieur de la bouche ouverte

# Bouche lumineuse sur l'écran, plus petite que la bouche standard, centrée sous les yeux.
MOUTHS = {k: f'<g transform="translate(1000 862) scale(.7) translate(-1000 -1040)">{v}</g>'
          for k, v in standard_mouths(GLOW, inner=INNER, tongue="#FF8FB1").items()}
# La moue pensive est un simple point : foncé, il disparaîtrait sur l'écran.
MOUTHS["thinking"] = MOUTHS["thinking"].replace(INNER, GLOW)

# Tête de 1000 de large : yeux en pilule de 125 × 250, centres écartés de 360 (proportions du
# robot), pupille ronde et cils.
SPEC = Spec(
    name="claudette",
    left=(820, 660), right=(1180, 660),
    w=125, h=250,
    fill=GLOW, pupil="#2B1F66", pupil_size=(.6, .5), shine="#fff",
    lashes="#C9B8FF",
    lid=SCREEN, stroke=GLOW,
    cheek="#FF7BA3", cheek_off=(50, 165),
    tear="#9BE3FF", heart="#FF5C8A", zzz="#C9B8FF",
    mouths=MOUTHS,
    preview_box=(200, 60, 1700, 1780),
)

if __name__ == "__main__":
    generate(SPEC, Path(__file__).resolve().parent)
