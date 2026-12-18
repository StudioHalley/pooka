"""Génère les variantes du chat : python avatars/cat/make.py"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from avatar_gen import Spec, generate, muzzle, write_rig  # noqa: E402
from mouths import standard_mouths  # noqa: E402

INK = "#6B3F1D"
neutral = (f'<path d="M1000 960 L1000 978 M950 992 Q975 1018 1000 978 Q1025 1018 1050 992" fill="none" '
           f'stroke="{INK}" stroke-width="18" stroke-linecap="round" stroke-linejoin="round"/>')

SPEC = Spec(
    name="cat",
    left=(765, 650), right=(1235, 650),
    w=164, h=326,
    fill="#7BE0A0", pupil="#1E2B24", pupil_size=(.26, .66), shine="#fff",
    lid="#E08A30", stroke=INK,
    cheek="#FF9EB5", cheek_off=(115, 215),
    zzz="#5A6BB5",
    mouths=standard_mouths(INK, inner="#8C2F4A", y=1012, neutral=neutral, tongue="#FF8FA5"),
    preview_box=(300, 150, 1400, 1050),
)

# Version paramétrique : le museau en « w », la queue rayée qui fouette, les oreilles qui frémissent.
RIG = muzzle(960, 978, INK, "#8C2F4A", half=50, drop=14, tongue="#FF8FA5", teeth="fangs", lid_tilt=1)

if __name__ == "__main__":
    here = Path(__file__).resolve().parent
    generate(SPEC, here)
    write_rig(SPEC, RIG, here)
