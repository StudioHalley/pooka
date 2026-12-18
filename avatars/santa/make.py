"""Génère les variantes du petit père Noël : python avatars/santa/make.py"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from avatar_gen import Spec, generate  # noqa: E402
from mouths import standard_mouths  # noqa: E402

INK = "#4A2A16"
SKIN = "#F7D3B8"

# Tête de 1020 de large : yeux de 128 × 255, centres écartés de 368 (proportions de référence).
# Pas d'orbite : les paupières ont la couleur de la peau. Bouche sous la moustache, dans la barbe.
SPEC = Spec(
    name="santa",
    left=(816, 690), right=(1184, 690),
    w=128, h=255,
    fill="#3E78C2", pupil="#13233D", pupil_size=(.55, .5), shine="#fff",
    lid=SKIN, stroke=INK,
    cheek="#FF8FA8", cheek_off=(115, 215),
    mouths=standard_mouths(INK, inner="#8C2F4A", y=1052, tongue="#FF8FA5"),
    preview_box=(100, 50, 1800, 1900),
)

if __name__ == "__main__":
    generate(SPEC, Path(__file__).resolve().parent)
