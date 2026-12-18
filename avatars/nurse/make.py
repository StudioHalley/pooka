"""Génère les variantes de la petite infirmière : python avatars/nurse/make.py"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from avatar_gen import Spec, generate, lips, write_rig  # noqa: E402
from mouths import standard_mouths  # noqa: E402

INK = "#2A1A12"
SKIN = "#A86F4C"

# Tête de 1020 de large : yeux de 128 × 255, centres écartés de 368 (proportions de référence).
# Pas d'orbite : les paupières ont la couleur de la peau. Cils comme Claudette.
SPEC = Spec(
    name="nurse",
    left=(816, 690), right=(1184, 690),
    w=128, h=255,
    fill="#5A3A24", pupil="#160C06", pupil_size=(.55, .5), shine="#fff",
    lashes=INK,
    lid=SKIN, stroke=INK,
    cheek="#E07A8A", cheek_off=(115, 215),
    mouths=standard_mouths(INK, inner="#6E2236", y=1020, tongue="#F08A9A"),
    preview_box=(100, 20, 1800, 1930),
)

# Version paramétrique : des sourcils, la langue dans la bouche ouverte ; elle agite son pansement ; le chignon penche avec la tête.
RIG = lips(1020, INK, "#6E2236", tongue="#F08A9A", brow="#2B1D16", brow_y=515, brow_span=(264, 112), lid_tilt=.5)

if __name__ == "__main__":
    here = Path(__file__).resolve().parent
    generate(SPEC, here)
    write_rig(SPEC, RIG, here)
