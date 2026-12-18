"""Génère les variantes de Claudette, la petite robote : python avatars/claudette/make.py

source.svg est écrit par draw.py (le lancer d'abord après une retouche du dessin).
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from avatar_gen import Rig, Spec, generate, write_rig  # noqa: E402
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

# Version paramétrique : la bouche lumineuse de l'écran, plus petite que la standard ; la couette
# suit la tête et se balance, les petits bras s'agitent quand elle change d'humeur.
RIG = Rig(mouth_left=(948, 866), mouth_right=(1052, 866), mouth_mid=879, ink=GLOW, inner=INNER,
          tongue="#FF8FB1", mouth_open=84, mouth_width=15, lid_tilt=1)

if __name__ == "__main__":
    here = Path(__file__).resolve().parent
    generate(SPEC, here)
    write_rig(SPEC, RIG, here)
