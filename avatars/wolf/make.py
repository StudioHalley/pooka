"""Génère les variantes du loup : python avatars/wolf/make.py"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from avatar_gen import Spec, generate, muzzle, write_rig  # noqa: E402
from mouths import standard_mouths  # noqa: E402

INK = "#2A2F3A"
neutral = (f'<path d="M1000 1030 L1000 1058 M942 1066 Q971 1100 1000 1058 Q1029 1100 1058 1066" fill="none" '
           f'stroke="{INK}" stroke-width="20" stroke-linecap="round" stroke-linejoin="round"/>')

SPEC = Spec(
    name="wolf",
    left=(765, 650), right=(1235, 650),
    w=164, h=326,
    fill="#A9E1FF", pupil="#1F2A44", pupil_size=(.5, .5), shine="#fff",
    lid="#6F7C96", stroke="#EEF2F8",
    cheek="#FF9EB5", cheek_off=(115, 215),
    zzz="#FFFFFF",
    mouths=standard_mouths(INK, inner="#8C2F4A", y=1085, neutral=neutral, tongue="#FF8FA5"),
    preview_box=(250, 50, 1500, 1200),
)

# Version paramétrique : le museau en « w », des crocs dans la gueule ouverte, des sourcils clairs ;
# la queue touffue remue, les oreilles pointues frémissent.
RIG = muzzle(1030, 1058, INK, "#8C2F4A", half=58, tongue="#FF8FA5", teeth="fangs",
             brow="#EEF2F8", brow_y=420, brow_span=(330, 160), lid_tilt=.6)

if __name__ == "__main__":
    here = Path(__file__).resolve().parent
    generate(SPEC, here)
    write_rig(SPEC, RIG, here)
