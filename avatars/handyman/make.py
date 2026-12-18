"""Génère les variantes du petit bricoleur : python avatars/handyman/make.py"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from avatar_gen import Spec, generate, lips, write_rig  # noqa: E402
from mouths import standard_mouths  # noqa: E402

INK = "#3A2216"
SKIN = "#E3A97C"

# Tête de 1020 de large : yeux de 128 × 255, centres écartés de 368 (proportions de référence).
# Pas d'orbite : les paupières ont la couleur de la peau.
SPEC = Spec(
    name="handyman",
    left=(816, 690), right=(1184, 690),
    w=128, h=255,
    fill="#6B4226", pupil="#1E120A", pupil_size=(.55, .5), shine="#fff",
    lid=SKIN, stroke=INK,
    cheek="#F07A8A", cheek_off=(115, 215),
    mouths=standard_mouths(INK, inner="#8C2F4A", y=1020, tongue="#FF8FA5"),
    preview_box=(100, 50, 1800, 1900),
)

# Version paramétrique : des sourcils, la langue dans la bouche ouverte ; il agite sa clé quand il change d'humeur.
RIG = lips(1020, INK, "#8C2F4A", tongue="#FF8FA5", brow="#4A2E1C", brow_y=542, brow_span=(264, 112), lid_tilt=.5)

if __name__ == "__main__":
    here = Path(__file__).resolve().parent
    generate(SPEC, here)
    write_rig(SPEC, RIG, here)
