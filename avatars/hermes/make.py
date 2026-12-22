"""Génère les variantes d'Hermès, coursier d'aujourd'hui : python avatars/hermes/draw.py,
puis python avatars/hermes/make.py"""
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from avatar_gen import Spec, generate, lips, write_rig  # noqa: E402
from mouths import standard_mouths  # noqa: E402

INK = "#1E1B2E"      # cerne (INK de draw.py)
INNER = "#7A2430"    # intérieur de la bouche
SKIN = "#C98A5E"     # = SKIN de draw.py : visage, couleur des paupières
BROW = "#4B2E24"     # plus clair que les cheveux : levés, les sourcils passent devant la mèche
MOUTH_Y = 752

# Au repos, un sourire en coin. Les bouches standard, faites pour les grosses têtes, sont réduites.
NEUTRAL = (f'<path d="M944 752 Q1010 790 1066 734 M1056 724 Q1070 728 1072 742" fill="none" stroke="{INK}" '
           f'stroke-width="13" stroke-linecap="round"/>')
MOUTHS = {k: f'<g transform="translate(1000 {MOUTH_Y}) scale(.6) translate(-1000 {-MOUTH_Y})">{v}</g>'
          for k, v in standard_mouths(INK, inner=INNER, y=MOUTH_Y).items()}
MOUTHS["default"] = NEUTRAL

SPEC = Spec(
    name="hermes",
    left=(912, 634), right=(1088, 634),
    w=106, h=84,
    white="#FFFFFF", fill="#3E8F78", iris_size=(.6, .76),
    pupil=INK, pupil_size=(.5, .5), shine="#fff",
    lid=SKIN, stroke=INK,
    cheek="#F0705A", cheek_off=(20, 230),
    mouths=MOUTHS,
    preview_box=(300, 40, 1400, 1940),
)

# Version paramétrique : sourcils épais, sourire en coin au repos ; le bras du V, la sacoche et les
# ailes de la casquette et des baskets bougent.
RIG = lips(MOUTH_Y, INK, INNER, half=58, mouth_width=13, mouth_open=62,
           brow=BROW, brow_y=562, brow_span=(144, 36), brow_width=20, lid_line=INK,
           rest={"smile": .4, "smirk": .5})

if __name__ == "__main__":
    here = Path(__file__).resolve().parent
    generate(SPEC, here)
    write_rig(SPEC, RIG, here)
    # Paupières : le trait suit la hauteur de l'œil, trop fin pour ces yeux plus larges que hauts.
    rig = here / "hermes_rig.svg"
    svg = rig.read_text(encoding="utf-8")
    for lid, width in (("lid-top", 11), ("lid-bottom", 8)):
        svg, n = re.subn(rf'(data-part="{lid}"[^>]*stroke-width=")[^"]*', rf'\g<1>{width}', svg)
        assert n == 2, lid
    rig.write_text(svg, encoding="utf-8")
