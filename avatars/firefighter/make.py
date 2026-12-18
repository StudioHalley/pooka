"""Génère les variantes du petit pompier : python avatars/firefighter/make.py"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from avatar_gen import Spec, generate, lips, write_rig  # noqa: E402
from mouths import standard_mouths  # noqa: E402

INK = "#4A2A16"
SKIN = "#F7CFA8"

# Tête de 1020 de large : yeux de 128 × 255, centres écartés de 368 (proportions de référence).
# Pas d'orbite : les paupières ont la couleur de la peau.
SPEC = Spec(
    name="firefighter",
    left=(816, 690), right=(1184, 690),
    w=128, h=255,
    fill="#8A5A34", pupil="#2A1A10", pupil_size=(.55, .5), shine="#fff",
    lid=SKIN, stroke=INK,
    cheek="#FF8FA8", cheek_off=(115, 215),
    mouths=standard_mouths(INK, inner="#8C2F4A", y=1020, tongue="#FF8FA5"),
    preview_box=(100, 50, 1800, 1900),
)

# Version paramétrique : des sourcils, la langue dans la bouche ouverte ; le jet d'eau ondule quand il change d'humeur.
RIG = lips(1020, INK, "#8C2F4A", tongue="#FF8FA5", brow="#7B4A26", brow_y=542, brow_span=(264, 112), lid_tilt=.5)

if __name__ == "__main__":
    here = Path(__file__).resolve().parent
    generate(SPEC, here)
    write_rig(SPEC, RIG, here)
