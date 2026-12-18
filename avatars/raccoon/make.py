"""Génère les variantes du raton laveur : python avatars/raccoon/make.py"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from avatar_gen import Spec, generate, muzzle, write_rig  # noqa: E402
from mouths import standard_mouths  # noqa: E402

INK = "#2A2A32"
neutral = (f'<path d="M1000 962 L1000 990 M944 998 Q972 1030 1000 990 Q1028 1030 1056 998" fill="none" '
           f'stroke="{INK}" stroke-width="20" stroke-linecap="round" stroke-linejoin="round"/>')

SPEC = Spec(
    name="raccoon",
    left=(765, 650), right=(1235, 650),
    w=164, h=326,
    fill="#FFF6DC", pupil="#1E1E28", pupil_size=(.56, .5), shine="#fff",
    lid="#3A3F4C", stroke="#FFF6DC",       # le masque est l'orbite : traits clairs dessus
    cheek="#FF9EB5", cheek_off=(115, 215),
    zzz="#FFFFFF",
    mouths=standard_mouths(INK, inner="#8C2F4A", y=1012, neutral=neutral, tongue="#FF8FA5"),
    preview_box=(300, 150, 1400, 1050),
)

# Version paramétrique : ses sourcils blancs bougent, le museau en « w » ; la queue annelée remue.
RIG = muzzle(962, 990, INK, "#8C2F4A", half=56, tongue="#FF8FA5",
             brow="#F2F2F5", brow_y=430, brow_span=(310, 130), brow_width=60, lid_tilt=.5)

if __name__ == "__main__":
    here = Path(__file__).resolve().parent
    generate(SPEC, here)
    write_rig(SPEC, RIG, here)
