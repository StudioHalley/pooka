"""Dessine source.svg de Claudette : python avatars/claudette/draw.py [sortie]

Une petite robote qui flotte : tête-écran arrondie (yeux et bouche lumineux, posés par make.py),
carré violet à frange, haute couette nouée d'un nœud rose (animée : classe anim-tail), écouteurs
ronds, corps en toupie avec un cœur, pointe lumineuse et lueur dessous, bras courts. Pas de pieds.
Dessin original, fait par le code.
"""
import sys
from pathlib import Path

OUT = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parent / "source.svg"

BODY = "#F3EEFB"      # coque lavande très claire
BODY_SH = "#D5C8EE"
VIOLET = "#8458D6"
VIOLET_DK = "#4B3394"
HAIR = "#A57CEB"
HAIR_SH = "#8458D6"
HAIR_HI = "#C9AEF7"
PINK = "#FF7BA3"
PINK_SH = "#E0588A"
PINK_HI = "#FFC2D6"
GLOW = "#8FD8FF"
SCREEN = "#1F2A50"    # = paupières (make.py)

# Tête : 1000 de large (500 à 1500), de 260 à 1060.
HEAD = ("M1000 260 C1380 260 1500 330 1500 640 C1500 960 1400 1060 1000 1060 "
        "C600 1060 500 960 500 640 C500 330 620 260 1000 260 Z")
# Écran : il contient les yeux (centres x = 820 et 1180, y = 660) avec leur course, et la bouche.
SCREEN_D = ("M1000 420 C1290 420 1370 460 1370 680 C1370 900 1290 950 1000 950 "
            "C710 950 630 900 630 680 C630 460 710 420 1000 420 Z")

# Carré : derrière la tête, il dépasse sur les côtés jusqu'aux pointes arrondies du bas.
BACK_HAIR = ("M1000 200 C1400 200 1590 330 1582 620 C1578 820 1566 960 1500 1000 "
             "C1460 1022 1420 1000 1440 960 L560 960 C580 1000 540 1022 500 1000 "
             "C434 960 422 820 418 620 C410 330 600 200 1000 200 Z")


def fringe():
    """Frange : calotte sur le haut de la tête, bord en mèches pointues au-dessus de l'écran."""
    tips = [(1488, 610), (1400, 455), (1250, 468), (1090, 440), (930, 470), (770, 452), (612, 470), (512, 610)]
    d = "M512 610 C496 330 620 236 1000 236 C1380 236 1504 330 1488 610"
    for (x0, y0), (x1, y1) in zip(tips, tips[1:]):
        # Creux entre deux pointes : la courbe remonte vers le front.
        d += f" Q{(x0 + x1) / 2:.0f} {min(y0, y1) - 70:.0f} {x1} {y1}"
    return d + " Z"


FRINGE = fringe()

# Couette : une mèche épaisse au nœud, qui monte, retombe et s'enroule en s'effilant. Contour
# calculé autour d'une ligne médiane (courbes de Bézier) avec une largeur qui décroît.
SPINE = [((1330, 300), (1470, 170), (1680, 190), (1712, 400)),
         ((1712, 400), (1740, 590), (1620, 720), (1690, 870)),
         ((1690, 870), (1740, 970), (1860, 930), (1820, 840))]


def bez(t, p0, p1, p2, p3):
    u = 1 - t
    return tuple(u**3 * a + 3 * u * u * t * b + 3 * u * t * t * c + t**3 * d for a, b, c, d in zip(p0, p1, p2, p3))


def spine_points(n=18):
    pts = []
    for seg in SPINE:
        pts += [bez(i / n, *seg) for i in range(n)]
    return pts + [SPINE[-1][3]]


def smooth(points, closed=True):
    """Chemin lisse (Catmull-Rom) passant par les points."""
    n = len(points)
    d = f"M{points[0][0]:.0f} {points[0][1]:.0f}"
    rng = range(n) if closed else range(n - 1)
    for i in rng:
        p0, p1 = points[(i - 1) % n], points[i]
        p2, p3 = points[(i + 1) % n], points[(i + 2) % n]
        if not closed:
            p0, p3 = points[max(i - 1, 0)], points[min(i + 2, n - 1)]
        c1 = (p1[0] + (p2[0] - p0[0]) / 6, p1[1] + (p2[1] - p0[1]) / 6)
        c2 = (p2[0] - (p3[0] - p1[0]) / 6, p2[1] - (p3[1] - p1[1]) / 6)
        d += f" C{c1[0]:.0f} {c1[1]:.0f} {c2[0]:.0f} {c2[1]:.0f} {p2[0]:.0f} {p2[1]:.0f}"
    return d + (" Z" if closed else "")


def lock(width0, width1, shift=0.0):
    """Contour de la mèche : largeur width0 au nœud, width1 au bout ; `shift` décale vers l'intérieur
    de l'enroulement (pour l'ombre), en fraction de la largeur."""
    pts = spine_points()
    left, right = [], []
    for i, (x, y) in enumerate(pts):
        a, b = pts[max(i - 1, 0)], pts[min(i + 1, len(pts) - 1)]
        tx, ty = b[0] - a[0], b[1] - a[1]
        ln = (tx * tx + ty * ty) ** .5 or 1
        nx, ny = -ty / ln, tx / ln
        t = i / (len(pts) - 1)
        w = (width0 + (width1 - width0) * t ** .8) / 2
        o = shift * w
        left.append((x + nx * (w + o), y + ny * (w + o)))
        right.append((x - nx * (w - o), y - ny * (w - o)))
    return smooth(left + right[::-1])


TAIL = lock(210, 56)
TAIL_SH = lock(210, 56, shift=-.5)
TAIL_HI = smooth([bez(t, *SPINE[0]) for t in (.3, .55, .8, 1)] + [bez(t, *SPINE[1]) for t in (.2, .4)], closed=False)

SVG = f"""<?xml version="1.0" encoding="utf-8"?>
<!-- Claudette : source sans yeux. make.py remplace les marqueurs eyes et mouth (voir avatars/README.md).
     Écrit par draw.py : ne pas retoucher à la main. Petite robote à tête-écran, carré violet,
     couette nouée d'un nœud rose (animée : classe anim-tail), écouteurs, corps en toupie qui flotte.
     Les paupières ont la couleur de l'écran. -->
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 2000 2000" width="2000" height="2000">
  <defs>
    <clipPath id="head-clip"><path d="{HEAD}"/></clipPath>
    <clipPath id="screen-clip"><path d="{SCREEN_D}"/></clipPath>
    <clipPath id="tail-clip"><path d="{TAIL}"/></clipPath>
    <clipPath id="fringe-clip"><path d="{FRINGE}"/></clipPath>
    <clipPath id="body-clip"><path d="M1000 1090 C1180 1090 1262 1160 1262 1262 C1262 1420 1130 1590 1000 1640 C870 1590 738 1420 738 1262 C738 1160 820 1090 1000 1090 Z"/></clipPath>
    <filter id="hover-blur" x="-50%" y="-200%" width="200%" height="500%"><feGaussianBlur stdDeviation="14"/></filter>
  </defs>

  <!-- couette, derrière tout ; animée par pooka (classe anim-tail), pivot au nœud -->
  <g class="anim-tail" style="transform-origin: 1320px 320px">
    <path d="{TAIL}" fill="{HAIR_SH}"/>
    <g clip-path="url(#tail-clip)"><path d="{TAIL_SH}" fill="{HAIR}"/></g>
    <path d="{TAIL_HI}" fill="none" stroke="{HAIR_HI}" stroke-width="24" stroke-linecap="round" transform="translate(-30 -6)"/>
  </g>

  <!-- lueur sous elle : elle flotte -->
  <ellipse cx="1000" cy="1770" rx="190" ry="34" fill="{GLOW}" opacity=".22" filter="url(#hover-blur)"/>
  <ellipse cx="1000" cy="1770" rx="90" ry="14" fill="{GLOW}" opacity=".45" filter="url(#hover-blur)"/>

  <!-- cou, corps en toupie : ceinture, pointe violette et lumineuse, cœur -->
  <rect x="940" y="1030" width="120" height="90" rx="30" fill="{VIOLET_DK}"/>
  <path d="M1000 1090 C1180 1090 1262 1160 1262 1262 C1262 1420 1130 1590 1000 1640 C870 1590 738 1420 738 1262 C738 1160 820 1090 1000 1090 Z" fill="{BODY}"/>
  <g clip-path="url(#body-clip)">
    <path d="M1000 1090 C1180 1090 1262 1160 1262 1262 C1262 1420 1130 1590 1000 1640 C870 1590 738 1420 738 1262 C738 1160 820 1090 1000 1090 Z" fill="{BODY_SH}"/>
    <path d="M1000 1090 C1180 1090 1262 1160 1262 1262 C1262 1420 1130 1590 1000 1640 C870 1590 738 1420 738 1262 C738 1160 820 1090 1000 1090 Z" transform="translate(-40 -26)" fill="{BODY}"/>
    <rect x="600" y="1372" width="800" height="44" fill="{VIOLET}"/>
    <path d="M700 1540 Q1000 1590 1300 1540 L1300 1700 L700 1700 Z" fill="{VIOLET}"/>
    <path d="M700 1540 Q1000 1590 1300 1540 L1300 1556 Q1000 1606 700 1556 Z" fill="{HAIR}"/>
    <path d="M812 1180 C790 1240 786 1300 792 1350" fill="none" stroke="#FFFFFF" stroke-width="24" stroke-linecap="round"/>
  </g>
  <ellipse cx="1000" cy="1622" rx="36" ry="16" fill="{GLOW}"/>
  <path d="M1000 1300 C930 1250 900 1222 900 1190 C900 1160 924 1140 951 1140 C974 1140 991 1154 1000 1170 C1009 1154 1026 1140 1049 1140 C1076 1140 1100 1160 1100 1190 C1100 1222 1070 1250 1000 1300 Z" fill="{PINK}"/>
  <path d="M1000 1300 C1070 1250 1100 1222 1100 1190 C1100 1170 1090 1156 1076 1148 C1080 1200 1050 1250 1000 1300 Z" fill="{PINK_SH}"/>
  <circle cx="946" cy="1178" r="16" fill="{PINK_HI}"/>

  <!-- bras courts : épaule violette, manchette, main ronde -->
  <g id="arm-left">
    <path d="M800 1170 C748 1220 700 1290 676 1372" fill="none" stroke="{BODY}" stroke-width="92" stroke-linecap="round"/>
    <path d="M818 1204 C774 1250 732 1310 712 1376" fill="none" stroke="{BODY_SH}" stroke-width="22" stroke-linecap="round"/>
    <circle cx="806" cy="1150" r="50" fill="{VIOLET}"/>
    <circle cx="792" cy="1136" r="16" fill="{HAIR_HI}"/>
    <ellipse cx="670" cy="1390" rx="56" ry="30" fill="{VIOLET}" transform="rotate(14 670 1390)"/>
    <circle cx="660" cy="1436" r="54" fill="{BODY}"/>
    <path d="M696 1462 A54 54 0 0 1 624 1468" fill="none" stroke="{BODY_SH}" stroke-width="16" stroke-linecap="round"/>
  </g>
  <use href="#arm-left" transform="translate(2000 0) scale(-1 1)"/>

  <!-- carré violet, derrière la tête -->
  <path d="{BACK_HAIR}" fill="{HAIR_SH}"/>

  <!-- tête : coque, ombre en bas à droite, reflet -->
  <path d="{HEAD}" fill="{BODY}"/>
  <g clip-path="url(#head-clip)">
    <path d="{HEAD}" fill="{BODY_SH}"/>
    <path d="{HEAD}" transform="translate(-44 -38)" fill="{BODY}"/>
  </g>

  <!-- écouteurs ronds, par-dessus le carré -->
  <g id="ear-left">
    <circle cx="500" cy="700" r="96" fill="{VIOLET}"/>
    <circle cx="500" cy="700" r="64" fill="{HAIR}"/>
    <circle cx="500" cy="700" r="30" fill="{GLOW}"/>
    <circle cx="474" cy="664" r="14" fill="{HAIR_HI}"/>
  </g>
  <use href="#ear-left" transform="translate(2000 0) scale(-1 1)"/>

  <!-- écran : cadre, fond, reflet -->
  <path d="{SCREEN_D}" fill="{SCREEN}" stroke="{VIOLET_DK}" stroke-width="26"/>
  <g clip-path="url(#screen-clip)">
    <path d="M690 560 C720 480 800 452 920 448" fill="none" stroke="#FFFFFF" stroke-width="26" stroke-linecap="round" opacity=".14"/>
  </g>

  <!-- frange et nœud de la couette -->
  <path d="{FRINGE}" fill="{HAIR}"/>
  <g clip-path="url(#fringe-clip)">
    <path d="{FRINGE}" transform="translate(50 26)" fill="{HAIR_SH}"/>
    <path d="{FRINGE}" transform="translate(30 14)" fill="{HAIR}"/>
  </g>
  <path d="M640 360 Q760 278 920 266" fill="none" stroke="{HAIR_HI}" stroke-width="26" stroke-linecap="round"/>
  <g transform="rotate(-20 1320 300)">
    <path d="M1320 300 C1260 230 1180 240 1190 300 C1180 360 1260 370 1320 300 Z" fill="{PINK}"/>
    <path d="M1320 300 C1380 230 1460 240 1450 300 C1460 360 1380 370 1320 300 Z" fill="{PINK}"/>
    <path d="M1320 300 C1260 340 1220 352 1192 318 C1230 350 1280 330 1320 300 Z M1320 300 C1380 340 1420 352 1448 318 C1410 350 1360 330 1320 300 Z" fill="{PINK_SH}"/>
    <circle cx="1320" cy="300" r="34" fill="{PINK_SH}"/>
    <circle cx="1310" cy="290" r="10" fill="{PINK_HI}"/>
  </g>

  <!--eyes-->
  <!--mouth-->
</svg>
"""

OUT.write_text(SVG, encoding="utf-8")
print("source.svg écrit :", OUT)
