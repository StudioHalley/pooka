"""Bouches standard pour les personnages (dictionnaire expression -> SVG, voir avatar.md)."""


def standard_mouths(ink, inner="#8C2F4A", y=1040, neutral=None, tongue=None):
    """Bouches centrées en x = 1000, dessinées pour un museau dont la bouche est à `y`.

    ink     : couleur du trait ; inner : intérieur de la bouche ouverte ;
    neutral : SVG de la bouche au repos, en coordonnées absolues (sourire discret si absent) ;
    tongue  : couleur de la langue dans la bouche ouverte (facultatif).
    """
    stroke = f'fill="none" stroke="{ink}" stroke-width="22" stroke-linecap="round" stroke-linejoin="round"'
    smile = f'<path d="M925 1040 Q1000 1078 1075 1040" {stroke}/>'
    open_mouth = f'<path d="M900 1030 Q1000 1135 1100 1030 Z" fill="{inner}" stroke="{ink}" stroke-width="18" stroke-linejoin="round"/>'
    if tongue:
        open_mouth += f'<path d="M955 1082 Q1000 1055 1045 1082 Q1000 1118 955 1082 Z" fill="{tongue}"/>'
    m = {
        "default": neutral or smile,
        "happy": open_mouth, "joy": open_mouth, "love": open_mouth, "wink": open_mouth,
        "sad": f'<path d="M930 1075 Q1000 1022 1070 1075" {stroke}/>',
        "angry": f'<path d="M915 1052 L957 1034 L1000 1052 L1043 1034 L1085 1052" {stroke}/>',
        "surprised": f'<ellipse cx="1000" cy="1068" rx="44" ry="56" fill="{inner}" stroke="{ink}" stroke-width="16"/>',
        "sleepy": f'<path d="M955 1052 L1045 1052" {stroke}/>',
        "suspicious": f'<path d="M930 1058 L1070 1040" {stroke}/>',
        "dizzy": f'<path d="M915 1052 Q945 1020 975 1052 T1035 1052 T1090 1052" {stroke}/>',
        "thinking": f'<ellipse cx="1060" cy="1055" rx="22" ry="18" fill="{inner}"/>',
    }
    dy = y - 1040
    out = {k: f'<g transform="translate(0 {dy})">{v}</g>' for k, v in m.items()}
    out["default"] = neutral or out["default"]   # `neutral` est déjà en coordonnées absolues
    return out
