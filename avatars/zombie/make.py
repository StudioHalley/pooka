"""Génère les variantes du zombie : python avatars/zombie/make.py"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from avatar_gen import Spec, generate, lips, write_rig  # noqa: E402
from mouths import standard_mouths  # noqa: E402

INK = "#2E3A2A"
# Bouche de travers, une dent qui dépasse.
neutral = (f'<path d="M918 1004 Q962 1030 1000 1010 Q1040 992 1084 1016" fill="none" '
           f'stroke="{INK}" stroke-width="22" stroke-linecap="round" stroke-linejoin="round"/>'
           '<path d="M948 1018 L956 1052 L980 1020 Z" fill="#FFFBE2" stroke="#FFFBE2" stroke-width="8" stroke-linejoin="round"/>')

SPEC = Spec(
    name="zombie",
    left=(765, 660), right=(1235, 660),
    w=164, h=326,
    fill="#FFF6C4", pupil="#2E3A2A", pupil_size=(.46, .4), shine="#fff",
    lid="#857FA0", stroke=INK,             # orbites creusées violettes
    cheek="#E58FA8", cheek_off=(115, 215),
    mouths=standard_mouths(INK, inner="#5A2E3A", y=1010, neutral=neutral, tongue="#C97A8A"),
    preview_box=(150, 50, 1700, 1900),
)

# Version paramétrique : la bouche de travers et une dent qui dépasse ; les bras tendus ballottent.
RIG = lips(1010, INK, "#5A2E3A", tongue="#C97A8A", teeth="snaggle", teeth_color="#F2EBC9", lid_tilt=1,
           rest={"smile": .1, "smirk": -.35})

if __name__ == "__main__":
    here = Path(__file__).resolve().parent
    generate(SPEC, here)
    write_rig(SPEC, RIG, here)
