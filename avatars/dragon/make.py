"""Génère les variantes du dragon : python avatars/dragon/make.py"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from avatar_gen import Spec, generate, lips, write_rig  # noqa: E402

INK = "#2A1B3D"
MOUTH = "#8C2F4A"
stroke = f'fill="none" stroke="{INK}" stroke-width="22" stroke-linecap="round" stroke-linejoin="round"'
open_mouth = f'<path d="M900 1030 Q1000 1135 1100 1030 Z" fill="{MOUTH}" stroke="{INK}" stroke-width="18" stroke-linejoin="round"/>'
smile = f'<path d="M925 1040 Q1000 1078 1075 1040" {stroke}/>'

MOUTHS = {
    "default": smile,
    "happy": open_mouth, "joy": open_mouth, "love": open_mouth, "wink": open_mouth,
    "sad": f'<path d="M930 1075 Q1000 1022 1070 1075" {stroke}/>',
    "angry": f'<path d="M915 1052 L957 1034 L1000 1052 L1043 1034 L1085 1052" {stroke}/>',
    "surprised": f'<ellipse cx="1000" cy="1068" rx="44" ry="56" fill="{MOUTH}" stroke="{INK}" stroke-width="16"/>',
    "sleepy": f'<path d="M955 1052 L1045 1052" {stroke}/>',
    "suspicious": f'<path d="M930 1058 L1070 1040" {stroke}/>',
    "dizzy": f'<path d="M915 1052 Q945 1020 975 1052 T1035 1052 T1090 1052" {stroke}/>',
    "thinking": f'<ellipse cx="1060" cy="1055" rx="22" ry="18" fill="{MOUTH}"/>',
}

# Yeux : proportions de référence (largeur ≈ 12,5 % et hauteur ≈ 25 % de la largeur de la tête,
# écart entre les centres ≈ 36 %), centre des yeux à ≈ (50 %, 32 %) du viewBox.
SPEC = Spec(
    name="dragon",
    left=(765, 650), right=(1235, 650),
    w=164, h=326,
    fill="#FFC531", pupil=INK, shine="#fff",
    lid="#3FA066", stroke=INK,
    cheek="#FF9EB5", cheek_off=(115, 215),
    tear="#9BE3FF", heart="#FF5C8A", zzz="#FFFFFF",
    mouths=MOUTHS,
    preview_box=(300, 200, 1400, 1000),
)

# Version paramétrique : deux petits crocs dans la bouche ouverte ; la queue et les ailes battent,
# les nageoires frémissent.
RIG = lips(1040, INK, MOUTH, tongue="#FF8FA5", teeth="fangs", lid_tilt=1)

if __name__ == "__main__":
    here = Path(__file__).resolve().parent
    generate(SPEC, here)
    write_rig(SPEC, RIG, here)
