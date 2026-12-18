"""Génère les variantes de Pooka, l'esprit farceur de la forêt : python avatars/pooka/make.py"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from avatar_gen import Rig, Spec, generate, write_rig  # noqa: E402
from mouths import standard_mouths  # noqa: E402

INK = "#4A2414"
SKIN = "#F2B88F"

# Au repos, un sourire en coin de farceur : il remonte à droite, avec une fossette.
SMIRK = (f'<path d="M928 1032 Q995 1070 1078 1010" fill="none" stroke="{INK}" stroke-width="22" stroke-linecap="round"/>'
         f'<path d="M1068 998 Q1090 1006 1092 1028" fill="none" stroke="{INK}" stroke-width="14" stroke-linecap="round"/>')

# Tête de 980 de large : centres écartés de 354 (proportions de référence) ; yeux un peu plus ronds que
# la référence (140 × 236 au lieu de 122 × 245), pour le blanc autour de l'iris.
# Grands yeux avec du blanc et un iris brun. Pas d'orbite : les paupières ont la couleur de la peau.
SPEC = Spec(
    name="pooka",
    left=(823, 770), right=(1177, 770),
    w=140, h=236,
    white="#FFFDF8", fill="#7A4524", pupil="#1E100A", pupil_size=(.5, .5), shine="#fff",
    lid=SKIN, stroke=INK,
    cheek="#F08C8C", cheek_off=(110, 200),
    mouths=standard_mouths(INK, inner="#8C2F3A", y=1040, neutral=SMIRK, tongue="#FF8FA5"),
    preview_box=(100, 80, 1800, 1840),
)

# Version paramétrique (pooka_rig.svg), animée par l'avatar : les mêmes yeux, et de quoi dessiner
# paupières, sourcils et bouche. Au repos, la bouche rejoint le sourire en coin (SMIRK).
RIG = Rig(
    lid_line="#C47A55", brow="#A63E1C", brow_y=606,
    mouth_left=(925, 1030), mouth_right=(1078, 1020), mouth_mid=1036,
    ink=INK, inner="#8C2F3A", tongue="#E86A7E", dimple=True,
    # Au repos, le sourire en coin du farceur.
    rest={"smile": .3, "smirk": .15},
    pivots={"head": (1000, 1150), "ear": (548, 800), "tail": (1300, 1660)},
)

if __name__ == "__main__":
    here = Path(__file__).resolve().parent
    generate(SPEC, here)
    write_rig(SPEC, RIG, here)
