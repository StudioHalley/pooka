"""Génère les variantes du petit médecin : python avatars/doctor/make.py"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from avatar_gen import Spec, generate  # noqa: E402
from mouths import standard_mouths  # noqa: E402

INK = "#3E2616"
SKIN = "#EFC19B"

# Tête de 1020 de large : yeux de 128 × 255, centres écartés de 368 (proportions de référence).
# Pas d'orbite : les paupières ont la couleur de la peau.
SPEC = Spec(
    name="doctor",
    left=(816, 690), right=(1184, 690),
    w=128, h=255,
    fill="#5C8A4E", pupil="#1E2A18", pupil_size=(.55, .5), shine="#fff",
    lid=SKIN, stroke=INK,
    cheek="#FF8FA8", cheek_off=(115, 215),
    mouths=standard_mouths(INK, inner="#8C2F4A", y=1020, tongue="#FF8FA5"),
    preview_box=(100, 50, 1800, 1900),
)

if __name__ == "__main__":
    generate(SPEC, Path(__file__).resolve().parent)
