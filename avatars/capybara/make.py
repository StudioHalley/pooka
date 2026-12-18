"""Génère les variantes du capybara : python avatars/capybara/make.py"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from avatar_gen import Spec, generate, muzzle, write_rig  # noqa: E402
from mouths import standard_mouths  # noqa: E402

INK = "#3B2417"
FUR = "#B07A4A"
# Au repos : un trait sous la truffe, puis un « w » tranquille.
neutral = (f'<path d="M1000 936 L1000 990 M944 998 Q972 1028 1000 990 Q1028 1028 1056 998" fill="none" '
           f'stroke="{INK}" stroke-width="20" stroke-linecap="round" stroke-linejoin="round"/>')

# Tête de 1040 de large : yeux de 130 × 260, centres écartés de 376 (proportions de référence), hauts
# sur la tête comme chez le vrai capybara.
# Yeux foncés unis avec reflet, sans orbite : les paupières ont la couleur du pelage.
SPEC = Spec(
    name="capybara",
    left=(812, 560), right=(1188, 560),
    w=130, h=260,
    fill="#2B1B14", shine="#fff",
    lid=FUR, stroke=INK,
    cheek="#FF9EB5", cheek_off=(115, 215),
    zzz="#5A6BB5",
    mouths=standard_mouths(INK, inner="#8C2F4A", y=992, neutral=neutral, tongue="#FF8FA5"),
    preview_box=(250, 0, 1500, 1940),
)

# Version paramétrique : le museau en « w » et ses deux grandes incisives ; la mandarine posée sur
# la tête vacille quand il change d'humeur, les petites oreilles frémissent.
RIG = muzzle(936, 990, INK, "#8C2F4A", half=56, tongue="#FF8FA5", teeth="incisors", lid_tilt=1,
             rest={"tailAmp": 4, "tailSpeed": 5})

if __name__ == "__main__":
    here = Path(__file__).resolve().parent
    generate(SPEC, here)
    write_rig(SPEC, RIG, here)
