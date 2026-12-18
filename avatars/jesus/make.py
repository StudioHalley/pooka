"""Génère les variantes du petit Jésus : python avatars/jesus/make.py"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from avatar_gen import Spec, generate  # noqa: E402
from mouths import standard_mouths  # noqa: E402

INK = "#3E2412"
SKIN = "#D9A47A"

# Tête de 1020 de large : yeux de 128 × 255, centres écartés de 368 (proportions de référence).
# Pas d'orbite : les paupières ont la couleur de la peau. Bouche sous la moustache, dans la barbe.
SPEC = Spec(
    name="jesus",
    left=(816, 690), right=(1184, 690),
    w=128, h=255,
    fill="#7A5230", pupil="#26170C", pupil_size=(.55, .5), shine="#fff",
    lid=SKIN, stroke=INK,
    cheek="#F08A8A", cheek_off=(115, 215),
    mouths=standard_mouths(INK, inner="#7A2A3A", y=1056, tongue="#F08A9A"),
    preview_box=(100, 20, 1800, 1930),
)

if __name__ == "__main__":
    generate(SPEC, Path(__file__).resolve().parent)
