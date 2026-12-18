"""Génère les variantes du fantôme : python avatars/ghost/make.py"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from avatar_gen import Spec, generate  # noqa: E402
from mouths import standard_mouths  # noqa: E402

INK = "#232A4D"
neutral = f'<ellipse cx="1000" cy="975" rx="34" ry="42" fill="{INK}"/>'

SPEC = Spec(
    name="ghost",
    left=(765, 650), right=(1235, 650),
    w=164, h=326,
    fill="#232A4D", shine="#fff",
    lid="#F3F6FF", stroke=INK,
    cheek="#FF9EB5", cheek_off=(145, 240),
    zzz="#6B78C9",
    mouths=standard_mouths(INK, inner="#3A2F5C", y=960, neutral=neutral, tongue="#FF8FA5"),
    preview_box=(300, 200, 1400, 1000),
)

if __name__ == "__main__":
    generate(SPEC, Path(__file__).resolve().parent)
