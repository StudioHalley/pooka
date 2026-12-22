"""Moteur commun : génère les variantes d'expression d'un personnage (voir avatar.md).

Un personnage = un `source.svg` sans yeux (avec les marqueurs <!--eyes--> et, en option,
<!--mouth-->) + une `Spec` qui décrit les yeux. Le moteur écrit <nom>_<expression>.svg
pour chaque expression, plus un preview.html.
"""
import math
from dataclasses import dataclass, field
from pathlib import Path

EXPRESSIONS = ["neutral", "happy", "joy", "sad", "angry", "surprised", "sleepy", "blink", "wink",
               "love", "dizzy", "look_left", "look_right", "suspicious", "thinking"]


@dataclass
class Spec:
    name: str
    left: tuple            # centre de l'œil gauche (unités du viewBox)
    right: tuple           # centre de l'œil droit
    w: float               # largeur d'un œil au repos
    h: float               # hauteur d'un œil au repos
    fill: str              # couleur de l'œil
    lid: str               # couleur des paupières = couleur de l'orbite derrière l'œil
    stroke: str            # couleur des yeux « dessinés » (arcs, croix, traits)
    pupil: str | None = None          # couleur de la pupille (None : œil uni)
    pupil_size: tuple = (.32, .6)     # pupille : largeur et hauteur en fraction de l'œil (fente .32/.6, ronde .55/.5)
    shine: str | None = "#fff"        # reflet dans l'œil (None : aucun)
    lashes: str | None = None         # cils sur les yeux ouverts, côté extérieur (None : aucun)
    white: str | None = None          # blanc de l'œil : `fill` devient l'iris, rond, dans le blanc (None : œil plein)
    iris_size: tuple = (.84, .52)     # iris : largeur et hauteur en fraction de l'œil (avec `white`)
    cheek: str = "#FF7BA3"
    cheek_off: tuple = (20, 170)      # joues : écart vers l'extérieur, vers le bas (à l'échelle de référence : œil de 154 de large)
    tear: str = "#9BE3FF"
    heart: str = "#FF5C8A"
    zzz: str = "#3EC0F0"
    mouths: dict = field(default_factory=dict)   # expression -> SVG ; clé "default" sinon
    preview_box: tuple = (0, 0, 2000, 2000)      # zone du viewBox montrée par preview.html


def _heart(spec: Spec, cx: float, cy: float) -> str:
    """Œil en cœur (`love`)."""
    s, k = spec.h / 310, spec.w / 154
    return (f'<path transform="translate({cx},{cy-5*s}) scale({k})" fill="{spec.heart}" '
            'd="M0,95 C-150,-10 -85,-115 -38,-105 C-12,-100 0,-80 0,-65 C0,-80 12,-100 38,-105 C85,-115 150,-10 0,95Z"/>')


def _xmark(spec: Spec, cx: float, cy: float) -> str:
    """Œil en croix (`dizzy`)."""
    d = .377 * spec.w
    return (f'<path d="M{cx-d},{cy-d} L{cx+d},{cy+d} M{cx+d},{cy-d} L{cx-d},{cy+d}" '
            f'stroke="{spec.stroke}" stroke-width="{.26*spec.w}" stroke-linecap="round"/>')


def generate(spec: Spec, folder: Path) -> None:
    src = (folder / "source.svg").read_text(encoding="utf-8")
    assert "<!--eyes-->" in src, "source.svg doit contenir le marqueur <!--eyes-->"
    s = spec.h / 310          # les formes ci-dessous sont dessinées pour un œil de 154×310
    k = spec.w / 154
    (lx, ly), (rx, ry) = spec.left, spec.right
    w, h = spec.w, spec.h

    def pill(cx, cy, pw=None, ph=None, pupil=True, look=0.0, lash=True):
        """Œil ouvert ; `look` : décalage du regard (iris dans le blanc, sinon tout l'œil) ;
        `lash` : ses cils (pas sous une paupière, qui les rognait quand l'œil était découpé)."""
        pw, ph = pw or w, ph or h
        if spec.white:
            out = f'<rect x="{cx-pw/2}" y="{cy-ph/2}" width="{pw}" height="{ph}" rx="{pw/2}" fill="{spec.white}"/>'
            # Iris rond, un peu bas dans le blanc (le blanc se voit surtout au-dessus).
            iw, ih = pw * spec.iris_size[0], ph * spec.iris_size[1]
            ix, iy = cx + look * (pw - iw) / 2, cy + ph * .1
            out += f'<ellipse cx="{ix}" cy="{iy}" rx="{iw/2}" ry="{ih/2}" fill="{spec.fill}"/>'
            if spec.pupil and pupil:
                qw, qh = iw * spec.pupil_size[0], ih * spec.pupil_size[1]
                out += f'<ellipse cx="{ix}" cy="{iy}" rx="{qw/2}" ry="{qh/2}" fill="{spec.pupil}"/>'
            if spec.shine and pupil:
                out += f'<circle cx="{ix+iw*.2}" cy="{iy-ih*.22}" r="{iw*.13}" fill="{spec.shine}"/>'
            if spec.lashes and lash:
                out += lashes(cx, cy, pw, ph)
            return out
        cx += look * pw * .3
        out = f'<rect x="{cx-pw/2}" y="{cy-ph/2}" width="{pw}" height="{ph}" rx="{pw/2}" fill="{spec.fill}"/>'
        if spec.pupil and pupil:
            qw, qh = pw * spec.pupil_size[0], ph * spec.pupil_size[1]
            out += f'<rect x="{cx-qw/2}" y="{cy-qh/2}" width="{qw}" height="{qh}" rx="{qw/2}" fill="{spec.pupil}"/>'
        if spec.shine and pupil:
            out += f'<circle cx="{cx+pw*.17}" cy="{cy-ph*.2}" r="{pw*.09}" fill="{spec.shine}"/>'
        if spec.lashes and lash:
            out += lashes(cx, cy, pw, ph)
        return out

    def lashes(cx, cy, pw, ph):
        """Trois cils sur l'arrondi du haut de l'œil, côté extérieur, un peu recourbés."""
        side = -1 if cx < (lx + rx) / 2 else 1
        r = pw / 2
        ox, oy = cx, cy - ph / 2 + r          # centre de l'arrondi du haut
        out = ""
        for a in (25, 50, 75):                # degrés au-dessus de l'horizontale
            t = math.radians(a)
            ux, uy = side * math.cos(t), -math.sin(t)
            x1, y1 = ox + ux * r * .95, oy + uy * r * .95
            x2, y2 = ox + ux * r * 1.5, oy + uy * r * 1.5
            qx, qy = (x1 + x2) / 2 + side * r * .08, (y1 + y2) / 2 - r * .1
            out += (f'<path d="M{x1:.1f},{y1:.1f} Q{qx:.1f},{qy:.1f} {x2:.1f},{y2:.1f}" fill="none" '
                    f'stroke="{spec.lashes}" stroke-width="{pw*.1:.1f}" stroke-linecap="round"/>')
        return out

    def clipped(side, cx, cy, lid):
        # La paupière est découpée un peu plus large que l'œil (`m`) : découpée juste à sa taille,
        # le bord lissé de l'œil restait visible en liseré au-dessus d'elle.
        cid, m = f"clip-{side}", w * .04
        return (f'<clipPath id="{cid}"><rect x="{cx-w/2-m}" y="{cy-h/2-m}" width="{w+2*m}" height="{h+2*m}" rx="{w/2+m}"/></clipPath>'
                f'{pill(cx, cy, lash=False)}<g clip-path="url(#{cid})">{lid}</g>')

    def lid_poly(cx, cy, y_outer, y_inner, side):
        """Paupière : hauteur de la ligne (relative à cy, échelle de référence) côté extérieur / intérieur."""
        xo, xi = (cx - 90 * k, cx + 90 * k) if side == "L" else (cx + 90 * k, cx - 90 * k)
        top = cy - h
        return f'<polygon points="{xo},{top} {xi},{top} {xi},{cy+y_inner*s} {xo},{cy+y_outer*s}" fill="{spec.lid}"/>'

    def arc(cx, cy, up=True):
        d, sw = .4 * w, .3 * w
        if up:
            return f'<path d="M{cx-d},{cy+40*s} Q{cx},{cy-85*s} {cx+d},{cy+40*s}" fill="none" stroke="{spec.stroke}" stroke-width="{sw}" stroke-linecap="round"/>'
        return f'<path d="M{cx-d},{cy-30*s} Q{cx},{cy+95*s} {cx+d},{cy-30*s}" fill="none" stroke="{spec.stroke}" stroke-width="{sw}" stroke-linecap="round"/>'

    def heart(cx, cy):
        return _heart(spec, cx, cy)

    def xmark(cx, cy):
        return _xmark(spec, cx, cy)

    def line(cx, cy):
        return f'<rect x="{cx-w/2}" y="{cy-.078*w}" width="{w}" height="{.156*w}" rx="{.078*w}" fill="{spec.stroke}"/>'

    def eyes(name):
        extras = ""
        if name == "neutral":
            l, r = pill(lx, ly), pill(rx, ry)
        elif name == "happy":
            l, r = arc(lx, ly), arc(rx, ry)
        elif name == "joy":
            l, r = arc(lx, ly - 10 * s), arc(rx, ry - 10 * s)
            dx, dy = spec.cheek_off
            extras = "".join(f'<ellipse cx="{x}" cy="{ly+dy*s}" rx="{70*k}" ry="{30*k}" fill="{spec.cheek}" opacity=".75"/>'
                             for x in (lx - dx * k, rx + dx * k))
        elif name == "sad":
            l = clipped("L", lx, ly, lid_poly(lx, ly, 20, -100, "L"))
            r = clipped("R", rx, ry, lid_poly(rx, ry, 20, -100, "R"))
            extras = f'<path d="M{lx-30*k},{ly+150*s} q{-22*k},{50*s} 0,{80*s} q{22*k},{-30*s} 0,{-80*s}z" fill="{spec.tear}"/>'
        elif name == "angry":
            l = clipped("L", lx, ly, lid_poly(lx, ly, -40, 50, "L"))
            r = clipped("R", rx, ry, lid_poly(rx, ry, -40, 50, "R"))
        elif name == "surprised":
            l, r = pill(lx, ly, 1.14 * w, 1.1 * h), pill(rx, ry, 1.14 * w, 1.1 * h)
        elif name == "sleepy":
            l = clipped("L", lx, ly, lid_poly(lx, ly, 20, 20, "L"))
            r = clipped("R", rx, ry, lid_poly(rx, ry, 20, 20, "R"))
            extras = (f'<text x="{rx+85*k}" y="{ry-8*s}" font-family="Arial Black,Arial" font-weight="900" font-size="{130*k}" fill="{spec.zzz}" opacity=".9">z</text>'
                      f'<text x="{rx+145*k}" y="{ry-98*s}" font-family="Arial Black,Arial" font-weight="900" font-size="{90*k}" fill="{spec.zzz}" opacity=".7">z</text>')
        elif name == "blink":
            l, r = line(lx, ly), line(rx, ry)
        elif name == "wink":
            l, r = pill(lx, ly), arc(rx, ry)
        elif name == "love":
            l, r = heart(lx, ly), heart(rx, ry)
        elif name == "dizzy":
            l, r = xmark(lx, ly), xmark(rx, ry)
        elif name in ("look_left", "look_right"):
            dx = (-45 if name == "look_left" else 45) * k
            if spec.white:
                look = -1 if name == "look_left" else 1
                l, r = pill(lx, ly, look=look), pill(rx, ry, look=look)
            else:
                l, r = pill(lx + dx, ly, .91 * w, .935 * h), pill(rx + dx, ry, .91 * w, .935 * h)
        elif name == "suspicious":
            def half(cx, cy, side):
                cover = f'<rect x="{cx-90*k}" y="{cy+60*s}" width="{190*k}" height="{200*s}" fill="{spec.lid}"/>'
                return clipped(side, cx, cy, lid_poly(cx, cy, -5, -5, side) + cover)
            l, r = half(lx, ly, "L"), half(rx, ry, "R")
        elif name == "thinking":
            l, r = pill(lx + 20 * k, ly + 20 * s, .91 * w, .8 * h), pill(rx + 20 * k, ry - 20 * s, w, 1.06 * h)
        else:
            raise ValueError(name)
        return f'<g id="eye-left">{l}</g><g id="eye-right">{r}</g>' + (f'<g id="extras">{extras}</g>' if extras else "")

    for n in EXPRESSIONS:
        svg = src.replace("<!--eyes-->", f'<g id="eyes" data-expression="{n}">{eyes(n)}</g>')
        mouth = spec.mouths.get(n, spec.mouths.get("default", ""))
        svg = svg.replace("<!--mouth-->", mouth)
        (folder / f"{spec.name}_{n}.svg").write_text(svg, encoding="utf-8")

    x, y, cw, ch = spec.preview_box
    vb = [float(v) for v in src.split('viewBox="')[1].split('"')[0].split()]
    sc = 420 / cw
    cells = "".join(
        f'<figure><div style="width:420px;height:{ch*sc:.0f}px"><img src="{spec.name}_{n}.svg" '
        f'style="width:{vb[2]*sc:.0f}px;left:{(vb[0]-x)*sc:.0f}px;top:{(vb[1]-y)*sc:.0f}px"></div><figcaption>{n}</figcaption></figure>'
        for n in EXPRESSIONS)
    (folder / "preview.html").write_text(
        '<!doctype html><meta charset="utf-8"><title>Aperçu</title><style>body{background:#667;display:flex;flex-wrap:wrap;'
        'gap:12px;padding:12px;font:14px sans-serif;color:#fff}figure{margin:0;text-align:center}'
        'div{overflow:hidden;position:relative}img{position:absolute}</style>' + cells, encoding="utf-8")
    print(len(EXPRESSIONS), "variantes dans", folder)


@dataclass
class Rig:
    """Version paramétrique d'un personnage (`<nom>_rig.svg`) : yeux, paupières, sourcils et bouche
    recalculés par l'avatar (app/src/puppet/) à partir d'un petit état numérique, au lieu d'une
    image par expression. Le reste du dessin vient de `source.svg`, qui marque ce qui bouge par des
    groupes `data-part` : `head` (la tête, qui penche), `ear` (dans une oreille recopiée en miroir),
    `tail` (une queue, une couette, un pan de cape : ce qui s'agite par moments ; il peut y en
    avoir plusieurs), chacun avec son pivot (`data-pivot="x y"`, ou `pivots` ici). Les mesures vont
    au front en JSON (`data-rig` de la racine).

    Les yeux suivent `Spec` : avec `white`, un iris qui bouge dans le blanc (Pooka) ; sinon une
    pilule pleine, qui bouge en entier dans l'orbite (les autres). Sans sourcils, la colère et la
    tristesse passent par l'inclinaison des paupières (`lid_tilt`)."""
    mouth_left: tuple             # coin gauche de la bouche au repos
    mouth_right: tuple            # coin droit
    mouth_mid: float              # hauteur du point de contrôle (milieu) de la lèvre du haut
    ink: str                      # contour de la bouche, fossette
    inner: str                    # intérieur de la bouche ouverte
    lid_line: str | None = None   # trait du bord des paupières (None : `stroke` de la Spec)
    brow: str | None = None       # couleur des sourcils (None : pas de sourcils)
    brow_y: float = 0             # hauteur des sourcils au repos
    brow_span: tuple = (230, 115) # bouts des sourcils (extérieur, intérieur), depuis l'axe du visage
    brow_width: float | None = None  # épaisseur des sourcils (None : à l'échelle des yeux)
    mouth_open: float = 120       # écart des lèvres, bouche grande ouverte
    mouth_style: str = "lips"     # lips : deux courbes ; muzzle : « w » sous la truffe ; carved : creusée
    nose: tuple | None = None     # muzzle : haut du trait qui descend de la truffe
    mouth_width: float = 22       # épaisseur du trait de la bouche
    min_open: float = 0           # ouverture toujours là (bouche creusée)
    tongue: str | None = None     # langue au fond de la bouche ouverte
    teeth: str | None = None      # stitch (squelette), fangs (crocs), incisors (capybara), snaggle (une dent de travers), carved (citrouille)
    teeth_color: str = "#FFFFFF"
    rim: str | None = None        # carved : bord éclairé, décalé vers le bas
    glow: str | None = None       # carved : lueur de la bougie au fond de la bouche ouverte
    dimple: bool = False          # fossette au coin droit (le sourire en coin de Pooka)
    lid_tilt: float = 0           # inclinaison des paupières avec l'angle des sourcils (colère, tristesse)
    rest: dict = field(default_factory=dict)   # repos propre au personnage (paramètres de moods.ts)
    pivots: dict = field(default_factory=dict) # pivot des groupes data-part qui n'ont pas de data-pivot


def write_rig(spec: Spec, rig: Rig, folder: Path) -> None:
    """Écrit `<nom>_rig.svg` à partir de `source.svg` : les marqueurs <!--eyes--> et <!--mouth-->
    deviennent les éléments que le front redessine (vides : il les dessine au montage)."""
    import json
    import re
    src = (folder / "source.svg").read_text(encoding="utf-8")
    # Ce qui bouge par l'attribut transform : une animation CSS (`anim-tail`) l'écraserait.
    src = re.sub(r'<g class="anim-tail"([^>]*?) style="transform-origin[^"]*"', r'<g\1', src)
    src = src.replace('<g class="anim-tail" ', '<g ')
    # Ce qui n'appartient qu'aux variantes figées (des sourcils peints, que le rig fait bouger).
    src = re.sub(r'\s*<g data-face-only(?:="")?>.*?</g>', '', src, flags=re.S)
    for part, (x, y) in rig.pivots.items():
        src = re.sub(rf'data-part="{part}"(?! data-pivot)', f'data-part="{part}" data-pivot="{x} {y}"', src)
    for m in re.finditer(r'data-part="(head|ear|tail)"(?! data-pivot)', src):
        raise AssertionError(f'source.svg : data-part="{m.group(1)}" sans pivot')
    w, h = spec.w, spec.h
    s, k = h / 310, w / 154
    (lx, ly), (rx, ry) = spec.left, spec.right
    hidden = 'opacity="0" visibility="hidden"'
    white = spec.white is not None
    lid_line = rig.lid_line or spec.stroke

    def ball(cx, cy):
        """Ce que les paupières découvrent : le blanc et l'iris, ou la pilule pleine."""
        if white:
            iw, ih = w * spec.iris_size[0], h * spec.iris_size[1]
            qw, qh = iw * spec.pupil_size[0], ih * spec.pupil_size[1]
            ix, iy = cx, cy + h * .1
            return (f'<rect x="{cx-w/2}" y="{cy-h/2}" width="{w}" height="{h}" fill="{spec.white}"/>'
                    f'<g data-part="iris"><ellipse cx="{ix}" cy="{iy}" rx="{iw/2}" ry="{ih/2}" fill="{spec.fill}"/>'
                    f'<ellipse data-part="pupil" cx="{ix}" cy="{iy}" rx="{qw/2}" ry="{qh/2}" fill="{spec.pupil}"/>'
                    f'<circle cx="{ix+iw*.2}" cy="{iy-ih*.22}" r="{iw*.13}" fill="{spec.shine}"/></g>')
        m = w * .2
        out = f'<rect x="{cx-w/2-m}" y="{cy-h/2-m}" width="{w+2*m}" height="{h+2*m}" fill="{spec.fill}"/><g data-part="iris">'
        if spec.pupil:
            qw, qh = w * spec.pupil_size[0], h * spec.pupil_size[1]
            out += f'<ellipse data-part="pupil" cx="{cx}" cy="{cy}" rx="{qw/2}" ry="{qh/2}" fill="{spec.pupil}"/>'
        if spec.shine:
            out += f'<circle cx="{cx+w*.17}" cy="{cy-h*.2}" r="{w*.09}" fill="{spec.shine}"/>'
            out += f'<circle cx="{cx-w*.12}" cy="{cy+h*.16}" r="{w*.04}" fill="{spec.shine}" opacity=".6"/>'
        return out + '</g>'

    def eye(side, cx, cy):
        line = f'fill="none" stroke="{lid_line}" stroke-linecap="round"'
        top_w, bottom_w = (12 * h / 236, 10 * h / 236) if white else (.16 * w, .26 * w)
        lashes = (f'<path data-part="lashes" fill="none" stroke="{spec.lashes}" stroke-width="{w*.1:.1f}" stroke-linecap="round"/>'
                  if spec.lashes else "")
        return (f'<g id="eye-{side}"><g data-part="look">'
                f'<g data-part="body"><g clip-path="url(#eye-clip-{side})">'
                f'<g data-part="ball" clip-path="url(#lids-{side})">{ball(cx, cy)}</g></g>'
                f'<path data-part="lid-top" {line} stroke-width="{top_w:.1f}"/>'
                f'<path data-part="lid-bottom" {line} stroke-width="{bottom_w:.1f}"/>{lashes}</g>'
                f'<g data-part="heart" {hidden}>{_heart(spec, cx, cy)}</g>'
                f'<g data-part="cross" {hidden}>{_xmark(spec, cx, cy)}</g></g></g>')

    clips = "".join(
        f'<clipPath id="eye-clip-{side}"><rect x="{cx-w/2}" y="{cy-h/2}" width="{w}" height="{h}" rx="{w/2}"/></clipPath>'
        f'<clipPath id="lids-{side}"><path data-part="lids-{side}"/></clipPath>'
        for side, cx, cy in (("left", lx, ly), ("right", rx, ry)))
    clips += '<clipPath id="mouth-clip"><path data-part="mouth-clip"/></clipPath>'
    brows = ""
    if rig.brow:
        bw = rig.brow_width or 26 * h / 236
        brow = f'fill="none" stroke="{rig.brow}" stroke-width="{bw:.0f}" stroke-linecap="round"'
        brows = f'<path data-part="brow-left" {brow}/><path data-part="brow-right" {brow}/>'
    dx, dy = spec.cheek_off
    extras = (f'<g data-part="blush" {hidden}>'
              + "".join(f'<ellipse cx="{x}" cy="{ly+dy*s}" rx="{70*k}" ry="{30*k}" fill="{spec.cheek}" opacity=".75"/>'
                        for x in (lx - dx * k, rx + dx * k))
              + f'</g><g data-part="tear" {hidden}><path d="M{lx-30*k},{ly+150*s} q{-22*k},{50*s} 0,{80*s} q{22*k},{-30*s} 0,{-80*s}z" fill="{spec.tear}"/></g>'
              + f'<g data-part="zzz" {hidden}>'
              f'<text x="{rx+85*k}" y="{ry-8*s}" font-family="Arial Black,Arial" font-weight="900" font-size="{130*k}" fill="{spec.zzz}" opacity=".9">z</text>'
              f'<text x="{rx+145*k}" y="{ry-98*s}" font-family="Arial Black,Arial" font-weight="900" font-size="{90*k}" fill="{spec.zzz}" opacity=".7">z</text></g>')
    # Les sourcils vont au marqueur <!--brows--> s'il y en a un (sous un chapeau, qui les cache quand
    # ils montent), sinon avec les yeux.
    if "<!--brows-->" in src:
        src, brows = src.replace("<!--brows-->", brows), ""
    eyes = f'<g id="eyes" data-expression="rig">{eye("left", lx, ly)}{eye("right", rx, ry)}</g>{brows}{extras}'

    # La bouche : son trou (mouth), ce qu'on voit dedans (langue, dents, lueur, découpés par sa
    # forme), puis son contour par-dessus.
    inside = ""
    if rig.glow:
        inside += f'<ellipse data-part="glow" fill="{rig.glow}"/>'
    if rig.tongue:
        inside += f'<ellipse data-part="tongue" fill="{rig.tongue}"/>'
    if rig.teeth in ("fangs", "carved"):
        inside += f'<path data-part="teeth" fill="{rig.teeth_color}"/>'
    mouth = ""
    if rig.rim:
        mouth += f'<path data-part="mouth-rim" fill="{rig.rim}" transform="translate(8 10)"/>'
    stroke = f'stroke="{rig.ink}" stroke-width="{rig.mouth_width}"' if rig.mouth_style != "carved" else 'stroke="none"'
    mouth += (f'<path data-part="mouth" fill="{rig.inner}"/>'
              f'<g clip-path="url(#mouth-clip)">{inside}</g>'
              f'<path data-part="mouth-line" fill="none" {stroke} stroke-linejoin="round" stroke-linecap="round"/>')
    if rig.teeth in ("incisors", "snaggle"):
        mouth += f'<path data-part="teeth" fill="{rig.teeth_color}" stroke="{rig.ink}" stroke-width="{rig.mouth_width*.5:.0f}" stroke-linejoin="round"/>'
    if rig.teeth == "stitch":
        mouth += f'<path data-part="teeth" fill="none" stroke="{rig.ink}" stroke-width="{rig.mouth_width*.64:.0f}" stroke-linecap="round"/>'
    if rig.dimple:
        mouth += f'<path data-part="dimple" fill="none" stroke="{rig.ink}" stroke-width="{rig.mouth_width*.64:.0f}" stroke-linecap="round"/>'
    data = {
        "eyes": {"left": list(spec.left), "right": list(spec.right), "w": w, "h": h,
                 "style": "white" if white else "pill", "tilt": rig.lid_tilt},
        "mouth": {"left": list(rig.mouth_left), "right": list(rig.mouth_right), "mid": rig.mouth_mid,
                  "open": rig.mouth_open, "style": rig.mouth_style, "min": rig.min_open, "teeth": rig.teeth,
                  "width": rig.mouth_width, **({"nose": list(rig.nose)} if rig.nose else {})},
        "rest": rig.rest,
    }
    if rig.brow:
        data["brow"] = {"y": rig.brow_y, "outer": rig.brow_span[0], "inner": rig.brow_span[1]}
    attr = json.dumps(data, separators=(",", ":")).replace('"', "&quot;")
    assert "</defs>" in src, "source.svg : il faut un <defs>"
    svg = (src.replace("</defs>", clips + "</defs>", 1)
              .replace("<!--eyes-->", eyes).replace("<!--mouth-->", mouth)
              .replace("<svg ", f'<svg data-rig="{attr}" overflow="visible" ', 1))
    (folder / f"{spec.name}_rig.svg").write_text(svg, encoding="utf-8")
    print("version paramétrique :", folder / f"{spec.name}_rig.svg")


def lips(y: float, ink: str, inner: str, half: float = 75, **kw) -> Rig:
    """Rig d'une bouche standard (celle de `mouths.standard_mouths`, centrée en x = 1000, à `y`) :
    au repos, le même petit sourire."""
    return Rig(mouth_left=(1000 - half, y + 5), mouth_right=(1000 + half, y + 5), mouth_mid=y + 24,
               ink=ink, inner=inner, **kw)


def muzzle(nose_y: float, y: float, ink: str, inner: str, half: float = 62, drop: float = 8, **kw) -> Rig:
    """Rig d'un museau : le trait part de la truffe (`nose_y`) jusqu'au milieu du « w » (`y`), dont
    les coins sont à `half` de l'axe."""
    kw.setdefault("mouth_open", 150)
    kw.setdefault("mouth_width", 20)
    return Rig(mouth_style="muzzle", nose=(1000, nose_y), mouth_left=(1000 - half, y + drop),
               mouth_right=(1000 + half, y + drop), mouth_mid=y, ink=ink, inner=inner, **kw)
