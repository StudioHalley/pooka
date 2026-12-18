"""Génère les variantes du chien : python avatars/dog/make.py"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from avatar_gen import Spec, generate, muzzle, write_rig  # noqa: E402
from mouths import standard_mouths  # noqa: E402

INK = "#3B2417"
neutral = (f'<path d="M1000 960 L1000 988 M938 996 Q969 1032 1000 988 Q1031 1032 1062 996" fill="none" '
           f'stroke="{INK}" stroke-width="20" stroke-linecap="round" stroke-linejoin="round"/>')

SPEC = Spec(
    name="dog",
    left=(765, 650), right=(1235, 650),
    w=164, h=326,
    fill="#2B1B14", shine="#fff",
    lid="#D9A15C", stroke=INK,
    cheek="#FF9EB5", cheek_off=(115, 215),
    zzz="#5A6BB5",
    mouths=standard_mouths(INK, inner="#8C2F4A", y=1010, neutral=neutral, tongue="#FF8FA5"),
    preview_box=(300, 200, 1400, 1000),
)

# Version paramétrique : le museau en « w » sous la truffe, des sourcils couleur des oreilles, la
# langue dans la bouche ouverte ; les oreilles tombantes battent, la queue remue.
RIG = muzzle(962, 988, INK, "#8C2F4A", tongue="#FF8FA5",
             brow="#A8693A", brow_y=430, brow_span=(320, 170), lid_tilt=.6)

if __name__ == "__main__":
    here = Path(__file__).resolve().parent
    generate(SPEC, here)
    write_rig(SPEC, RIG, here)
