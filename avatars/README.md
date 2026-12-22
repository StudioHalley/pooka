# Créer un personnage (avatar) pour Pooka

Recette pour fabriquer un nouveau personnage en SVG, avec ses variantes d'expressions, prêt à être
affiché par pooka. Le dragon (`avatars/dragon/`) a été fait avec cette recette.

## Ce que Pooka attend

Un personnage = **un dossier** de SVG nommés `<nom>_<expression>.svg`.

**Livré avec Pooka** : chaque dossier de `avatars/` qui a un `<nom>_neutral.svg` est compilé dans
l'exe (`app/src-tauri/build.rs`) et proposé par le menu « Personnage », sans rien déclarer. Son
identifiant est le nom du dossier (`dragon`, `pumpkin_knight`…) ; son nom à l'écran,
`character-<dossier>` dans `app/locales/fr.ftl` et `en.ftl` (le test `langues_completes` le
réclame). Pooka (`avatars/pooka/`), le personnage par défaut, est intégré à part : c'est `pooka`
(son ancien nom, `default`, est encore compris). Les icônes de l'appli sont tirées de la tête de Pooka :
`avatars/pooka/icon.py` écrit `app/src-tauri/icons/icon.svg` et `tray.svg`, dont `npx tauri icon`
tire les tailles (le mode d'emploi est en tête du script).

**À soi** : un profil dans `%APPDATA%\pooka\config.yaml` (il l'emporte sur un personnage livré du
même nom) :

```yaml
profiles:
  mon-perso:
    svg: C:/Users/moi/mon-perso        # le dossier (ou un seul fichier SVG : une image fixe)
    size: 350                          # plus grand côté, en pixels (facultatif)
```

Le choisir dans le menu « Personnage » de l'avatar, ou :

```
pooka-app -p dragon                    # l'afficher (identifiant d'un livré, ou nom d'un profil)
pooka-app say "Salut !"                # le faire parler
```

### Contrat sur les fichiers

| Règle | Pourquoi |
|---|---|
| Fond **transparent** (aucun rectangle de fond) | la fenêtre flotte sur le bureau |
| `viewBox` d'environ **2000 × 2000** (carré, personnage centré, ~5 % de marge) | les déplacements des yeux sont en unités du SVG : au plus 2 % de la largeur et 1,7 % de la hauteur (±40 et ±34), sur une ellipse |
| Dans `<nom>_neutral.svg`, les yeux dans deux groupes : `<g id="eye-left">` et `<g id="eye-right">` | Pooka mesure leur centre et les décale vers la souris |
| Au minimum `<nom>_neutral.svg` ; idéalement les 15 expressions ci-dessous | une expression absente est simplement ignorée |
| Pas de police exotique, pas d'image bitmap, pas de script | le SVG est inséré tel quel dans la page de l'avatar (filtres de flou acceptés, pas de `foreignObject`) |

### Les 15 expressions (noms fixes)

`neutral` (repos), `blink` (clignement), `look_left`, `look_right`, `happy`, `joy`, `sad`, `angry`,
`surprised`, `sleepy`, `wink`, `love`, `dizzy`, `suspicious`, `thinking`.
Au repos le personnage cligne et regarde autour de lui ; `happy`, `joy`, `surprised`, `wink` et
`love` servent de réactions au double-clic.

## La recette

### 1. Dessiner `source.svg` : le personnage **sans yeux**

Dossier `avatars/<nom>/source.svg`, avec deux marqueurs que le moteur remplace :

- `<!--eyes-->` : à l'endroit où les yeux viennent s'insérer. Tout ce qui est **avant** est derrière
  les yeux (corps, tête, orbites), tout ce qui est **après** passe devant (mèches, accessoires).
- `<!--mouth-->` (facultatif) : la bouche, qui change avec l'expression.

Règles de style (pour que tous les personnages se ressemblent) :

- **À plat, sans contour** ; 2 ou 3 teintes par élément (couleur de base, ombre plus foncée sur le
  côté bas-droit, reflet plus clair en haut à gauche). Les rares contours servent aux cornes,
  nageoires et ailes.
- Formes rondes et mignonnes : grosse tête (environ la moitié de la hauteur), petit corps.
- Éléments symétriques (ailes, bras, pieds, cornes) : dessiner le côté gauche dans un `<g id="…-left">`
  puis `<use href="#…-left" transform="translate(2000 0) scale(-1 1)"/>`.
- Ordre de dessin : queue, ailes, corps, ventre, bras, pieds, cornes, nageoires, tête, museau,
  orbites, puis `<!--eyes-->` et `<!--mouth-->`.
- La tête est un `path` unique ; les reflets et ombres de la tête sont découpés par un `clipPath`
  de cette même forme.

### 2. Les yeux : des proportions de référence

Yeux en pilule : **largeur ≈ 12,5 %** et **hauteur ≈ 25 %** de la largeur de la tête,
centres écartés d'environ **36 %** de cette largeur. On garde ces rapports pour tous les
personnages (c'est ce qui donne les « gros yeux »). Exemple du dragon : tête de 1300 de large →
yeux de 164 × 326, centres en x = 765 et 1235, y = 650.

- **Orbite** : derrière chaque œil, une forme plus foncée que la peau, **plus large que l'œil**
  (`rx ≈ 0,9 × largeur`, `ry ≈ 0,65 × hauteur`) pour que l'œil puisse bouger sans en sortir.
  Le regard est borné à une ellipse : souris dans un coin, l'œil ne va pas au bout des deux
  courses à la fois (environ 70 % de chacune), et ces proportions suffisent. Avant (les deux
  courses au bout à la fois), il fallait `rx ≈ 1,07 × largeur`, `ry ≈ 0,77 × hauteur` (chevalier
  citrouille).
- **Couleur des paupières** = couleur exacte de l'orbite : une paupière est un aplat de cette
  couleur peint sur l'œil, ce qui donne l'illusion qu'elle se ferme.
- Œil plein et lumineux (faucheuse, chevalier citrouille), uni et foncé avec reflet (chien, fantôme) ou avec **pupille** et
  **reflet** : fente (`pupil_size=(.26, .66)`, dragon, chat) ou ronde (`(.5, .5)`, loup, raton laveur).
- **Blanc de l'œil** (facultatif) : `white="<couleur>"` dessine l'œil en blanc, avec un iris rond de
  la couleur `fill` (`iris_size`, en fraction de l'œil), un peu bas ; le regard de côté
  (`look_left`, `look_right`) déplace l'iris dans le blanc (Pooka). Des yeux un peu plus ronds que
  la référence lui vont mieux.
- **Cils** (facultatif) : `lashes="<couleur>"` ajoute trois cils recourbés en haut de chaque œil ouvert,
  côté extérieur (Claudette).
- Une orbite **unie** derrière les yeux : un reflet ou un dégradé à cet endroit laisse voir les
  paupières (aplats de la couleur de l'orbite) comme des taches. L'écran de Claudette n'a qu'un éclat
  dans un coin.
- Les yeux « dessinés » (arcs `^`, croix, traits) utilisent une couleur d'encre foncée ; sur une
  orbite sombre (masque du raton laveur, loup), prendre une encre claire.
- Pour un personnage sans orbite visible (fantôme), la couleur des paupières est celle du corps ;
  garder cette zone **plate** (pas de dégradé) pour que les paupières se fondent.

### 3. La bouche (facultatif)

Un extrait de SVG par expression dans le dictionnaire `mouths` (clé `default` pour toutes les
autres). `avatars/mouths.py` fournit `standard_mouths(ink, inner, y, neutral, tongue)` : toutes les
bouches prêtes, à décaler à la hauteur `y` du museau, avec une bouche au repos propre au personnage
(`neutral`, en coordonnées absolues) : sourire discret au repos, grand sourire ouvert pour `happy`/`joy`/`love`/`wink`, moue pour
`sad`, zigzag pour `angry`, « o » pour `surprised`, trait pour `sleepy`.

### 4. Générer

`avatars/<nom>/make.py` décrit les yeux avec une `Spec` et appelle le moteur commun
`avatars/avatar_gen.py` :

```python
SPEC = Spec(name="dragon", left=(765, 650), right=(1235, 650), w=164, h=326,
            fill="#FFC531", pupil="#2A1B3D", shine="#fff",
            lid="#3FA066",            # = couleur de l'orbite
            stroke="#2A1B3D",         # arcs, croix, traits
            cheek="#FF9EB5", cheek_off=(115, 215), mouths=MOUTHS,
            preview_box=(300, 200, 1400, 1000))
```

```
python avatars/<nom>/make.py
```

Le moteur écrit les 15 `<nom>_<expression>.svg` et un `preview.html`, puis, avec une `Rig`, la
version que l'avatar anime (`<nom>_rig.svg`, voir [Version paramétrique](#version-paramétrique-tous-les-personnages)). Un personnage de plus =
un nouveau dossier avec son `source.svg` et son `make.py` ; le moteur ne change pas.

### 5. Vérifier

1. Ouvrir `preview.html` (via un petit serveur : `python -m http.server` à la racine du projet) :
   les 15 visages doivent être lisibles et les paupières doivent se fondre dans l'orbite.
2. Lui donner son nom (`character-<dossier>` dans `app/locales/fr.ftl` et `en.ftl`), recompiler
   l'avatar, le choisir dans le menu « Personnage » (ou `pooka-app -p <dossier>`) : le
   personnage doit flotter sans fond, cligner, suivre la souris sans que les yeux sortent des
   orbites. Pour l'essayer sans recompiler, un profil de `config.yaml` qui pointe vers son
   dossier suffit.
3. `pooka-app say "texte"` : la bulle apparaît à côté de la tête.

## Parties animées des variantes (facultatif)

Ce qui suit ne vaut que pour les 15 variantes (le repli, et un profil sans version paramétrique) :
la version paramétrique marque ses parties par `data-part` (voir plus bas).

Tout le personnage respire, flotte et bouge selon l'expression sans rien dans son SVG. Une partie
qui bouge seule (queue, ailes, cape…) se marque dans `source.svg`, puis `make.py` la recopie dans
les 15 variantes. Exemple, la queue du chat :

```xml
<g class="anim-tail" style="transform-origin: 1270px 1700px">
  <path d="M1270 1700 C1600 1800 …"/>
</g>
```

- **Une classe `anim-<partie>`, pas un id** : Pooka renomme les id de chaque variante
  (`prefixIds`), pas les classes.
- **Le pivot dans le SVG**, en unités du dessin (`px` = unités du `viewBox`) : le point autour
  duquel la partie tourne, par exemple la base de la queue, cachée sous le corps.
- **Le mouvement dans `app/src/style.css`**, jamais dans le SVG (un `<style>` s'appliquerait à toute
  la page). Parties connues :

  | Classe | Mouvement |
  |---|---|
  | `anim-tail` | battement de temps en temps au repos, et avec `happy`, `joy`, `love` ; fouette avec `angry` |

  Une nouvelle sorte de partie = de nouvelles règles dans `style.css`, à côté de celles de la queue.
- **Jamais en continu** : chaque image de la fenêtre transparente coûte cher en processeur. Une
  partie bouge le temps d'un petit geste (`#avatar.fidget`, posé de temps
  en temps par l'avatar) ou d'une expression (`#avatar[data-expr="…"]`), quelques cycles, puis
  s'arrête.
- **De la place autour** : le SVG coupe ce qui sort de son `viewBox`, y compris en mouvement.
- **Parties en miroir** (`<use href="#…-left" …>`) : un attribut `transform` posé sur un groupe
  de l'original est suivi par la copie, en miroir (vu avec les oreilles de la version
  paramétrique de Pooka). Avec une animation CSS (`anim-*`), pas encore vérifié (premier cas : les
  ailes du dragon). Un bras qui fait coucou seul doit de toute façon sortir du miroir.

## Version paramétrique (tous les personnages)

L'avatar n'affiche plus les 15 variantes : `make.py` écrit aussi `<nom>_rig.svg` (`write_rig` de
`avatar_gen.py`), que l'avatar anime à partir d'un petit état numérique (`app/src/puppet/`). Une
expression y est une humeur, un jeu de valeurs (`moods.ts`) vers lequel chaque paramètre glisse par
un ressort. Les 15 variantes restent générées : aperçu dans le menu « Personnage », icônes
(`icon.py`), et repli si la version paramétrique ne se monte pas (un profil de `config.yaml` sans
`*_rig.svg` dans son dossier garde ses variantes).

### Dans `make.py` : une `Rig`

```python
from avatar_gen import Spec, generate, lips, muzzle, write_rig

RIG = lips(1040, INK, MOUTH, tongue="#FF8FA5", teeth="fangs", lid_tilt=1)

if __name__ == "__main__":
    here = Path(__file__).resolve().parent
    generate(SPEC, here)
    write_rig(SPEC, RIG, here)
```

- **La bouche** : `lips(y, encre, intérieur, half=75)` pour une bouche standard (celle de
  `mouths.py` à `y`), `muzzle(y_truffe, y, …)` pour un museau en « w » sous la truffe (chien, chat,
  loup…). Une bouche à part se décrit par `Rig(...)` directement (`mouth_left`, `mouth_right`,
  `mouth_mid`, voir Claudette et le chevalier citrouille).
- **Les détails** : `tongue` (langue, bouche ouverte), `teeth` (`fangs` crocs, `incisors`
  capybara, `snaggle` une dent de travers, `stitch` dents au trait du squelette, `carved`
  citrouille), `dimple` (fossette), `mouth_style="carved"` avec `rim`, `glow` et `min_open` pour
  une bouche creusée toujours ouverte.
- **Les sourcils** : `brow` (couleur, souvent celle des cheveux), `brow_y`, `brow_span`
  (écart et largeur), `brow_width` (épaisseur). Sans sourcils, `lid_tilt` penche les paupières
  à leur place (triste, fâché) : c'est le choix des animaux et des yeux en orbite.
- **Le repos** : `rest={"smile": .3}` s'ajoute sous chaque humeur (le sourire en coin de Pooka,
  la bouche de travers du zombie, la petite bouche ronde du fantôme).

### Dans `source.svg` : ce qui bouge

Des groupes `data-part` avec leur pivot en unités du dessin (`data-pivot="x y"`), sans effet sur
les variantes :

| `data-part` | Mouvement | Exemples |
|---|---|---|
| `head` | penche avec l'humeur et le regard | de la tignasse à la bouche ; plusieurs groupes si des parties sont derrière le corps (cheveux longs, auréole, chignon) |
| `ear` | frémit de temps en temps | oreilles, pectorales du thon, tige de la citrouille |
| `tail` | se balance, plus fort quand l'humeur change | queues, bras qui fait coucou, drapeau, ailes, pompon, épée |

- `data-amp` (défaut 1) règle l'amplitude d'un `tail` : `.6` pour une épée, `2` pour une petite
  aile. Plusieurs `tail` se balancent en décalé.
- Un groupe dans une partie en miroir (`<g id="arm-left">` recopié par `<use>`) : la copie suit,
  en miroir.
- `<g data-face-only>` : ce qui n'existe que dans les variantes (les sourcils dessinés du raton
  laveur, remplacés par les sourcils animés).
- `<!--brows-->` : où poser les sourcils, s'ils doivent passer sous un chapeau ou un casque (sinon
  ils vont avec les yeux, au-dessus de tout).
- `write_rig` retire `anim-tail` (une animation CSS écraserait la rotation posée par le front) et
  vérifie que chaque partie a son pivot. Le test `personnages_parametriques` (`main.rs`) vérifie
  que chaque personnage livré a sa version paramétrique complète.

## Demander un nouveau personnage à Claude

> Crée un personnage « <description> » en suivant `avatars/README.md` : `avatars/<nom>/source.svg`,
> `make.py`, les 15 expressions et la version paramétrique, vérifie l'aperçu et le rendu dans pooka.

Préciser : l'espèce, la palette, les accessoires, et si les yeux sont pleins ou avec pupille.

## Personnages existants

| Dossier | Personnage | Yeux | Particularités |
|---|---|---|---|
| `avatars/pooka/` (intégré à Pooka) | Pooka, petit esprit farceur de la forêt (folklore irlandais) | blancs, iris brun, pupille ronde | sans orbite (paupières couleur peau) ; tignasse rousse en épis (`source.svg` écrit par un script : touffes calculées autour du crâne), longues oreilles pointues, cape verte et broche celtique, sabots, queue en panache animée (`anim-tail`) |
| `avatars/claudette/` | Claudette, petite robote qui flotte | bleu clair, pupille ronde, cils | tête-écran (paupières couleur de l'écran), bouche lumineuse, joues roses ; carré violet à frange, haute queue de cheval nouée d'un nœud rose, animée (`anim-tail`), écouteurs, corps en toupie à cœur, pointe lumineuse et lueur dessous (`source.svg` écrit par `draw.py`) |
| `avatars/dragon/` | dragon vert, ailes violettes | jaunes, pupille en fente | cornes, nageoires, queue à pointe |
| `avatars/dog/` | chien beige | bruns foncés unis | oreilles tombantes, langue |
| `avatars/cat/` | chat roux | verts, pupille en fente | rayures, moustaches, queue dressée |
| `avatars/ghost/` | fantôme blanc | noir bleuté unis | corps festonné, joues roses |
| `avatars/wolf/` | louveteau gris | bleu glacier, pupille ronde | museau allongé, collerette de poils |
| `avatars/raccoon/` | raton laveur | crème, pupille ronde | masque noir = orbites, queue annelée |
| `avatars/hermes/` | Hermès, le messager des dieux en coursier d'aujourd'hui | blanc et iris vert, pupille ronde | sans orbite (paupières couleur peau), dessin écrit par `draw.py`, casquette et baskets ailées, sweat à capuche, sacoche, signe V |
| `avatars/zombie/` | zombie vert pâle (Halloween) | jaune pâle, petite pupille ronde | orbites creusées violettes, cicatrice recousue, chemise déchirée, orteil qui sort de la chaussure |
| `avatars/reaper/` | faucheuse (Halloween) | jaunes lumineux unis | visage d'ombre = orbite, encre claire ; capuche, mains d'os, faux |
| `avatars/skeleton/` | squelette (Halloween) | blancs, pupille ronde violette | orbites noires, encre couleur d'os ; fait coucou, seau-citrouille de bonbons |
| `avatars/witch/` | petite sorcière (Halloween) | verts, pupille ronde | sans orbite (paupières couleur peau), chapeau pointu, cheveux roux, bas rayés, balai |
| `avatars/firefighter/` | petit pompier | bruns, pupille ronde | sans orbite ; casque rouge à écusson, veste à bandes réfléchissantes, lance qui arrose |
| `avatars/astronaut/` | petit astronaute | foncés unis | sans orbite ; casque de verre (reflets devant, loin des yeux), combinaison, planète et étoiles |
| `avatars/handyman/` | petit bricoleur | bruns, pupille ronde | sans orbite ; casque de chantier, crayon à l'oreille, salopette, ceinture à outils, clé |
| `avatars/racer/` | petit pilote de course | bleus, pupille ronde | sans orbite ; épis blonds, combinaison n° 7, casque sous le bras, drapeau à damier |
| `avatars/jesus/` | petit Jésus | bruns, pupille ronde | sans orbite ; auréole dorée, cheveux longs séparés au milieu (ils encadrent le visage sans toucher la zone des yeux), barbe et moustache (bouche à découvert dessous), robe claire, manteau rouge en écharpe, bras ouverts, agneau |
| `avatars/pumpkin_knight/` | chevalier à tête de citrouille (Halloween) | jaunes lumineux unis | orbites creusées (creux uni, bord éclairé par la bougie) assez grandes pour les coins de la course ; encre claire ; bouches sculptées à lui (pas les bouches standard) ; armure, tabard et cape violets, bouclier et épée |
| `avatars/capybara/` | capybara | foncés unis, reflet | sans orbite (paupières couleur du pelage) ; tête haute et rectangulaire, yeux hauts, grosse truffe large, corps en tonneau, mandarine sur la tête |
| `avatars/nurse/` | petite infirmière | bruns, pupille ronde, cils | sans orbite ; chignon, coiffe à croix turquoise (pas de croix rouge sur fond blanc : emblème protégé), tunique turquoise, stéthoscope, pansement |
| `avatars/doctor/` | petit médecin | verts, pupille ronde | sans orbite ; miroir frontal sur un bandeau (au-dessus de la course des yeux), sarrau blanc, chemise et cravate, stéthoscope, dossier à tracé de cœur |
| `avatars/bigeye_tuna/` | thon obèse (bigeye tuna) | grands (170 × 340), iris doré, grosse pupille ronde | orbites marine cerclées d'argent, encre claire ; poisson dressé sur sa queue en croissant, dos bleu nuit, ventre argenté, bande bleue irisée, dorsale jaune, longues pectorales, pinnules jaunes bordées de noir |
| `avatars/santa/` | petit père Noël | bleus, pupille ronde | sans orbite ; bonnet à pompon, grosse barbe blanche (bouche à découvert sous la moustache), joues roses, manteau bordé de blanc, cadeau |

Tous sont livrés avec pooka. Un profil de `config.yaml` reste utile pour un personnage à soi,
ou pour essayer un dossier en cours de dessin sans recompiler :

```yaml
profiles:
  essai:
    svg: C:/Users/moi/avatars/nouveau
    size: 250
```
