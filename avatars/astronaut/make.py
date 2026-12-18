"""Génère les variantes du petit astronaute : python avatars/astronaut/make.py"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from avatar_gen import Spec, generate, lips, write_rig  # noqa: E402
from mouths import standard_mouths  # noqa: E402

INK = "#2A1A12"
SKIN = "#B9805A"

# Tête de 1020 de large : yeux de 128 × 255, centres écartés de 368 (proportions de référence).
# Yeux foncés unis avec reflet ; pas d'orbite : les paupières ont la couleur de la peau.
SPEC = Spec(
    name="astronaut",
    left=(816, 690), right=(1184, 690),
    w=128, h=255,
    fill=INK, shine="#fff",
    lid=SKIN, stroke=INK,
    cheek="#E0707E", cheek_off=(115, 215),
    mouths=standard_mouths(INK, inner="#6A1F33", y=1020, tongue="#FF8FA5"),
    preview_box=(100, 50, 1800, 1900),
)

# Version paramétrique : des sourcils, la langue dans la bouche ouverte ; le bras fait coucou ; la tête penche dans le casque, dont les reflets restent fixes.
RIG = lips(1020, INK, "#6A1F33", tongue="#FF8FA5", brow="#2B1D14", brow_y=535, brow_span=(264, 112), lid_tilt=.5)

if __name__ == "__main__":
    here = Path(__file__).resolve().parent
    generate(SPEC, here)
    write_rig(SPEC, RIG, here)
