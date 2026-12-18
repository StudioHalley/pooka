"""Génère les variantes de la faucheuse : python avatars/reaper/make.py"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from avatar_gen import Spec, generate, lips, write_rig  # noqa: E402
from mouths import standard_mouths  # noqa: E402

GLOW = "#FFD95A"
VOID = "#1A1426"
# Visage d'ombre : yeux lumineux unis, traits et bouche à l'encre claire.
SPEC = Spec(
    name="reaper",
    left=(780, 690), right=(1220, 690),
    w=156, h=312,
    fill=GLOW, shine=None,
    lid=VOID, stroke=GLOW,                 # le visage d'ombre est l'orbite
    cheek="#FF8FB0", cheek_off=(115, 215),
    zzz="#C9B8FF",
    mouths=standard_mouths(GLOW, inner="#4B3570", y=965, tongue="#FF8FA5"),
    preview_box=(150, 50, 1700, 1900),
)

# Version paramétrique : la bouche luit dans l'ombre de la capuche, qui penche avec la tête.
RIG = lips(965, GLOW, "#4B3570", tongue="#FF8FA5", lid_tilt=1)

if __name__ == "__main__":
    here = Path(__file__).resolve().parent
    generate(SPEC, here)
    write_rig(SPEC, RIG, here)
