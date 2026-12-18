"""Dessine le source.svg de Pooka (sans yeux) : python avatars/pooka/draw.py, puis make.py.

Les touffes (tignasse, frange, jambes, queue) sont calculées ici plutôt qu'écrites à la main :
modifier ce script, pas source.svg."""
import math
import sys
from pathlib import Path

OUT = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parent / "source.svg"


def tufts(points, bend=0.35, close=True):
    """Chemin à touffes : courbes quadratiques entre les points, contrôle poussé sur le côté."""
    d = f"M{points[0][0]:.0f} {points[0][1]:.0f}"
    pts = points + ([points[0]] if close else [])
    bends = bend if isinstance(bend, (list, tuple)) else [bend]
    for i, ((x0, y0), (x1, y1)) in enumerate(zip(pts, pts[1:])):
        bend = bends[i % len(bends)]
        mx, my = (x0 + x1) / 2, (y0 + y1) / 2
        dx, dy = x1 - x0, y1 - y0
        cx, cy = mx - dy * bend, my + dx * bend
        d += f" Q{cx:.0f} {cy:.0f} {x1:.0f} {y1:.0f}"
    return d + (" Z" if close else "")


# Couleurs
SKIN, SKIN_SH, SKIN_HI = "#F2B88F", "#E09C72", "#F2B88F"
HAIR, HAIR_SH, HAIR_HI = "#D4532A", "#A63E1C", "#F07B45"
FUR, FUR_SH, FUR_HI = "#8A5230", "#663A20", "#A86A40"
CAPE, CAPE_SH, CAPE_HI = "#55733A", "#40592B", "#6F9150"
GOLD, GOLD_SH = "#E0AE4A", "#A97A24"
HOOF = "#3A2A22"
EAR_IN = "#E58C78"

HEAD = ("M1000 340 C1310 340 1490 520 1490 760 C1490 955 1355 1100 1180 1148 "
        "C1120 1164 1060 1170 1000 1170 C940 1170 880 1164 820 1148 "
        "C645 1100 510 955 510 760 C510 520 690 340 1000 340 Z")

# Tignasse derrière la tête : touffes vers le haut et les côtés.
# Tignasse folle derrière la tête : des touffes posées sur le crâne, base large (creux juste au-delà
# du contour de la tête), longueurs et inclinaisons variées : ébouriffé, mais tout tient à la tête.
HX, HY, HRX, HRY = 1000, 770, 490, 430
LENGTHS = [150, 220, 180, 250, 200, 260, 170, 230, 190, 210, 160]
TILTS = [-16, 10, -8, 14, -12, 6, 14, -10, 12, -14, 8]


def around(angle, scale, extra=0.0):
    a = math.radians(angle)
    return (HX + (HRX * scale + extra) * math.cos(a), HY + (HRY * scale + extra) * math.sin(a))


# Chaque touffe, comme une flamme : creux, épaule, pointe (inclinée), épaule, creux.
hair_pts = [around(185, 0.98)]
valleys = [185 + i * 17 for i in range(11)]
for i, (v0, v1) in enumerate(zip(valleys, valleys[1:])):
    span, L, tilt = v1 - v0, LENGTHS[i % len(LENGTHS)], TILTS[i % len(TILTS)]
    hair_pts.append(around(v0 + span * .28 + tilt * .3, 1.0, L * .5))
    hair_pts.append(around((v0 + v1) / 2 + tilt, 1.0, L))
    hair_pts.append(around(v1 - span * .28 + tilt * .3, 1.0, L * .42))
    hair_pts.append(around(v1, 1.03))
hair_pts += [(1480, 880), (1000, 800), (520, 880)]
back_hair = tufts(hair_pts, bend=[0.12, 0.06, -0.06, -0.1])
# Épi : une mèche qui monte du crâne et se recourbe, enracinée dans la tignasse.
strays = [
    "M940 300 C930 190 960 100 1040 80 C1100 66 1130 120 1090 140 C1070 110 1040 110 1020 130 C995 160 1000 230 1010 310 Z",
]
# Frange devant le front : bas en pointes, au-dessus des yeux (pointes plus basses aux tempes).
fringe = tufts([
    (505, 720), (545, 560), (600, 660), (640, 500), (720, 600), (770, 470), (850, 575),
    (905, 450), (960, 540), (1030, 430), (1085, 560), (1150, 460), (1230, 590),
    (1280, 480), (1365, 640), (1420, 540), (1495, 720),
    (1500, 520), (1360, 360), (1180, 290), (1000, 300), (820, 290), (640, 360), (500, 520),
], bend=[0.22, 0.08, 0.3, 0.12, 0.26, 0.05, 0.2])
# Mèche qui retombe sur le front, entre les yeux (assez étroite pour ne pas toucher leur course).
forelock = "M960 470 C990 540 1010 600 990 660 C1040 620 1060 560 1050 480 Z"

# Queue rousse touffue, animée (pivot à sa base, sous la cape) : un panache le long d'une courbe.
def bez(t, p0, p1, p2, p3):
    u = 1 - t
    return tuple(u**3 * a + 3 * u * u * t * b + 3 * u * t * t * c + t**3 * d for a, b, c, d in zip(p0, p1, p2, p3))


def plume(p0, p1, p2, p3, widths, n=13, jag=0.13):
    left, right = [], []
    for i in range(n + 1):
        t = i / n
        x, y = bez(t, p0, p1, p2, p3)
        x2, y2 = bez(min(t + 0.01, 1), p0, p1, p2, p3)
        x1, y1 = bez(max(t - 0.01, 0), p0, p1, p2, p3)
        dx, dy = x2 - x1, y2 - y1
        k = math.hypot(dx, dy) or 1
        nx, ny = -dy / k, dx / k
        w = widths(t) * (1 + (jag if i % 2 else -jag))
        left.append((x + nx * w, y + ny * w))
        right.append((x - nx * w, y - ny * w))
    tip = bez(1, p0, p1, p2, p3)
    return left + [tip] + right[::-1]


TAIL = ((1300, 1660), (1600, 1660), (1800, 1380), (1640, 1010))
tail_w = lambda t: 30 + 105 * math.sin(math.pi * min(t, 0.92) / 0.92 * 0.75) if t < 0.92 else 30 + 105 * math.sin(math.pi * 0.75) * (1 - (t - 0.92) / 0.08 * 0.8)
tail_main = tufts(plume(*TAIL, tail_w, n=15, jag=0.18), bend=0.2)
# Ombre : le long du bord extérieur seulement.
tail_shade_path = tufts(plume(*[(x + 55, y + 20) for x, y in TAIL], lambda t: tail_w(t) * 0.45, n=13, jag=0.18), bend=0.2)
# Jambe velue accroupie (côté gauche), bord en touffes.
leg = tufts([
    (600, 1520), (640, 1450), (720, 1420), (800, 1440), (870, 1500), (900, 1580),
    (890, 1660), (870, 1730), (830, 1800), (760, 1820), (690, 1800), (640, 1760),
    (600, 1690), (580, 1610),
], bend=-0.12)
leg_shade = tufts([
    (880, 1560), (900, 1640), (880, 1720), (830, 1800), (760, 1820), (800, 1740), (850, 1660),
], bend=-0.12)

SVG = f"""<?xml version="1.0" encoding="utf-8"?>
<!-- Pooka : source sans yeux. make.py remplace les marqueurs eyes et mouth (voir avatars/README.md).
     Petit esprit farceur de la forêt, du folklore irlandais : tignasse rousse en épis, longues
     oreilles pointues, taches de rousseur, cape verte à capuche et broche en nœud celtique, jambes
     velues à sabots, accroupi, queue rousse touffue (animée : classe anim-tail).
     Pas d'orbite : les paupières ont la couleur de la peau. -->
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 2000 2000" width="2000" height="2000">
  <defs>
    <clipPath id="head-clip"><path d="{HEAD}"/></clipPath>
    <clipPath id="fringe-clip"><path d="{fringe}"/></clipPath>
    <clipPath id="hair-clip"><path d="{back_hair}"/></clipPath>
    <clipPath id="cape-clip"><path id="cape-shape" d="M760 1190 C640 1260 560 1420 500 1620 C480 1700 500 1770 560 1790 L1440 1790 C1500 1770 1520 1700 1500 1620 C1440 1420 1360 1260 1240 1190 Z"/></clipPath>
  </defs>

  <!-- queue rousse touffue, derrière tout ; animée par pooka (classe anim-tail), pivot à sa base.
       Les groupes data-part (queue, tête, oreille) sont ce que la version paramétrique fait bouger. -->
  <g class="anim-tail" data-part="tail" style="transform-origin: 1300px 1660px">
    <path d="{tail_main}" fill="{HAIR}"/>
    <path d="{tail_shade_path}" fill="{HAIR_SH}"/>
    <path d="M1600 1480 Q1660 1340 1640 1170 M1520 1580 Q1570 1540 1600 1480 M1690 1300 Q1700 1200 1670 1110" fill="none" stroke="{HAIR_HI}" stroke-width="22" stroke-linecap="round"/>
  </g>

  <!-- cape verte : dos et épaules -->
  <path d="M760 1190 C640 1260 560 1420 500 1620 C480 1700 500 1770 560 1790 L1440 1790 C1500 1770 1520 1700 1500 1620 C1440 1420 1360 1260 1240 1190 Z" fill="{CAPE}"/>
  <g clip-path="url(#cape-clip)">
    <path d="M1240 1190 C1360 1260 1440 1420 1500 1620 C1520 1700 1500 1770 1440 1790 L1320 1790 C1380 1600 1330 1380 1200 1220 Z" fill="{CAPE_SH}"/>
    <path d="M700 1300 C640 1400 600 1500 580 1600" fill="none" stroke="{CAPE_HI}" stroke-width="26" stroke-linecap="round"/>
    <!-- tunique entre les pans de la cape -->
    <path d="M880 1250 L1120 1250 C1150 1400 1160 1560 1150 1790 L850 1790 C840 1560 850 1400 880 1250 Z" fill="{CAPE_SH}"/>
    <path d="M850 1500 Q1000 1530 1150 1500 L1152 1545 Q1000 1575 848 1545 Z" fill="#6B4426"/>
  </g>

  <!-- jambes velues accroupies, sabots -->
  <g id="leg-left">
    <path d="{leg}" fill="{FUR}"/>
    <path d="{leg_shade}" fill="{FUR_SH}"/>
    <path d="M660 1500 Q700 1470 760 1470 M640 1560 Q670 1530 710 1525" fill="none" stroke="{FUR_HI}" stroke-width="18" stroke-linecap="round"/>
    <path d="M640 1790 C650 1740 720 1720 790 1730 C850 1740 880 1790 860 1850 C820 1880 700 1882 650 1860 C632 1840 632 1810 640 1790 Z" fill="{HOOF}"/>
    <path d="M760 1736 L748 1868" fill="none" stroke="#24190F" stroke-width="14" stroke-linecap="round"/>
    <path d="M670 1785 Q700 1755 750 1752" fill="none" stroke="#5A463A" stroke-width="14" stroke-linecap="round"/>
  </g>
  <use href="#leg-left" transform="translate(2000 0) scale(-1 1)"/>

  <!-- bras minces, mains posées devant, entre les sabots -->
  <g id="arm-left">
    <path d="M770 1330 C730 1420 740 1520 800 1610 C850 1680 890 1740 905 1790" fill="none" stroke="{SKIN}" stroke-width="74" stroke-linecap="round"/>
    <path d="M790 1380 C770 1450 780 1530 830 1610 C870 1670 900 1720 915 1770" fill="none" stroke="{SKIN_SH}" stroke-width="18" stroke-linecap="round" opacity=".7"/>
    <path d="M700 1300 C760 1270 820 1290 840 1340 C810 1380 740 1390 700 1360 Z" fill="{CAPE}"/>
    <ellipse cx="912" cy="1820" rx="64" ry="42" fill="{SKIN}"/>
    <path d="M862 1838 L856 1872 M896 1846 L894 1882 M930 1846 L934 1882 M960 1836 L970 1868" fill="none" stroke="{SKIN}" stroke-width="22" stroke-linecap="round"/>
  </g>
  <use href="#arm-left" transform="translate(2000 0) scale(-1 1)"/>

  <!-- capuche roulée autour du cou, broche en nœud celtique -->
  <path d="M640 1180 C700 1120 1300 1120 1360 1180 C1380 1250 1300 1290 1000 1290 C700 1290 620 1250 640 1180 Z" fill="{CAPE}"/>
  <path d="M1360 1180 C1380 1250 1300 1290 1000 1290 C1150 1270 1300 1240 1330 1170 Z" fill="{CAPE_SH}"/>
  <circle cx="1000" cy="1290" r="62" fill="{GOLD}"/>
  <circle cx="1000" cy="1290" r="62" fill="none" stroke="{GOLD_SH}" stroke-width="10"/>
  <g fill="none" stroke="{GOLD_SH}" stroke-width="12" stroke-linecap="round">
    <path d="M1000 1248 C1040 1270 1040 1310 1000 1322 C960 1310 960 1270 1000 1248 Z"/>
    <path d="M962 1300 C980 1260 1020 1252 1040 1280"/>
    <path d="M1038 1300 C1020 1260 980 1252 960 1280"/>
  </g>
  <circle cx="982" cy="1268" r="10" fill="#FFE29A"/>

  <g data-part="head">
  <!-- tignasse rousse, derrière la tête -->
  <path d="{back_hair}" fill="{HAIR_SH}"/>
  <g clip-path="url(#hair-clip)"><path d="{back_hair}" transform="translate(-26 -22)" fill="{HAIR}"/></g>
  {"".join(f'<path d="{d}" fill="{HAIR}"/>' for d in strays)}

  <!-- longues oreilles pointues -->
  <g id="ear-left"><g data-part="ear">
    <path d="M565 690 C440 650 290 580 150 480 C210 620 340 800 548 905 Z" fill="{SKIN}"/>
    <path d="M150 480 C210 620 340 800 548 905 L540 860 C380 780 260 650 150 480 Z" fill="{SKIN_SH}"/>
    <path d="M535 740 C430 705 330 640 245 565 C300 660 390 760 525 840 Z" fill="{EAR_IN}"/>
  </g></g>
  <use href="#ear-left" transform="translate(2000 0) scale(-1 1)"/>

  <!-- tête : la zone des yeux reste unie (les paupières ont la couleur de la peau) -->
  <path d="{HEAD}" fill="{SKIN}"/>
  <g clip-path="url(#head-clip)">
    <path d="{HEAD}" fill="{SKIN_SH}"/>
    <path d="{HEAD}" transform="translate(-50 -42)" fill="{SKIN}"/>
  </g>

  <!-- frange en épis -->
  <path d="{fringe}" fill="{HAIR}"/>
  <g clip-path="url(#fringe-clip)">
    <path d="{fringe}" transform="translate(70 30)" fill="{HAIR_SH}"/>
    <path d="{fringe}" transform="translate(40 15)" fill="{HAIR}"/>
  </g>
  <path d="{forelock}" fill="{HAIR}"/>
  <path d="M1000 490 C1020 540 1025 580 1012 620" fill="none" stroke="{HAIR_SH}" stroke-width="14" stroke-linecap="round"/>
  <path d="M600 430 Q700 340 830 320 M1090 320 Q1180 320 1260 360" fill="none" stroke="{HAIR_HI}" stroke-width="22" stroke-linecap="round"/>

  <!-- taches de rousseur, petit nez -->
  <g fill="#D98A5E">
    <circle cx="640" cy="930" r="11"/><circle cx="682" cy="954" r="12"/><circle cx="648" cy="978" r="10"/><circle cx="700" cy="992" r="9"/>
    <circle cx="1360" cy="930" r="11"/><circle cx="1318" cy="954" r="12"/><circle cx="1352" cy="978" r="10"/><circle cx="1300" cy="992" r="9"/>
    <circle cx="955" cy="890" r="8"/><circle cx="1045" cy="890" r="8"/><circle cx="1000" cy="872" r="7"/>
  </g>
  <ellipse cx="1000" cy="940" rx="46" ry="34" fill="#E8907A"/>
  <ellipse cx="986" cy="928" rx="14" ry="9" fill="#F7B8A4"/>

  <!--eyes-->
  <!--mouth-->
  </g>
</svg>
"""

OUT.write_text(SVG, encoding="utf-8")
print("source.svg écrit :", OUT)
