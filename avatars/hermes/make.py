"""Génère les variantes de bébé Hermès, le dieu messager : python avatars/hermes/make.py"""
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
    name="hermes",
    left=(816, 640), right=(1184, 640),
    w=128, h=255,
    fill="#3D6FB6", pupil="#14213D", pupil_size=(.55, .5), shine="#fff",
    lid=SKIN, stroke=INK,
    cheek="#FF8FA8", cheek_off=(115, 215),
    mouths=standard_mouths(INK, inner="#8C2F4A", y=985, tongue="#FF8FA5"),
    preview_box=(100, 60, 1800, 1890),
)

# Version paramétrique : la langue dans la bouche ouverte ; les ailes du casque et des sandales battent.
RIG = lips(985, INK, "#8C2F4A", tongue="#FF8FA5", lid_tilt=1)

if __name__ == "__main__":
    here = Path(__file__).resolve().parent
    generate(SPEC, here)
    write_rig(SPEC, RIG, here)
