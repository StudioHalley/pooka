"""Génère les variantes du chevalier à tête de citrouille : python avatars/pumpkin_knight/make.py"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from avatar_gen import Rig, Spec, generate, write_rig  # noqa: E402

GLOW = "#FFE066"     # les yeux, et l'encre des yeux dessinés (sur l'orbite sombre)
VOID = "#2A1205"     # le creux des orbites et de la bouche
RIM = "#FFC861"      # le bord éclairé par la bougie
FLESH = "#F28C28"    # la citrouille (les dents)
CANDLE = "#FFB52E"   # la lueur au fond d'une grande bouche


def carved(shape: str) -> str:
    """Une forme creusée : le bord éclairé, décalé vers le bas, puis le creux."""
    return f'<g transform="translate(8 10)" fill="{RIM}">{shape}</g><g fill="{VOID}">{shape}</g>'


def teeth(*rects) -> str:
    return "".join(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="6" fill="{FLESH}"/>' for x, y, w, h in rects)


# Bouches sculptées, en coordonnées absolues (pas de bouches standard : elles sont dessinées au trait).
grin = carved('<path d="M790 990 Q1000 1060 1210 990 Q1170 1110 1000 1122 Q830 1110 790 990 Z"/>')
grin += teeth((878, 1004, 46, 44), (1076, 1004, 46, 44), (978, 1078, 44, 48))
big = carved('<path d="M760 972 Q1000 1052 1240 972 Q1206 1150 1000 1158 Q794 1150 760 972 Z"/>')
big += f'<ellipse cx="1000" cy="1100" rx="150" ry="34" fill="{CANDLE}" opacity=".75"/>'
big += teeth((850, 990, 52, 48), (1098, 990, 52, 48), (974, 1112, 52, 50))
MOUTHS = {
    "default": grin,
    "happy": big, "joy": big, "love": big, "wink": big,
    "sad": carved('<path d="M820 1112 Q1000 990 1180 1112 L1150 1124 Q1000 1036 850 1124 Z"/>'),
    "angry": carved('<path d="M800 1056 L860 1024 L910 1064 L960 1024 L1000 1064 L1040 1024 L1090 1064 L1140 1024 '
                    'L1200 1056 L1200 1092 L1140 1060 L1090 1100 L1040 1060 L1000 1100 L960 1060 L910 1100 '
                    'L860 1060 L800 1092 Z"/>'),
    "surprised": carved('<ellipse cx="1000" cy="1064" rx="60" ry="76"/>')
                 + f'<ellipse cx="1000" cy="1092" rx="34" ry="18" fill="{CANDLE}" opacity=".75"/>',
    "sleepy": carved('<rect x="900" y="1050" width="200" height="30" rx="15"/>'),
    "suspicious": carved('<path d="M880 1082 L1120 1040 L1125 1068 L885 1110 Z"/>'),
    "dizzy": (f'<path d="M868 1066 Q904 1028 940 1066 T1012 1066 T1084 1066 T1140 1066" fill="none" stroke="{RIM}" '
              f'stroke-width="34" stroke-linecap="round" transform="translate(8 10)"/>'
              f'<path d="M868 1066 Q904 1028 940 1066 T1012 1066 T1084 1066 T1140 1066" fill="none" stroke="{VOID}" '
              f'stroke-width="34" stroke-linecap="round"/>'),
    "thinking": carved('<circle cx="1084" cy="1068" r="34"/>'),
}

# Citrouille de 1160 de large : yeux de 140 × 280, centres écartés de 404 (proportions de référence).
# Orbites creusées de 304 × 436 : les yeux, au coin de leur course (±45, ±35), n'en sortent pas.
SPEC = Spec(
    name="pumpkin_knight",
    left=(798, 690), right=(1202, 690),
    w=140, h=280,
    fill=GLOW, shine=None,
    lid=VOID, stroke=GLOW,
    cheek="#FF6F91", cheek_off=(115, 215),
    zzz="#C9B8FF",
    mouths=MOUTHS,
    preview_box=(300, 100, 1500, 1840),
)

# Version paramétrique : la bouche creusée, toujours ouverte, s'élargit et laisse voir la bougie ;
# ses dents sculptées suivent les lèvres. La tige frétille, l'épée se lève quand il change d'humeur.
RIG = Rig(mouth_style="carved", mouth_left=(790, 990), mouth_right=(1210, 990), mouth_mid=1000,
          ink=VOID, inner=VOID, rim=RIM, glow=CANDLE, teeth="carved", teeth_color=FLESH,
          min_open=120, mouth_open=110, lid_tilt=1, rest={"smile": .5})

if __name__ == "__main__":
    here = Path(__file__).resolve().parent
    generate(SPEC, here)
    write_rig(SPEC, RIG, here)
