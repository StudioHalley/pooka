"""Génère les variantes de la petite sorcière : python avatars/witch/make.py"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from avatar_gen import Spec, generate  # noqa: E402
from mouths import standard_mouths  # noqa: E402

INK = "#3A2240"
SKIN = "#F7D3B0"

# Tête de 1080 de large : yeux de 135 × 270, centres écartés de 388 (proportions de référence).
# Pas d'orbite : les paupières ont la couleur de la peau.
SPEC = Spec(
    name="witch",
    left=(806, 780), right=(1194, 780),
    w=135, h=270,
    fill="#4FAF5A", pupil="#1C2B1E", pupil_size=(.55, .5), shine="#fff",
    lid=SKIN, stroke=INK,
    cheek="#FF8FA8", cheek_off=(115, 215),
    mouths=standard_mouths(INK, inner="#8C2F4A", y=1085, tongue="#FF8FA5"),
    preview_box=(150, 50, 1700, 1900),
)

if __name__ == "__main__":
    generate(SPEC, Path(__file__).resolve().parent)
