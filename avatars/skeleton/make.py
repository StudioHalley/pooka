"""Génère les variantes du squelette : python avatars/skeleton/make.py"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from avatar_gen import Spec, generate, lips, write_rig  # noqa: E402
from mouths import standard_mouths  # noqa: E402

INK = "#2F2A3A"
BONE = "#F2EEE3"
# Sourire de crâne : un trait et ses dents.
neutral = (f'<path d="M880 1020 Q1000 1078 1120 1020" fill="none" stroke="{INK}" stroke-width="22" stroke-linecap="round"/>'
           f'<path d="M925 1018 L922 1062 M962 1030 L960 1076 M1000 1034 L1000 1080 M1038 1030 L1040 1076 M1075 1018 L1078 1062" '
           f'fill="none" stroke="{INK}" stroke-width="14" stroke-linecap="round"/>')

SPEC = Spec(
    name="skeleton",
    left=(765, 660), right=(1235, 660),
    w=164, h=326,
    fill="#FFFDF6", pupil="#5E4FA2", pupil_size=(.5, .46), shine="#fff",   # pupille ≠ orbite
    lid=INK, stroke=BONE,                  # orbites noires : traits couleur d'os dessus
    cheek="#FF9EB5", cheek_off=(115, 215),
    mouths=standard_mouths(INK, inner="#5A3A4A", y=1040, neutral=neutral, tongue="#FF8FA5"),
    preview_box=(150, 50, 1700, 1900),
)

# Version paramétrique : un grand sourire de crâne, ses dents au trait qui claquent quand il parle ;
# il fait coucou, et le seau-citrouille se balance.
RIG = lips(1015, INK, "#5A3A4A", half=120, teeth="stitch", lid_tilt=1, mouth_open=90)

if __name__ == "__main__":
    here = Path(__file__).resolve().parent
    generate(SPEC, here)
    write_rig(SPEC, RIG, here)
