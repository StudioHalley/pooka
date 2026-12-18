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
  eyes: { left: Point; right: Point; w: number; h: number };
  brow: { y: number; outer: number; inner: number };
  mouth: { left: Point; right: Point; mid: number; open: number };
  pivots: { head: Point; ear: Point; tail: Point };
};

type Eye = {
  center: Point;
  /** Tout l'œil dessiné (blanc, iris, bords des paupières) : il s'efface devant un cœur ou une croix. */
  body: SVGGElement;
  ball: SVGGElement;
  iris: SVGGElement;
  pupil: SVGEllipseElement;
  pupilSize: Point;
  lids: SVGPathElement;
  lidTop: SVGPathElement;
  lidBottom: SVGPathElement;
  heart: SVGGElement;
  cross: SVGGElement;
};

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

export class Puppet {
  private readonly svg: SVGSVGElement;
  private readonly rig: RigData;
  private readonly eyes: [Eye, Eye];
  private readonly parts: Record<"browLeft" | "browRight" | "mouth" | "dimple" | "blush" | "tear" | "zzz" | "head" | "ear" | "tail", SVGElement>;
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
  private readonly timers = { blink: 0, twitch: 0, wander: 0 };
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
    const eye = (side: "left" | "right"): Eye => {
      const g = need<SVGGElement>(`[id$="eye-${side}"]`);
      const pupil = part<SVGEllipseElement>("pupil", g);
      return {
        center: this.rig.eyes[side],
        body: need<SVGGElement>(":scope > g[clip-path]", g),
        ball: part("ball", g),
        iris: part("iris", g),
        pupil,
        pupilSize: [pupil.rx.baseVal.value, pupil.ry.baseVal.value],
        lids: part(`lids-${side}`),
        lidTop: part("lid-top", g),
        lidBottom: part("lid-bottom", g),
        heart: part("heart", g),
        cross: part("cross", g),
      };
    };
    this.eyes = [eye("left"), eye("right")];
    this.parts = {
      browLeft: part("brow-left"),
      browRight: part("brow-right"),
      mouth: part("mouth"),
      dimple: part("dimple"),
      blush: part("blush"),
      tear: part("tear"),
      zzz: part("zzz"),
      head: part("head"),
      ear: part("ear"),
      tail: part("tail"),
    };
    const rest = preset("neutral").params;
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
    const { params, gaze } = preset(name);
    Object.assign(this.target, params, this.overrides);
    this.imposedGaze = gaze;
    if (name !== this.mood && this.motion === "full") this.tailStart = performance.now();
    this.mood = name;
    this.wake();
  }

  /** Valeurs brutes par-dessus l'humeur, jusqu'aux suivantes (`{}` : plus aucune). */
  setValues(values: Partial<Params>) {
    this.overrides = values;
    Object.assign(this.target, preset(this.mood).params, values);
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
      this.timers.twitch = window.setTimeout(() => this.twitch(), between(TWITCH_EVERY));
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
      moving ||= this.tailStart >= 0 || this.talking;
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
  private fade(el: Element, opacity: number) {
    const o = clamp(opacity, 0, 1);
    this.set(el, "opacity", o.toFixed(2));
    this.set(el, "visibility", o < 0.01 ? "hidden" : "visible");
  }

  private draw(now: number) {
    const v = this.value;
    const { w, h } = this.rig.eyes;
    const s = h / 236;
    const k = w / 140;
    const blink = this.blinkStart >= 0 ? Math.abs(Math.cos((Math.min(1, (now - this.blinkStart) / BLINK_MS)) * Math.PI)) : 1;
    const open = clamp(v.open, 0, 1) * blink;
    const squint = clamp(v.squint, 0, 1);
    const wink = clamp(v.wink, 0, 1);
    const dx = this.gaze.x * 30 * k;
    const dy = this.gaze.y * (this.gaze.y < 0 ? 44 : 34) * s;
    const glyph = Math.max(v.heart, v.cross);
    this.drawEye(this.eyes[0], open, squint, dx, dy, v.pupil, glyph);
    this.drawEye(this.eyes[1], open * (1 - wink), Math.max(squint, wink * 0.5), dx, dy, v.pupil, glyph);
    for (const eye of this.eyes) {
      this.fade(eye.heart, v.heart);
      this.fade(eye.cross, v.cross);
    }

    this.set(this.parts.browLeft, "d", this.brow(1, v));
    this.set(this.parts.browRight, "d", this.brow(-1, v));

    // La parole : la bouche s'ouvre selon un bruit irrégulier.
    const t = now / 1000;
    const talk = this.talking && this.motion === "full" ? Math.max(0, 0.18 + 0.32 * Math.sin(t * 17) * Math.sin(t * 5.3 + 1) + 0.14 * Math.sin(t * 29)) : 0;
    const m = this.rig.mouth;
    const axis = (this.rig.eyes.left[0] + this.rig.eyes.right[0]) / 2;
    const [lx, ly] = [m.left[0], m.left[1] - v.smile * 18 + v.smirk * 8];
    const [rx, ry] = [m.right[0], m.right[1] - v.smile * 22 - v.smirk * 26];
    const upper = m.mid + v.smile * 46 - v.smirk * 6;
    const lower = upper + (clamp(v.mouth, 0, 1) + talk) * m.open;
    this.set(this.parts.mouth, "d", `M${lx} ${f(ly)} Q${axis} ${f(upper)} ${rx} ${f(ry)} Q${axis} ${f(lower)} ${lx} ${f(ly)} Z`);
    this.set(this.parts.dimple, "d", `M${rx - 8} ${f(ry - 14)} Q${rx + 14} ${f(ry - 4)} ${rx + 14} ${f(ry + 18)}`);
    this.fade(this.parts.dimple, v.smile * 1.5 + v.smirk);

    this.fade(this.parts.blush, v.blush);
    this.fade(this.parts.tear, v.tear);
    this.fade(this.parts.zzz, v.zzz);

    const { head, ear, tail } = this.rig.pivots;
    this.set(this.parts.ear, "transform", `rotate(${f(v.ear)} ${ear[0]} ${ear[1]})`);
    this.set(this.parts.head, "transform", `rotate(${f(v.tilt + this.gaze.x * 3)} ${head[0]} ${head[1]})`);
    let wag = 0;
    if (this.tailStart >= 0) {
      const u = Math.min(1, (now - this.tailStart) / TAIL_BURST_MS);
      wag = Math.sin(Math.PI * u) * v.tailAmp * Math.sin(((now - this.tailStart) / 1000) * v.tailSpeed);
    }
    this.set(this.parts.tail, "transform", `rotate(${f(wag)} ${tail[0]} ${tail[1]})`);
  }

  /** Un œil : pas de paupière dessinée, l'œil est découpé par l'ouverture entre deux courbes (la
   *  peau de la tête sert de paupière) ; un trait marque le bord d'une paupière qui descend. */
  private drawEye(eye: Eye, open: number, squint: number, dx: number, dy: number, pupil: number, glyph: number) {
    const { w, h } = this.rig.eyes;
    const s = h / 236;
    const k = w / 140;
    const [cx, cy] = eye.center;
    const x0 = cx - w / 2;
    const xl = x0 - 15 * k;
    const xr = x0 + w + 15 * k;
    // Paupière du bas, en arc (yeux rieurs), puis celle du haut, qui ne la croise pas.
    const yb = cy + h / 2 + 24 * s - squint * 230 * s;
    const yt = Math.min(cy - h / 2 - 18 * s + (1 - open) * 252 * s, yb - 34 * s);
    const top = `Q${cx} ${f(yt + 20 * s)} ${f(xr)} ${f(yt)}`;
    const bottom = `Q${cx} ${f(yb - 44 * s)} ${f(xl)} ${f(yb)}`;
    this.set(eye.lids, "d", `M${f(xl)} ${f(yt)} ${top} L${f(xr)} ${f(yb)} ${bottom} Z`);
    this.set(eye.iris, "transform", `translate(${f(dx)} ${f(dy)})`);
    this.set(eye.pupil, "rx", f(eye.pupilSize[0] * pupil));
    this.set(eye.pupil, "ry", f(eye.pupilSize[1] * pupil));
    this.set(eye.ball, "visibility", open < 0.04 && squint < 0.9 ? "hidden" : "visible");
    this.set(eye.lidTop, "d", `M${f(xl)} ${f(yt)} ${top}`);
    this.fade(eye.lidTop, (1 - open) * 5);
    this.set(eye.lidBottom, "d", `M${f(xl)} ${f(yb)} Q${cx} ${f(yb - 44 * s)} ${f(xr)} ${f(yb)}`);
    this.fade(eye.lidBottom, squint * 5);
    this.fade(eye.body, 1 - glyph);
  }

  /** Sourcil gauche (`side` 1) ou droit (-1) ; seul le droit monte avec `browAsym`. */
  private brow(side: 1 | -1, v: Params): string {
    const { left, right } = this.rig.eyes;
    const axis = (left[0] + right[0]) / 2;
    const b = this.rig.brow;
    const outer = axis - side * b.outer;
    const inner = axis - side * b.inner;
    const base = b.y - v.browUp - (side === -1 ? v.browAsym : 0);
    const yi = base - v.browTilt * 36;
    const yo = base + v.browTilt * 12;
    return `M${outer} ${f(yo)} Q${(outer + inner) / 2} ${f(Math.min(yi, yo) - 24)} ${inner} ${f(yi)}`;
  }
}
