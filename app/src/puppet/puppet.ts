// Avatar paramétrique : un seul SVG (`<nom>_rig.svg`, écrit par `write_rig` de avatars/avatar_gen.py)
// dont les yeux, les paupières, les sourcils, la bouche, les oreilles et la queue sont redessinés à
// partir d'un petit état numérique (moods.ts). Chaque valeur glisse vers sa cible par un ressort
// amorti.
//
// Coût : chaque image de la fenêtre transparente est chère (voir local/docs/animation.md). La
// boucle ne tourne donc que pendant un mouvement (un ressort pas encore arrivé, un clignement, un
// battement de queue, la parole), au plus `FRAME_MS`, et s'arrête d'elle-même ; entre deux, de
// simples minuteurs programment le prochain clignement, tic ou regard. La respiration et le saut
// restent sur les enveloppes `#rig` et `#pose` (main.ts, style.css), qui ne redessinent pas le SVG.
import { hasMood, Param, Params, PARAMS, preset, RANGES } from "./moods";

type Point = [number, number];

/** Mesures du dessin (`data-rig` de la racine du SVG), en unités du viewBox. */
type RigData = {
  eyes: {
    left: Point;
    right: Point;
    w: number;
    h: number;
    /** `white` : un iris bouge dans le blanc (Pooka) ; `pill` : la pilule pleine bouge en entier. */
    style: "white" | "pill";
    /** Inclinaison des paupières avec l'angle des sourcils : la colère et la tristesse de ceux qui
     *  n'ont pas de sourcils. */
    tilt: number;
  };
  /** Absent : pas de sourcils. */
  brow?: { y: number; outer: number; inner: number };
  mouth: {
    left: Point;
    right: Point;
    mid: number;
    open: number;
    /** `lips` : deux courbes ; `muzzle` : un « w » sous la truffe ; `carved` : un trou creusé. */
    style: "lips" | "muzzle" | "carved";
    /** Ouverture toujours là (bouche creusée). */
    min: number;
    teeth: "stitch" | "fangs" | "incisors" | "snaggle" | "carved" | null;
    width: number;
    /** `muzzle` : haut du trait qui descend de la truffe. */
    nose?: Point;
  };
  /** Repos propre au personnage, sous chaque humeur. */
  rest: Partial<Params>;
};

type Eye = {
  center: Point;
  /** Côté extérieur du visage : -1 à gauche, 1 à droite. */
  side: -1 | 1;
  /** Ce qui suit le regard : tout l'œil (pilule), ou rien (l'iris bouge seul dans le blanc). */
  look: SVGGElement;
  /** Tout l'œil dessiné : il s'efface devant un cœur ou une croix. */
  body: SVGGElement;
  ball: SVGGElement;
  iris: SVGGElement;
  pupil: SVGEllipseElement | null;
  pupilSize: Point;
  lids: SVGPathElement;
  lidTop: SVGPathElement;
  lidBottom: SVGPathElement;
  lashes: SVGPathElement | null;
  heart: SVGGElement;
  cross: SVGGElement;
};

/** Une partie qui tourne autour de son pivot (`data-pivot`), d'autant plus que `amp` (`data-amp`) :
 *  un bras qui fait coucou bat plus large qu'une queue. */
type Swing = { el: SVGElement; pivot: Point; amp: number };

/** Ce que l'avatar s'autorise : tout, le minimum (`prefers-reduced-motion` : clignements rares, rien
 *  d'autre au repos), ou rien (réglage `animations: false`). Hors de `full`, une humeur ou un regard
 *  s'appliquent d'un coup, sans ressort. */
export type Motion = "full" | "reduced" | "still";

/** Au plus une image toutes les `FRAME_MS` (30 par seconde) : assez pour un dessin animé de cette
 *  taille. */
const FRAME_MS = 33;
const SPRING = { k: 110, c: 15 };
const GAZE_SPRING = { k: 260, c: 26 };
/** Une valeur est arrivée à moins de cette fraction de sa plage : invisible à l'écran. */
const SETTLED = 0.002;
const BLINK_MS = 170;
/** Écart entre deux clignements, selon `Motion` ; une fois sur cinq, un double clignement (`full`). */
const BLINK_EVERY: Record<Motion, Point | null> = { full: [1800, 6000], reduced: [8000, 15000], still: null };
const DOUBLE_BLINK = 0.2;
/** Écart entre deux tics d'oreille. */
const TWITCH_EVERY: Point = [3500, 9500];
/** Écart entre deux regards au hasard, quand les yeux ne suivent pas la souris. */
const WANDER_EVERY: Point = [3000, 7000];
/** Les yeux suivent la souris tant qu'elle a bougé il y a moins de ce délai, puis errent. */
const FOLLOW_MS = 3000;
/** Durée d'un battement de queue (un petit geste, ou un changement d'humeur). */
const TAIL_BURST_MS = 2500;
/** Distance (unités du dessin) à laquelle le regard est au bout de sa course. */
const GAZE_REACH = 700;

const between = ([a, b]: Point) => a + Math.random() * (b - a);
const clamp = (n: number, min: number, max: number) => Math.min(max, Math.max(min, n));
const f = (n: number) => n.toFixed(1);
/** Point d'une courbe de Bézier quadratique, à `t` de 0 à 1. */
const quad = (a: number, c: number, b: number, t: number) => (1 - t) * (1 - t) * a + 2 * (1 - t) * t * c + t * t * b;
/** Morceau de `t0` à `t1` d'une courbe quadratique (p0, c, p1), en commande SVG `M … Q …`. */
function slice(p0: Point, c: Point, p1: Point, t0: number, t1: number): string {
  const at = (t: number): Point => [quad(p0[0], c[0], p1[0], t), quad(p0[1], c[1], p1[1], t)];
  const w0 = (1 - t0) * (1 - t1);
  const w1 = (1 - t0) * t1 + t0 * (1 - t1);
  const w2 = t0 * t1;
  const q: Point = [p0[0] * w0 + c[0] * w1 + p1[0] * w2, p0[1] * w0 + c[1] * w1 + p1[1] * w2];
  const [a, b] = [at(t0), at(t1)];
  return `M${f(a[0])} ${f(a[1])} Q${f(q[0])} ${f(q[1])} ${f(b[0])} ${f(b[1])}`;
}

export class Puppet {
  private readonly svg: SVGSVGElement;
  private readonly rig: RigData;
  private readonly eyes: [Eye, Eye];
  private readonly parts: {
    browLeft: SVGElement | null;
    browRight: SVGElement | null;
    mouth: SVGElement;
    mouthClip: SVGElement;
    mouthLine: SVGElement;
    mouthRim: SVGElement | null;
    tongue: SVGElement | null;
    teeth: SVGElement | null;
    glow: SVGElement | null;
    dimple: SVGElement | null;
    blush: SVGElement | null;
    tear: SVGElement | null;
    zzz: SVGElement | null;
  };
  /** La tête, et ce qui penche avec elle derrière le corps (cheveux longs, auréole). */
  private readonly heads: Swing[];
  private readonly ears: Swing[];
  private readonly tails: Swing[];
  private mood = "neutral";
  /** Valeurs imposées par-dessus l'humeur (commande `mood`). */
  private overrides: Partial<Params> = {};
  private readonly target: Params;
  private readonly value: Params;
  private readonly speed: Params;
  private imposedGaze: Point | null = null;
  private readonly gaze = { x: 0, y: 0, vx: 0, vy: 0 };
  private cursorAt: Point | null = null;
  private cursorMoved = -Infinity;
  private wanderAt: Point = [0, 0];
  private follow = true;
  private walkDir = 0;
  private talking = false;
  private motion: Motion;
  private blinkStart = -1;
  private tailStart = -1;
  private readonly timers = { blink: 0, twitch: 0, wander: 0, follow: 0 };
  private loop = 0;
  private last = 0;
  /** Dernière valeur écrite de chaque attribut : une valeur inchangée ne touche pas le DOM. */
  private readonly written = new Map<Element, Map<string, string>>();
  private readonly onVisibility = () => this.visibility();

  /** `root` contient le SVG paramétrique, déjà inséré dans la page. Lève une erreur si le SVG n'a
   *  pas ce qu'il faut (l'appelant revient alors aux variantes figées). */
  constructor(root: HTMLElement, motion: Motion) {
    const svg = root.querySelector("svg");
    const data = svg?.getAttribute("data-rig");
    if (!svg || !data) throw new Error("SVG paramétrique sans data-rig");
    this.svg = svg;
    this.rig = JSON.parse(data) as RigData;
    const need = <T extends Element>(selector: string, inside: Element = svg): T => {
      const el = inside.querySelector<T>(selector);
      if (!el) throw new Error(`SVG paramétrique : ${selector} manquant`);
      return el;
    };
    const part = <T extends Element>(name: string, inside?: Element) => need<T>(`[data-part="${name}"]`, inside);
    const maybe = <T extends Element>(name: string, inside: Element = svg) => inside.querySelector<T>(`[data-part="${name}"]`);
    const eye = (side: "left" | "right"): Eye => {
      const g = need<SVGGElement>(`[id$="eye-${side}"]`);
      const pupil = maybe<SVGEllipseElement>("pupil", g);
      return {
        center: this.rig.eyes[side],
        side: side === "left" ? -1 : 1,
        look: part("look", g),
        body: part("body", g),
        ball: part("ball", g),
        iris: part("iris", g),
        pupil,
        pupilSize: pupil ? [pupil.rx.baseVal.value, pupil.ry.baseVal.value] : [0, 0],
        lids: part(`lids-${side}`),
        lidTop: part("lid-top", g),
        lidBottom: part("lid-bottom", g),
        lashes: maybe("lashes", g),
        heart: part("heart", g),
        cross: part("cross", g),
      };
    };
    this.eyes = [eye("left"), eye("right")];
    this.parts = {
      browLeft: maybe("brow-left"),
      browRight: maybe("brow-right"),
      mouth: part("mouth"),
      mouthClip: part("mouth-clip"),
      mouthLine: part("mouth-line"),
      mouthRim: maybe("mouth-rim"),
      tongue: maybe("tongue"),
      teeth: maybe("teeth"),
      glow: maybe("glow"),
      dimple: maybe("dimple"),
      blush: maybe("blush"),
      tear: maybe("tear"),
      zzz: maybe("zzz"),
    };
    const swings = (name: string): Swing[] =>
      [...svg.querySelectorAll<SVGElement>(`[data-part="${name}"]`)].map((el) => {
        const [x, y] = (el.getAttribute("data-pivot") ?? "0 0").split(/[ ,]+/).map(Number);
        return { el, pivot: [x, y], amp: Number(el.getAttribute("data-amp") ?? 1) };
      });
    this.heads = swings("head");
    this.ears = swings("ear");
    this.tails = swings("tail");
    const rest = preset("neutral", this.rig.rest).params;
    this.target = { ...rest };
    this.value = { ...rest };
    this.speed = Object.fromEntries(PARAMS.map((p) => [p, 0])) as Params;
    this.motion = motion;
    document.addEventListener("visibilitychange", this.onVisibility);
    this.schedule();
    this.draw(performance.now());
  }

  /** L'avatar sait montrer cette expression. */
  has(name: string): boolean {
    return hasMood(name);
  }

  /** Prend l'humeur `name` (une des 15 expressions) ; un changement fait battre la queue. */
  setMood(name: string) {
    if (!hasMood(name)) name = "neutral";
    const { params, gaze } = preset(name, this.rig.rest);
    Object.assign(this.target, params, this.overrides);
    this.imposedGaze = gaze;
    if (name !== this.mood && this.motion === "full") this.tailStart = performance.now();
    this.mood = name;
    this.wake();
  }

  /** Valeurs brutes par-dessus l'humeur, jusqu'aux suivantes (`{}` : plus aucune). */
  setValues(values: Partial<Params>) {
    this.overrides = values;
    Object.assign(this.target, preset(this.mood, this.rig.rest).params, values);
    this.wake();
  }

  /** Petit geste au repos : un battement de queue. */
  fidget() {
    if (this.motion !== "full") return;
    this.tailStart = performance.now();
    this.wake();
  }

  /** La bouche bouge comme s'il parlait. */
  setTalking(on: boolean) {
    if (on === this.talking) return;
    this.talking = on;
    this.wake();
  }

  /** Curseur en coordonnées de la page (négatives : inconnu) ; `follow` : réglage « Suivre la
   *  souris » ; `walkDir` : sens de la marche en mode gravité (0 : il ne marche pas). */
  look(x: number, y: number, follow: boolean, walkDir: number) {
    this.follow = follow;
    this.walkDir = walkDir;
    const m = x >= 0 && y >= 0 ? this.svg.getScreenCTM() : null;
    if (m) {
      const p = new DOMPoint(x, y).matrixTransform(m.inverse());
      const { left, right } = this.rig.eyes;
      let u = (p.x - (left[0] + right[0]) / 2) / GAZE_REACH;
      let v = (p.y - (left[1] + right[1]) / 2) / GAZE_REACH;
      // Bornée à une ellipse : dans un coin, l'œil n'est pas au bout des deux courses à la fois.
      const length = Math.hypot(u, v);
      if (length > 1) {
        u /= length;
        v /= length;
      }
      const prev = this.cursorAt;
      if (!prev || Math.abs(prev[0] - u) > 0.01 || Math.abs(prev[1] - v) > 0.01) {
        this.cursorAt = [u, v];
        this.cursorMoved = performance.now();
        // La souris arrêtée, les yeux se remettent à errer : la boucle, endormie d'ici là, doit
        // se réveiller pour les y mener.
        clearTimeout(this.timers.follow);
        this.timers.follow = window.setTimeout(() => this.wake(), FOLLOW_MS + 20);
      }
    }
    this.wake();
  }

  setMotion(motion: Motion) {
    if (motion === this.motion) return;
    this.motion = motion;
    if (motion !== "full") this.tailStart = -1;
    this.schedule();
    this.wake();
  }

  /** Le personnage s'en va (autre personnage choisi) : plus de minuteur ni d'écouteur. */
  destroy() {
    this.stop();
    document.removeEventListener("visibilitychange", this.onVisibility);
  }

  // --- Minuteurs du repos ---

  private stop() {
    clearTimeout(this.loop);
    this.loop = 0;
    for (const t of Object.values(this.timers)) clearTimeout(t);
  }

  /** Fenêtre cachée : plus rien ne tourne ; de nouveau visible, tout reprend. */
  private visibility() {
    if (document.hidden) return this.stop();
    this.schedule();
    this.wake();
  }

  /** (Re)programme les clignements, les tics d'oreille et les regards au hasard, selon `motion`. */
  private schedule() {
    for (const t of Object.values(this.timers)) clearTimeout(t);
    if (document.hidden) return;
    this.nextBlink();
    if (this.motion === "full") {
      if (this.ears.length) this.timers.twitch = window.setTimeout(() => this.twitch(), between(TWITCH_EVERY));
      this.timers.wander = window.setTimeout(() => this.wander(), between(WANDER_EVERY));
    }
  }

  private nextBlink(again = false) {
    const every = BLINK_EVERY[this.motion];
    if (!every) return;
    this.timers.blink = window.setTimeout(() => this.blink(), again ? BLINK_MS + 140 : between(every));
  }

  private blink() {
    const t = this.target;
    // Pas d'yeux à fermer : ils le sont déjà, ou ce sont des cœurs, des croix.
    if (t.open > 0.15 && t.heart < 0.5 && t.cross < 0.5) {
      this.blinkStart = performance.now();
      this.wake();
    }
    this.nextBlink(this.motion === "full" && Math.random() < DOUBLE_BLINK && this.blinkStart >= 0);
  }

  private twitch() {
    if (this.target.zzz < 0.5) {
      this.speed.ear += 140 * (Math.random() < 0.5 ? 1 : -0.6);
      this.wake();
    }
    this.timers.twitch = window.setTimeout(() => this.twitch(), between(TWITCH_EVERY));
  }

  private wander() {
    this.wanderAt = [(Math.random() * 2 - 1) * 0.8, (Math.random() * 2 - 1) * 0.5];
    this.wake();
    this.timers.wander = window.setTimeout(() => this.wander(), between(WANDER_EVERY));
  }

  // --- Boucle ---

  /** Relance la boucle si elle dort. */
  private wake() {
    if (this.loop || document.hidden) return;
    this.last = performance.now() - FRAME_MS;
    this.loop = window.setTimeout(this.step, 0);
  }

  private readonly step = () => {
    this.loop = 0;
    const now = performance.now();
    const dt = Math.min(0.05, (now - this.last) / 1000);
    this.last = now;
    const moving = this.advance(now, dt);
    this.draw(now);
    if (moving) this.loop = window.setTimeout(this.step, FRAME_MS);
  };

  /** Fait avancer l'état de `dt` secondes ; vrai s'il bouge encore (une image de plus). */
  private advance(now: number, dt: number): boolean {
    const [gx, gy] = this.gazeTarget(now);
    let moving = false;
    if (this.motion !== "full") {
      Object.assign(this.value, this.target);
      for (const p of PARAMS) this.speed[p] = 0;
      Object.assign(this.gaze, { x: gx, y: gy, vx: 0, vy: 0 });
    } else {
      for (const p of PARAMS) moving = this.spring(p, dt) || moving;
      const g = this.gaze;
      for (const [a, v, to] of [["x", "vx", gx], ["y", "vy", gy]] as const) {
        g[v] += ((to - g[a]) * GAZE_SPRING.k - g[v] * GAZE_SPRING.c) * dt;
        g[a] += g[v] * dt;
        if (Math.abs(to - g[a]) > SETTLED || Math.abs(g[v]) > 4 * SETTLED) moving = true;
        else Object.assign(g, { [a]: to, [v]: 0 });
      }
      if (this.tailStart >= 0 && now - this.tailStart >= TAIL_BURST_MS) this.tailStart = -1;
      moving ||= (this.tailStart >= 0 && this.tails.length > 0) || this.talking;
    }
    if (this.blinkStart >= 0 && now - this.blinkStart >= BLINK_MS) this.blinkStart = -1;
    return moving || this.blinkStart >= 0;
  }

  /** Un pas du ressort de `p` ; vrai s'il n'est pas encore arrivé. */
  private spring(p: Param, dt: number): boolean {
    const [min, max] = RANGES[p];
    const eps = (max - min) * SETTLED;
    this.speed[p] += ((this.target[p] - this.value[p]) * SPRING.k - this.speed[p] * SPRING.c) * dt;
    this.value[p] += this.speed[p] * dt;
    if (Math.abs(this.target[p] - this.value[p]) > eps || Math.abs(this.speed[p]) > 4 * eps) return true;
    this.value[p] = this.target[p];
    this.speed[p] = 0;
    return false;
  }

  /** Où il regarde, de -1 à 1 sur chaque axe : le regard de l'humeur, devant lui en marchant, vers
   *  le bas s'il dort, la souris si elle vient de bouger, sinon au hasard. */
  private gazeTarget(now: number): Point {
    if (this.imposedGaze) return this.imposedGaze;
    if (this.walkDir) return [this.walkDir * 0.8, 0.3];
    if (this.target.zzz > 0.5) return [0, 0.3];
    const full = this.motion === "full";
    if (this.follow && this.cursorAt && (!full || now - this.cursorMoved < FOLLOW_MS)) return this.cursorAt;
    return full ? this.wanderAt : [0, 0];
  }

  // --- Dessin ---

  private set(el: Element, attr: string, value: string) {
    let attrs = this.written.get(el);
    if (!attrs) this.written.set(el, (attrs = new Map()));
    if (attrs.get(attr) === value) return;
    attrs.set(attr, value);
    el.setAttribute(attr, value);
  }

  /** Opacité ; à zéro, l'élément est aussi caché : la détection des clics (`elementFromPoint`) ne
   *  doit pas le trouver. */
  private fade(el: Element | null, opacity: number) {
    if (!el) return;
    const o = clamp(opacity, 0, 1);
    this.set(el, "opacity", o.toFixed(2));
    this.set(el, "visibility", o < 0.01 ? "hidden" : "visible");
  }

  private draw(now: number) {
    const v = this.value;
    const blink = this.blinkStart >= 0 ? Math.abs(Math.cos((Math.min(1, (now - this.blinkStart) / BLINK_MS)) * Math.PI)) : 1;
    const open = clamp(v.open, 0, 1) * blink;
    const squint = clamp(v.squint, 0, 1);
    const wink = clamp(v.wink, 0, 1);
    const glyph = Math.max(v.heart, v.cross);
    this.drawEye(this.eyes[0], open, squint, glyph);
    this.drawEye(this.eyes[1], open * (1 - wink), Math.max(squint, wink * 0.5), glyph);
    for (const eye of this.eyes) {
      this.fade(eye.heart, v.heart);
      this.fade(eye.cross, v.cross);
    }

    if (this.parts.browLeft) this.set(this.parts.browLeft, "d", this.brow(-1, v));
    if (this.parts.browRight) this.set(this.parts.browRight, "d", this.brow(1, v));

    this.drawMouth(now, v);

    this.fade(this.parts.blush, v.blush);
    this.fade(this.parts.tear, v.tear);
    this.fade(this.parts.zzz, v.zzz);

    for (const ear of this.ears) this.set(ear.el, "transform", `rotate(${f(v.ear)} ${ear.pivot[0]} ${ear.pivot[1]})`);
    for (const head of this.heads) this.set(head.el, "transform", `rotate(${f(v.tilt + this.gaze.x * 3)} ${head.pivot[0]} ${head.pivot[1]})`);
    this.tails.forEach((tail, i) => {
      let wag = 0;
      if (this.tailStart >= 0) {
        // Plusieurs parties qui s'agitent : chacune un peu en retard sur la précédente.
        const t = now - this.tailStart - i * 180;
        const u = clamp(t / TAIL_BURST_MS, 0, 1);
        wag = Math.sin(Math.PI * u) * v.tailAmp * tail.amp * Math.sin((Math.max(0, t) / 1000) * v.tailSpeed);
      }
      this.set(tail.el, "transform", `rotate(${f(wag)} ${tail.pivot[0]} ${tail.pivot[1]})`);
    });
  }

  /** Un œil : pas de paupière dessinée, l'œil est découpé par l'ouverture entre deux courbes (la
   *  peau ou l'orbite sert de paupière) ; un trait marque le bord d'une paupière qui descend. Une
   *  pilule bouge en entier vers ce qu'il regarde, sa pupille un peu plus (le relief) ; un iris
   *  bouge seul dans le blanc. */
  private drawEye(eye: Eye, open: number, squint: number, glyph: number) {
    const { w, h, style, tilt } = this.rig.eyes;
    const v = this.value;
    const s = h / 236;
    const k = w / 140;
    const [cx, cy] = eye.center;
    const { x: gx, y: gy } = this.gaze;
    const pill = style === "pill";
    // Sourcils levés : les yeux s'agrandissent un peu (beaucoup sans sourcils, pour la surprise).
    const grow = 1 + (clamp(v.browUp, 0, 60) / 48) * (this.rig.brow ? 0.03 : 0.12);
    const [mx, my] = pill ? [gx * 0.3 * w, gy * (gy < 0 ? 0.14 : 0.11) * h] : [0, 0];
    this.set(eye.look, "transform", `translate(${f(cx + mx)} ${f(cy + my)}) scale(${grow.toFixed(3)}) translate(${-cx} ${-cy})`);
    const [ix, iy] = pill ? [gx * 0.1 * w, gy * 0.06 * h] : [gx * 30 * k, gy * (gy < 0 ? 44 : 34) * s];
    this.set(eye.iris, "transform", `translate(${f(ix)} ${f(iy)})`);
    if (eye.pupil) {
      this.set(eye.pupil, "rx", f(eye.pupilSize[0] * v.pupil));
      this.set(eye.pupil, "ry", f(eye.pupilSize[1] * v.pupil));
    }

    const x0 = cx - w / 2;
    const xl = x0 - 15 * k;
    const xr = x0 + w + 15 * k;
    // Paupière du bas, en arc (yeux rieurs), puis celle du haut, qui ne la croise pas ; penchée
    // vers le nez (colère) ou vers l'extérieur (tristesse).
    const yb = cy + h / 2 + 24 * s - squint * 230 * s;
    // Une pilule pleine se plisse en arc bien rond, comme le « ^ » des yeux rieurs dessinés.
    const arch = (44 + (pill ? squint * 60 : 0)) * s;
    const yt = cy - h / 2 - 18 * s + (1 - open) * 252 * s;
    const lean = clamp(v.browTilt, -1, 1) * tilt * 58 * s * Math.min(1, open * 1.6);
    const outer = yt + lean;
    const inner = yt - lean;
    const [yl, yr] = eye.side < 0 ? [outer, inner] : [inner, outer];
    const floor = yb - 34 * s;
    const ytl = Math.min(yl, floor);
    const ytr = Math.min(yr, floor);
    const yc = Math.min((ytl + ytr) / 2 + 20 * s, floor + 20 * s);
    const top = `Q${cx} ${f(yc)} ${f(xr)} ${f(ytr)}`;
    const bottom = `Q${cx} ${f(yb - arch)} ${f(xl)} ${f(yb)}`;
    this.set(eye.lids, "d", `M${f(xl)} ${f(ytl)} ${top} L${f(xr)} ${f(yb)} ${bottom} Z`);
    this.set(eye.ball, "visibility", open < 0.04 && squint < 0.9 ? "hidden" : "visible");
    if (pill) {
      // Le bord des paupières, à la largeur de l'œil : seulement l'œil presque fermé (le trait du
      // clignement), ou plissé (l'arc des yeux rieurs).
      this.set(eye.lidTop, "d", slice([xl, ytl], [cx, yc], [xr, ytr], 0.1, 0.9));
      this.fade(eye.lidTop, (0.45 - open) * 4);
      this.set(eye.lidBottom, "d", slice([xl, yb], [cx, yb - arch], [xr, yb], 0.14, 0.86));
      this.fade(eye.lidBottom, (squint - 0.2) * 3);
    } else {
      this.set(eye.lidTop, "d", `M${f(xl)} ${f(ytl)} ${top}`);
      this.fade(eye.lidTop, (1 - open) * 5 + Math.abs(lean) / (20 * s));
      this.set(eye.lidBottom, "d", `M${f(xl)} ${f(yb)} Q${cx} ${f(yb - 44 * s)} ${f(xr)} ${f(yb)}`);
      this.fade(eye.lidBottom, squint * 5);
    }
    if (eye.lashes) this.set(eye.lashes, "d", this.lashes(eye, xl, xr, ytl, yc, ytr, squint));
    this.fade(eye.body, 1 - glyph);
  }

  /** Trois cils sur le haut de l'œil, côté extérieur : sur l'arrondi de la pilule, ou sur le bord
   *  de la paupière qui descend. */
  private lashes(eye: Eye, xl: number, xr: number, yl: number, yc: number, yr: number, squint: number): string {
    const { w, h } = this.rig.eyes;
    const [cx, cy] = eye.center;
    const r = w / 2;
    const oy = cy - h / 2 + r;
    let d = "";
    for (const a of [25, 50, 75]) {
      const t = (a * Math.PI) / 180;
      const ux = eye.side * Math.cos(t);
      const uy = -Math.sin(t);
      const x = cx + ux * r * 0.95;
      // Hauteur du bord de la paupière au-dessus de ce point (x linéaire en t : pivots symétriques).
      const lid = quad(yl, yc, yr, (x - xl) / (xr - xl));
      const y = Math.max(oy + uy * r * 0.95, Math.min(lid, cy + h / 2 + 24 - squint * 200));
      const len = r * 0.55;
      const x2 = x + ux * len;
      const y2 = y + uy * len * 0.8;
      d += `M${f(x)} ${f(y)} Q${f((x + x2) / 2 + eye.side * r * 0.08)} ${f((y + y2) / 2 - r * 0.1)} ${f(x2)} ${f(y2)}`;
    }
    return d;
  }

  /** Sourcil gauche (`side` -1) ou droit (1) ; seul le droit monte avec `browAsym`. */
  private brow(side: -1 | 1, v: Params): string {
    const { left, right } = this.rig.eyes;
    const axis = (left[0] + right[0]) / 2;
    const b = this.rig.brow!;
    const outer = axis + side * b.outer;
    const inner = axis + side * b.inner;
    const base = b.y - v.browUp - (side === 1 ? v.browAsym : 0);
    const yi = base - v.browTilt * 36;
    const yo = base + v.browTilt * 12;
    return `M${outer} ${f(yo)} Q${(outer + inner) / 2} ${f(Math.min(yi, yo) - 24)} ${inner} ${f(yi)}`;
  }

  /** La bouche : son trou (`mouth`, qui découpe aussi la langue, les dents et la lueur), son
   *  contour, et ce qui va avec son style. */
  private drawMouth(now: number, v: Params) {
    const m = this.rig.mouth;
    // La parole : la bouche s'ouvre selon un bruit irrégulier.
    const t = now / 1000;
    const talk = this.talking && this.motion === "full" ? Math.max(0, 0.18 + 0.32 * Math.sin(t * 17) * Math.sin(t * 5.3 + 1) + 0.14 * Math.sin(t * 29)) : 0;
    const opening = clamp(v.mouth, 0, 1) + talk;
    const gap = m.min + opening * m.open;
    // Les mouvements du dessin de référence (une bouche de 150 de large), à l'échelle de celle-ci.
    const scale = (m.right[0] - m.left[0]) / 150;
    const axis = (m.left[0] + m.right[0]) / 2;
    // Grande ouverte, la bouche s'élargit un peu (le museau surtout, étroit au repos).
    const spread = gap * (m.style === "muzzle" ? 0.45 : 0.1);
    const lx = m.left[0] - spread;
    const rx = m.right[0] + spread;
    const ly = m.left[1] + (-v.smile * 18 + v.smirk * 8) * scale;
    const ry = m.right[1] + (-v.smile * 22 - v.smirk * 26) * scale;
    const p = this.parts;

    if (m.style === "muzzle") {
      // Un « w » : deux arcs des coins jusqu'au milieu, sous le trait qui descend de la truffe.
      const cy = m.mid - v.smile * 4 * scale;
      const dip = (26 + v.smile * 40) * scale;
      const c1: Point = [(lx + axis) / 2, (ly + cy) / 2 + dip];
      const c2: Point = [(rx + axis) / 2, (ry + cy) / 2 + dip];
      const w = `M${lx} ${f(ly)} Q${f(c1[0])} ${f(c1[1])} ${axis} ${f(cy)} Q${f(c2[0])} ${f(c2[1])} ${rx} ${f(ry)}`;
      const low = Math.max(c1[1], c2[1]) + 4 + gap * 1.5;
      const shape = `${w} Q${axis} ${f(low)} ${lx} ${f(ly)} Z`;
      const nose = m.nose ? `M${axis} ${m.nose[1]} L${axis} ${f(cy)}` : "";
      this.set(p.mouth, "d", shape);
      this.set(p.mouthClip, "d", shape);
      this.fade(p.mouth, gap / 12);
      this.set(p.mouthLine, "d", `${nose}${w}${gap > 1 ? `M${rx} ${f(ry)} Q${axis} ${f(low)} ${lx} ${f(ly)}` : ""}`);
      this.inside(axis, (quad(ly, low, ry, 0.5) + cy) / 2, quad(ly, low, ry, 0.5), lx, rx, gap, opening, (x) => quad(ly, low, ry, (x - lx) / (rx - lx)), () => cy);
      return;
    }

    // Grande ouverte, la lèvre du haut s'aplatit : un « D » qui rit plutôt qu'un croissant.
    const upper = m.mid + (v.smile * 46 - v.smirk * 6) * scale * (1 - 0.55 * clamp(opening, 0, 1));
    const lower = upper + gap;
    const shape = `M${lx} ${f(ly)} Q${axis} ${f(upper)} ${rx} ${f(ry)} Q${axis} ${f(lower)} ${lx} ${f(ly)} Z`;
    this.set(p.mouth, "d", shape);
    this.set(p.mouthClip, "d", shape);
    if (p.mouthRim) this.set(p.mouthRim, "d", shape);
    this.set(p.mouthLine, "d", shape);
    const yUp = (x: number) => quad(ly, upper, ry, (x - lx) / (rx - lx));
    const yLow = (x: number) => quad(ly, lower, ry, (x - lx) / (rx - lx));
    this.inside(axis, yUp(axis), yLow(axis), lx, rx, gap, opening, yLow, yUp);
    if (p.dimple) {
      this.set(p.dimple, "d", `M${rx - 8} ${f(ry - 14)} Q${rx + 14} ${f(ry - 4)} ${rx + 14} ${f(ry + 18)}`);
      this.fade(p.dimple, v.smile * 1.5 + v.smirk);
    }
  }

  /** Ce qu'on voit dans la bouche ouverte, et les dents : `top` et `bottom` donnent, pour un x,
   *  la hauteur du haut et du bas de l'ouverture. */
  private inside(axis: number, top: number, bottom: number, lx: number, rx: number, gap: number, opening: number, yLow: (x: number) => number, yUp: (x: number) => number) {
    const p = this.parts;
    const m = this.rig.mouth;
    const half = (rx - lx) / 2;
    if (p.tongue) {
      this.set(p.tongue, "cx", f(axis + half * 0.12));
      this.set(p.tongue, "cy", f(bottom - 4));
      this.set(p.tongue, "rx", f(half * 0.42));
      this.set(p.tongue, "ry", f(Math.max(4, gap * 0.32)));
    }
    if (p.glow) {
      this.set(p.glow, "cx", f(axis));
      this.set(p.glow, "cy", f((top + bottom) / 2 + gap * 0.15));
      this.set(p.glow, "rx", f(half * 0.72));
      this.set(p.glow, "ry", f(Math.max(4, gap * 0.3)));
      this.fade(p.glow, 0.25 + opening * 0.8);
    }
    if (!p.teeth) return;
    let d = "";
    if (m.teeth === "stitch") {
      // Des dents au trait, en travers de la bouche : une mâchoire qui claque quand il parle.
      for (const u of [-0.66, -0.33, 0, 0.33, 0.66]) {
        const x = axis + u * half;
        d += `M${f(x)} ${f(yUp(x) - 6)} L${f(x)} ${f(yLow(x) + 40)}`;
      }
    } else if (m.teeth === "carved") {
      // Deux dents qui pendent du haut, une qui monte du bas, comme sculptées.
      const tooth = (x: number, y0: number, y1: number, tw: number) => `M${f(x - tw / 2)} ${f(y0)} H${f(x + tw / 2)} V${f(y1)} H${f(x - tw / 2)} Z`;
      for (const u of [-0.47, 0.47]) {
        const x = axis + u * half;
        d += tooth(x, yUp(x) - 20, yUp(x) + 40, 42);
      }
      d += tooth(axis, yLow(axis) - 44, yLow(axis) + 20, 40);
    } else if (m.teeth === "fangs") {
      for (const u of [-0.42, 0.42]) {
        const x = axis + u * half;
        const y = yUp(x);
        d += `M${f(x - 13)} ${f(y - 8)} L${f(x + 13)} ${f(y - 8)} L${f(x)} ${f(y + 30)} Z`;
      }
    } else if (m.teeth === "snaggle") {
      // Une seule dent, de travers, qui dépasse de la lèvre (le zombie).
      const x = axis + 0.3 * half;
      const y = yUp(x);
      d = `M${f(x - 13)} ${f(y - 4)} L${f(x + 12)} ${f(y - 1)} L${f(x + 9)} ${f(y + 30)} L${f(x - 11)} ${f(y + 27)} Z`;
    } else if (m.teeth === "incisors") {
      // Les deux grandes incisives, qui dépassent même bouche fermée.
      const y = yUp(axis);
      d = `M${axis - 34} ${f(y - 6)} H${axis - 3} V${f(y + 46)} Q${axis - 18} ${f(y + 52)} ${axis - 34} ${f(y + 46)} Z`;
      d += `M${axis + 3} ${f(y - 6)} H${axis + 34} V${f(y + 46)} Q${axis + 18} ${f(y + 52)} ${axis + 3} ${f(y + 46)} Z`;
    }
    this.set(p.teeth, "d", d);
  }
}
