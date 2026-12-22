"""Écrit source.svg d'Hermès, coursier d'aujourd'hui : python avatars/hermes/draw.py,
puis python avatars/hermes/make.py.

Le messager des dieux en livreur : sweat à capuche rouge, casquette et baskets ailées, sacoche au
sceau ailé ; une main dans la poche, l'autre fait le V. Aplats cernés d'un trait foncé.

Le dessin est fait dans un repère de 600 × 900 (axe du visage en x = 300), que `T` agrandit dans le
viewBox de 2000 (axe en x = 1000). `part` écrit les parties mobiles, pivot en unités du viewBox.
La peau reste unie autour des yeux, de la couleur des paupières (SKIN).
"""
from pathlib import Path

INK = "#1E1B2E"       # cerne
SKIN = "#C98A5E"      # visage et paupières
SKIN_SH = "#A2643F"
HAIR = "#2B1D1A"
HAIR_HI = "#5A3A2E"
BROW = "#4B2E24"
RED = "#FF5A36"
RED_HI = "#FF8061"
RED_SH = "#C93A1E"
JEAN = "#2C3154"
JEAN_HI = "#454C7A"
JEAN_SH = "#1D2140"
WHITE = "#FFFFFF"
WHITE_SH = "#C9D3E8"
GOLD = "#FFC53D"
GOLD_HI = "#FFE08A"
GOLD_SH = "#D9942A"
BAG = "#A96C3E"
BAG_SH = "#8A5530"

SCALE, DX, DY = 2.2, 340, 40
T = f'<g transform="translate({DX} {DY}) scale({SCALE})">'


def path(d, fill="none", stroke=None, width=0.0):
    s = (f' stroke="{stroke}" stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round"'
         if stroke else "")
    return f'<path d="{d}" fill="{fill}"{s}/>'


def disc(x, y, rx, fill, stroke=None, width=0.0, ry=None):
    s = f' stroke="{stroke}" stroke-width="{width}"' if stroke else ""
    return f'<ellipse cx="{x}" cy="{y}" rx="{rx}" ry="{ry or rx}" fill="{fill}"{s}/>'


def limb(d, width, color, ink=INK, edge=5):
    """Trait épais cerné : bras, cou, doigts, bandoulière."""
    return path(d, "none", ink, width + 2 * edge) + path(d, "none", color, width)


def wing(x, y, s, rot, flip=1, fill=WHITE, shade=WHITE_SH, width=5):
    """Aile, base en (x, y), ouverte vers la gauche (`flip` = -1 : vers la droite)."""
    d = ("M0 0 C-20 -50 -70 -84 -132 -92 C-124 -76 -114 -66 -102 -60 C-112 -58 -120 -58 -126 -60 "
         "C-114 -40 -98 -32 -84 -30 C-92 -26 -98 -26 -104 -26 C-84 -2 -36 14 0 0 Z")
    return (f'<g transform="translate({x} {y}) scale({s * flip} {s}) rotate({rot})">' + path(d, fill, INK, width / s)
            + path("M-18 -14 C-40 -44 -70 -58 -100 -70 M-20 -6 C-44 -26 -64 -34 -84 -38", "none", shade, width / s * .8)
            + '</g>')


def part(name, x, y, content, amp=None):
    a = f' data-amp="{amp}"' if amp else ""
    return f'<g data-part="{name}" data-pivot="{x * SCALE + DX:.0f} {y * SCALE + DY:.0f}"{a}>{T}{content}</g></g>'


def legs():
    s = path("M246 566 L306 566 L300 690 L292 816 L240 816 L238 690 Z", JEAN, INK, 6)
    s += path("M296 566 L362 566 C374 640 382 700 398 812 L348 820 L326 700 Z", JEAN, INK, 6)
    s += path("M254 600 L250 690 L252 780 M350 610 C358 670 368 730 378 786", "none", JEAN_HI, 6)
    s += path("M266 640 C274 650 286 650 294 644 M330 662 C340 670 352 668 360 660 M247 794 H290 M351 799 L392 793 "
              "M304 580 V622", "none", JEAN_SH, 6)
    return s


def shoes():
    s = path("M240 812 H290 C294 830 292 846 292 858 H204 C202 838 222 832 240 812 Z", WHITE, INK, 6)
    s += path("M202 850 H294 V862 H202 Z", GOLD, INK, 5)
    s += path("M348 816 L398 808 C416 826 442 832 440 854 L352 858 C350 844 346 830 348 816 Z", WHITE, INK, 6)
    s += path("M350 850 H442 V862 H350 Z", GOLD, INK, 5)
    s += path("M270 822 C274 830 274 836 272 842 M368 822 C366 830 366 836 370 842", "none", WHITE_SH, 6)
    s += path("M234 826 L250 834 M224 836 L240 844 M404 824 L390 834 M416 834 L400 844", "none", RED, 5)
    return s


def arm_v():
    """Bras levé, main qui fait le V."""
    s = limb("M368 416 C410 440 434 458 450 468 C464 440 470 412 470 386", 46, RED, edge=6)
    s += path("M388 420 C408 432 426 444 440 452", "none", RED_HI, 6)
    s += path("M436 482 C444 486 452 486 460 482 M446 450 C450 456 454 458 458 458", "none", RED_SH, 6)
    fingers = "M464 352 L456 306 M476 350 L492 308"
    s += limb(fingers, 13, SKIN) + disc(470, 364, 22, SKIN, INK, 6) + path(fingers, "none", SKIN, 13)
    s += path("M456 366 C464 358 476 360 484 368 M466 374 C470 370 476 370 480 374", "none", SKIN_SH, 4.5)
    return s + limb("M450 392 H490", 9, RED_SH, edge=4)


def body():
    s = path("M226 390 C256 370 344 370 376 390 C396 420 380 500 372 584 C330 596 276 596 236 584 "
             "C226 500 208 430 226 390 Z", RED, INK, 6)
    s += path("M366 420 C372 470 364 520 360 556", "none", RED_SH, 12)
    s += path("M240 570 C280 582 330 582 368 570", "none", RED_SH, 9)
    # bras gauche de l'image : la main dans la poche
    d = "M234 416 C200 446 184 476 188 498 C204 520 226 530 254 528"
    s += limb(d, 46, RED, edge=6) + path("M222 418 C200 438 184 462 180 480", "none", RED_HI, 6)
    s += path("M198 480 C204 488 210 492 218 494 M202 504 C210 506 216 506 222 504", "none", RED_SH, 6)
    # la poche, par-dessus la main
    return s + path("M258 494 H342 L358 554 H242 Z", RED, INK, 5) + path("M262 545 H342", "none", RED_SH, 6)


def bag():
    s = path("M336 540 H436 V622 C436 632 430 636 420 636 H350 C340 636 336 630 336 622 Z", BAG_SH, INK, 6)
    s += path("M332 536 H440 V582 C400 600 372 600 332 582 Z", BAG, INK, 6)
    s += path("M342 546 H430", "none", "#C98B58", 5)
    return s + wing(387, 582, .34, 8, 1, GOLD, INK, 3) + wing(387, 582, .34, 8, -1, GOLD, INK, 3)


def collar():
    s = limb("M300 340 V392", 50, SKIN_SH, edge=6)
    s += path("M226 392 C230 356 262 352 272 370 C284 402 316 402 328 370 C340 352 372 356 376 392 "
              "C350 430 250 430 226 392 Z", RED, INK, 6)
    s += path("M240 386 C244 374 252 368 260 372", "none", RED_HI, 6)
    return s + limb("M280 416 V462 M322 416 V452", 5, WHITE, edge=2.5)


def head():
    s = path("M202 220 C196 280 206 320 226 334 L374 334 C394 320 404 280 398 220 Z", HAIR, INK, 6)
    for x, k in ((212, 1), (388, -1)):
        s += disc(x, 270, 16, SKIN, INK, 5, 24) + path(f"M{x - 5 * k} 260 C{x + 3 * k} 264 {x + 3 * k} 274 {x - 3 * k} 282",
                                                       "none", SKIN_SH, 4)
    s += path("M216 220 C212 290 226 326 262 352 C284 366 316 366 338 352 C374 326 388 290 384 220 "
              "C370 160 230 160 216 220 Z", SKIN, INK, 6)
    s += path("M379 286 C372 316 356 336 334 349 C318 358 304 361 292 360 C330 350 356 324 370 292 Z", SKIN_SH)
    s += path("M302 284 L296 305 C300 309 306 309 310 306", "none", SKIN_SH, 5)
    # mèches, sous la casquette
    s += path("M206 236 C196 200 220 176 300 172 C380 176 404 200 394 236 C384 232 378 222 376 214 "
              "C366 230 346 232 334 228 C340 222 342 218 342 212 C318 232 280 232 258 224 C264 220 268 216 268 210 "
              "C250 230 226 236 206 236 Z", HAIR, INK, 6)
    return s + path("M226 218 C234 214 244 210 250 206 M306 218 C314 217 322 214 328 210", "none", HAIR_HI, 5)


def cap():
    s = path("M208 196 C204 90 396 90 392 196 C340 180 260 180 208 196 Z", GOLD, INK, 6)
    s += path("M222 168 C228 146 238 134 250 128", "none", GOLD_HI, 8)
    s += path("M300 118 V180 M258 124 C246 144 240 164 240 182 M342 124 C354 144 360 164 360 182", "none", GOLD_SH, 5)
    s += disc(300, 114, 8, GOLD, INK, 5)
    s += path("M208 194 C260 168 340 168 392 194 C410 204 402 216 388 212 C340 194 260 194 212 212 "
              "C198 216 190 204 208 194 Z", RED, INK, 6)
    return s + path("M226 196 C250 187 276 183 300 183", "none", RED_HI, 5)


def svg():
    p = ['<?xml version="1.0" encoding="utf-8"?>',
         "<!-- Hermès coursier : source sans yeux, écrite par draw.py. make.py remplace les marqueurs eyes et "
         "mouth (voir avatars/README.md). -->",
         '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 2000 2000" width="2000" height="2000">',
         '<defs></defs>',   # write_rig y met ses découpes
         T + legs() + '</g>',
         part("tail", 246, 824, wing(246, 824, .62, 2), 2),
         part("tail", 392, 818, wing(392, 818, .62, 2, -1), 2),
         T + shoes() + '</g>',
         part("tail", 372, 418, arm_v(), .7),
         T + body() + limb("M250 384 L372 545", 14, HAIR, edge=4) + '</g>',
         part("tail", 372, 540, bag(), .5),
         T + collar() + '</g>',
         f'<g data-part="head" data-pivot="1000 {372 * SCALE + DY:.0f}">',
         T + head() + '</g>',
         part("tail", 218, 176, wing(218, 176, .86, 14), 1.4),
         part("tail", 382, 176, wing(382, 176, .86, 14, -1), 1.4),
         T + cap() + '</g>',
         '<g data-face-only="">' + path("M858 566 C884 542 930 540 964 560 M1036 560 C1070 540 1116 542 1142 566",
                                        "none", BROW, 20) + '</g>',
         '<!--eyes-->', '<!--mouth-->', '</g>', '</svg>']
    return "\n".join(p) + "\n"


if __name__ == "__main__":
    out = Path(__file__).resolve().parent / "source.svg"
    out.write_text(svg(), encoding="utf-8")
    print(out)
