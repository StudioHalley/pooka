"""Génère les variantes du thon obèse (bigeye tuna) : python avatars/bigeye_tuna/make.py"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from avatar_gen import Spec, generate, lips, write_rig  # noqa: E402
from mouths import standard_mouths  # noqa: E402

INK = "#14284D"
# Au repos : une petite bouche de poisson, un « o » à peine souriant.
neutral = (f'<path d="M962 1000 Q1000 1030 1038 1000" fill="none" stroke="{INK}" stroke-width="22" '
           f'stroke-linecap="round"/>')

# Corps-tête de 1200 de large ; « bigeye » : yeux un peu plus grands que la recette (170 × 340 au lieu
# de 150 × 300), centres écartés de 460. Iris doré, grosse pupille ronde, dans une orbite marine
# unie (paupières de la même couleur) ; encre claire pour les yeux dessinés sur ce fond sombre.
SPEC = Spec(
    name="bigeye_tuna",
    left=(770, 620), right=(1230, 620),
    w=170, h=340,
    fill="#E8B830", pupil="#0B1020", pupil_size=(.62, .5), shine="#fff",
    lid="#0E2145", stroke="#EAF2FB",
    cheek="#FF9EB5", cheek_off=(60, 260),
    zzz="#9FD3FF",
    mouths=standard_mouths(INK, inner="#8C2F4A", y=1010, neutral=neutral, tongue="#FF8FA5"),
    preview_box=(180, 40, 1640, 1900),
)

# Version paramétrique : une petite bouche de poisson ; tout le thon penche, la queue en croissant
# godille et les longues pectorales frémissent.
RIG = lips(990, INK, "#8C2F4A", half=40, tongue="#FF8FA5", lid_tilt=1, mouth_open=100)

if __name__ == "__main__":
    here = Path(__file__).resolve().parent
    generate(SPEC, here)
    write_rig(SPEC, RIG, here)
