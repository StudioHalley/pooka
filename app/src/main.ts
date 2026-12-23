// Avatar Pooka dans la webview : variantes SVG empilées, animation, regard, bulle et carte.
// Le cœur Rust fournit l'avatar du profil, la position du curseur et les commandes du menu.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { buildField, Field, FieldValue } from "./field";
import { refreshScreen, placePopup } from "./layout";
import { renderChecklist, type Step } from "./cardview";
import { cardCommand, Display, initLive, LiveCard, Placement, pluginGone, releaseHeld, repositionLive, setCursor, sliding, updateLive } from "./live";
import { hasOwn, initI18n, t } from "./i18n";
import { closeMenu, initMenu, menuOpen, openMenu } from "./menu";
import { initResize, repositionResize, resizing, startResize, stopResize } from "./resize";
import { Motion, Puppet } from "./puppet/puppet";
import { fromProtocol } from "./puppet/moods";

/** `rig` : la version paramétrique du personnage (Pooka), animée par puppet/ ; sinon (ou si elle ne
 *  se monte pas), les variantes figées de `faces`. */
type Avatar = { profile: string; faces: Record<string, string>; rig: string | null; follow: boolean; size: number };
/** Carte : des boutons (`actions`), ou un champ à remplir (carte de saisie) validé par `submit`. */
type Card = { title: string; body: string; checklist?: Step[] | null; actions: string[]; field?: Field | null; submit?: string | null };
/** Commande de la ligne de commande (`Command` côté Rust). */
type Command =
  | { kind: "say"; text: string; emotion: string | null }
  | { kind: "emote"; emotion: string; seconds: number }
  | {
      kind: "ask";
      title: string;
      body: string;
      choices: string[];
      seconds: number;
      emotion: string | null;
      reply: string | null;
      input: Field | null;
      submit: string | null;
      focus: boolean;
    }
  | {
      kind: "card";
      /** Carte vivante quand `id` est donné : un appel suivant avec le même `id` la met à jour. */
      id: string | null;
      /** `null` : champ absent, gardé tel quel (titre, texte, étapes, boutons). */
      title: string | null;
      body: string | null;
      choices: string[] | null;
      checklist: { text: string; done?: boolean }[] | null;
      remove: boolean;
      /** Une carte que l'utilisateur a fermée le reste, sauf avec de nouveaux boutons. */
      update: boolean;
      /** Fichier où écrire le bouton cliqué, ou rien à la fermeture sans choix (`card_result`). */
      reply: string | null;
      seconds: number;
      emotion: string | null;
    }
  | { kind: "progress"; id: string; title: string; text: string | null; value: number | null; state: "running" | "done" | "error" }
  | {
      kind: "mood";
      mood: string | null;
      talking: boolean | null;
      /** Valeurs brutes, noms du protocole (`brow_up`). */
      values: Record<string, number>;
      seconds: number;
      /** Plugin qui l'a envoyée (`null` : ligne de commande). */
      from: string | null;
    };
/** Carte de saisie d'un plugin (`InputCard` côté Rust) ; sa réponse lui revient par `plugin_input`. */
type InputCard = {
  id: string;
  title: string;
  body: string;
  /** Absent : des boutons (`choices`), dont le libellé est la réponse. */
  field: Field | null;
  choices: string[];
  submit: string | null;
  focus: boolean;
  seconds: number;
  emotion: string | null;
};

const SVG_NS = "http://www.w3.org/2000/svg";
/** Expressions possibles quand on double-clique sur l'avatar. */
const REACTIONS = ["happy", "joy", "surprised", "wink", "love"];
/** Durée d'une expression choisie dans le menu, avant le retour à l'animation automatique. */
const MENU_EMOTE_MS = 10_000;
/** Un personnage ou une expression choisi dans le menu garde son aperçu jusqu'à son arrivée, au plus ce délai. */
const CHOSEN_MS = 2000;
/** Longueur gardée de chaque format texte d'un dépôt (on peut glisser une page HTML entière). */
const DROP_TEXT_MAX = 20_000;
/** Taille maximale, à eux tous, des fichiers sans chemin d'un dépôt dont la page envoie le contenu. */
const DROP_CONTENT_MAX = 50 * 1024 * 1024;
/** WebView2 : message à l'hôte, avec ou sans objets joints (les fichiers, dont il donne le chemin). */
type HostWebview = {
  postMessage(message: string): void;
  postMessageWithAdditionalObjects?: (message: string, objects: FileList) => void;
};
/** Fichier d'un dépôt, tel que la page le décrit au cœur ; `content` : base64, s'il n'a pas de chemin. */
type DropFile = { name: string; bytes: number; mime: string | null; content?: string; path?: string };

const avatarEl = document.getElementById("avatar")!;
/** Enveloppe du repos (respiration, flottement : `idle`), autour de `pose`. */
const rig = document.getElementById("rig")!;
/** Enveloppe des variantes, dans `rig` : elle porte les mouvements de l'expression et le saut
 *  (style.css). */
const pose = document.getElementById("pose")!;
const bubble = document.getElementById("bubble")!;
const card = document.getElementById("card")!;

const faces = new Map<string, HTMLElement>();
/** Personnage paramétrique affiché, à la place des variantes figées (`faces` reste alors vide). */
let puppet: Puppet | null = null;
let current = "neutral";
/** Personnage affiché (profil de config.yaml). */
let profile = "";
/** Expression demandée (menu, `emote`, `say -e`…) ; `null` : animation automatique. */
let manual: string | null = null;
/** Humeur de fond (commande `mood`), sous `manual` : l'avatar y revient après une expression
 *  passagère. `values` et `talking` n'agissent que sur le personnage paramétrique. */
const held = {
  mood: null as string | null,
  values: {} as Record<string, number>,
  talking: false,
  /** Plugin qui l'a demandée : elle part avec lui. */
  from: null as string | null,
  timer: 0,
};
/** Expression qui a le focus dans le menu « Expression » : son aperçu passe avant tout. */
let previewFace: string | null = null;
/** Autre personnage qui a le focus dans le menu « Personnage », montré à la place de l'actuel. */
let previewEl: HTMLElement | null = null;
let previewToken = 0;
let previewTimer = 0;
/** Variante au repos des personnages déjà vus en aperçu, le temps d'une ouverture du menu. */
const previews = new Map<string, string>();
/** Des fichiers glissés passent au-dessus de l'avatar : il est surpris. */
let dropFace: string | null = null;
let follow = true;
/** Plus grand côté de l'avatar, en pixels CSS (config.yaml, ou menu « Redimensionner »). */
let size = 0;
/** Groupes ajoutés dans les yeux de la variante au repos, qu'on décale vers le curseur. */
let eyes: SVGGElement[] = [];
/** Centre des yeux, en fraction du cadre de l'avatar (qui change de taille et de place). */
let eyesAt = { x: 0.5, y: 0.5 };
/** Déplacement maximal des yeux, en unités du SVG. */
let eyesRange = { x: 0, y: 0 };
let cursor = { x: -1, y: -1 };
let ignoring: boolean | null = null;
let nextAt = performance.now() + 2000;
let bubbleTimer = 0;
let emoteTimer = 0;
/** Mode gravité (réglage `gravity`, mené par le cœur : gravity.rs) ; sens de sa marche, 0 s'il ne
 *  marche pas. */
let gravityOn = false;
let walkDir = 0;
/** Ce que le cœur sait de la retenue (`gravity_hold`). */
let holding: boolean | null = null;

const rand = (n: number) => Math.floor(Math.random() * n);

/** Une phrase au hasard (double-clic, « Dire quelque chose ») : `phrase-1`, `phrase-2`… de la
 *  langue, jusqu'au premier numéro absent ; celles de la langue de repli si elle n'en a pas. */
function phrase(): string {
  const count = (has: (id: string) => boolean) => {
    let n = 0;
    while (has(`phrase-${n + 1}`)) n++;
    return n;
  };
  const n = count(hasOwn) || count((id) => t(id) !== id);
  return n ? t(`phrase-${1 + rand(n)}`) : "…";
}

/** Préfixe les id d'une variante : elles cohabitent dans la même page. */
function prefixIds(svg: string, p: string): string {
  return svg
    .replace(/\bid="([^"]+)"/g, `id="${p}-$1"`)
    .replace(/url\(#([^)]+)\)/g, `url(#${p}-$1)`)
    .replace(/href="#([^"]+)"/g, `href="#${p}-$1"`);
}

/** Réglage `animations` de config.yaml : coupé, plus rien ne bouge dans le personnage (`.still`). */
let animate = true;
/** Réglage du système « réduire les animations » (sous Windows : « Afficher les animations »
 *  décoché) : plus de mouvement au repos, le personnage paramétrique cligne encore, rarement. */
const reducedMotion = matchMedia("(prefers-reduced-motion: reduce)");
function setAnimations(on: boolean) {
  animate = on;
  applyMotion();
}
reducedMotion.addEventListener("change", applyMotion);

/** Ce que le personnage s'autorise, d'après les deux réglages. */
function motion(): Motion {
  return !animate ? "still" : reducedMotion.matches ? "reduced" : "full";
}
function applyMotion() {
  const still = motion() !== "full";
  document.documentElement.classList.toggle("still", still);
  if (still) rig.style.translate = rig.style.scale = rig.style.rotate = "";
  puppet?.setMotion(motion());
}

/** Le personnage sait montrer cette expression. */
function hasFace(name: string): boolean {
  return puppet ? puppet.has(name) : faces.has(name);
}

/** Cadence du repos. Chaque image de la fenêtre transparente coûte cher : à 60 images/s (une
 *  animation CSS, même en `steps()`), environ 25 % d'un cœur sous WebView2 ; à 5 par seconde,
 *  presque rien. Les pas, d'un pixel au plus, ne se voient pas. */
const IDLE_MS = 200;
/** Périodes de la respiration et du flottement, en secondes : différentes, pour que le mouvement
 *  ne se répète pas à l'identique. */
const BREATH_S = 4.2;
const FLOAT_S = 6.4;

/** Écart entre deux petits gestes des parties animées (`fidget`) : au hasard, entre ces deux valeurs. */
const FIDGET_MS = [9000, 24000];
let fidgetAt = performance.now() + FIDGET_MS[0];
/** Durée du plus long petit geste (style.css, `#avatar.fidget`). */
const FIDGET_LONG_MS = 2000;

/** Petit geste des parties animées du personnage (queue…, classes `anim-*` de son SVG) : de temps
 *  en temps, au repos seulement, jamais en continu (chaque image de la fenêtre transparente coûte
 *  cher en processeur). Sans partie
 *  animée, la classe ne fait rien. */
let fidgetTimer = 0;
function fidget() {
  avatarEl.classList.remove("fidget");
  void avatarEl.offsetWidth;
  avatarEl.classList.add("fidget");
  // Retirée une fois le geste fini : une expression qui anime la même partie repart de zéro.
  clearTimeout(fidgetTimer);
  fidgetTimer = window.setTimeout(() => avatarEl.classList.remove("fidget"), FIDGET_LONG_MS);
}

/** Repos : il respire (un peu plus haut, un peu moins large) et flotte (1,2 % de sa taille) ; de
 *  temps en temps, un petit geste. */
function idle() {
  if (motion() !== "full") return;
  const now = performance.now();
  if (now >= fidgetAt) {
    fidgetAt = now + FIDGET_MS[0] + rand(FIDGET_MS[1] - FIDGET_MS[0]);
    if (imposed() === null) {
      fidget();
      puppet?.fidget();
    }
  }
  const t = performance.now() / 1000;
  const wave = (period: number) => (1 - Math.cos((2 * Math.PI * t) / period)) / 2;
  const b = wave(BREATH_S);
  rig.style.scale = `${(1 - 0.006 * b).toFixed(4)} ${(1 + 0.014 * b).toFixed(4)}`;
  rig.style.translate = `0 ${(-1.2 * wave(FLOAT_S)).toFixed(3)}%`;
  // En marche : il se dandine d'un pied sur l'autre, un pas à chaque appel.
  waddle = walkDir ? -waddle || 1 : 0;
  rig.style.rotate = waddle ? `${(WADDLE_DEG * waddle).toFixed(1)}deg` : "";
}

/** Dandinement de la marche (mode gravité) : penché d'un côté (1), de l'autre (-1), ou droit (0). */
let waddle = 0;
const WADDLE_DEG = 4;

function setSize(px: number) {
  size = px;
  avatarEl.style.setProperty("--size", `${px}px`);
  document.body.style.setProperty("--size", `${px}px`);
}

function mount(av: Avatar) {
  // Taille déjà bornée par Rust, qui ajuste la fenêtre pour qu'elle ait de la place autour.
  setSize(av.size);
  follow = av.follow;
  profile = av.profile;
  if (av.rig) mountPuppet(av.rig);
  if (puppet) {
    show("neutral");
    lookAtCursor();
    return;
  }
  for (const [name, src] of Object.entries(av.faces)) {
    const div = document.createElement("div");
    div.className = "face";
    div.innerHTML = prefixIds(src, name);
    pose.appendChild(div);
    faces.set(name, div);
  }
  show("neutral");

  const neutral = faces.get("neutral")!;
  const vb = neutral.querySelector("svg")?.viewBox.baseVal;
  eyesRange = { x: (vb?.width ?? 0) * 0.02, y: (vb?.height ?? 0) * 0.017 };
  const groups = ["left", "right"].flatMap((side) => {
    const g = neutral.querySelector(`#neutral-eye-${side}`);
    return g ? [g] : [];
  });
  // Centre des yeux mesuré avant tout décalage, par rapport à la face : elle bouge avec eux si
  // l'enveloppe est en plein mouvement, et son cadre au repos est celui de #avatar.
  requestAnimationFrame(() => {
    const boxes = groups.map((g) => g.getBoundingClientRect());
    const frame = neutral.getBoundingClientRect();
    if (boxes.length && frame.width && frame.height) {
      eyesAt = {
        x: (boxes.reduce((s, b) => s + b.x + b.width / 2, 0) / boxes.length - frame.left) / frame.width,
        y: (boxes.reduce((s, b) => s + b.y + b.height / 2, 0) / boxes.length - frame.top) / frame.height,
      };
    }
    // Un groupe intérieur porte le décalage, sans toucher à un éventuel transform d'origine.
    eyes = groups.map((g) => {
      const inner = document.createElementNS(SVG_NS, "g");
      while (g.firstChild) inner.appendChild(g.firstChild);
      g.appendChild(inner);
      return inner;
    });
  });
}

/** Version paramétrique, toujours affichée (`.face.on` : la détection des clics la trouve). Si elle
 *  ne se monte pas, `puppet` reste nul et l'appelant prend les variantes figées. */
function mountPuppet(svg: string) {
  const div = document.createElement("div");
  div.className = "face on";
  div.innerHTML = prefixIds(svg, "pk");
  pose.appendChild(div);
  try {
    puppet = new Puppet(div, motion());
  } catch (e) {
    console.error(e);
    div.remove();
  }
}

/** Nouveau personnage (menu « Personnage ») : toutes les variantes sont remplacées. */
function remount(av: Avatar) {
  stopResize();
  clearTimeout(emoteTimer);
  endPreview();
  puppet?.destroy();
  puppet = null;
  pose.replaceChildren();
  faces.clear();
  eyes = [];
  manual = null;
  current = "neutral";
  mount(av);
  // L'humeur de fond reste d'un personnage à l'autre.
  applyHeld();
  refresh();
  updateClickThrough();
  reposition();
}

/** Durée du fondu d'une variante à l'autre (voir `.face.on` dans style.css). */
const FADE_MS = 70;
let underTimer = 0;

/** La nouvelle variante apparaît par-dessus l'ancienne, qui reste opaque dessous jusqu'à la fin du
 *  fondu : sans ça, à mi-fondu les deux sont à demi transparentes et l'avatar « flashe ». */
function show(name: string) {
  if (puppet) {
    if (!puppet.has(name)) name = "neutral";
    current = name;
    avatarEl.dataset.expr = name;
    puppet.setMood(name);
    tellMood(name);
    return;
  }
  if (!faces.has(name)) name = "neutral";
  const prev = faces.get(current);
  const next = faces.get(name)!;
  if (next.classList.contains("on")) return;
  tellMood(name);
  faces.forEach((el) => el.classList.remove("under"));
  if (prev && prev !== next) prev.classList.add("under");
  faces.forEach((el) => el.classList.toggle("on", el === next));
  current = name;
  // Le mouvement qui va avec (style.css, `data-expr`).
  avatarEl.dataset.expr = name;
  clearTimeout(underTimer);
  underTimer = window.setTimeout(() => prev?.classList.remove("under"), FADE_MS + 20);
}

/** Le cœur publie chaque changement d'expression (`avatar.mood`), pour les scripts et les
 *  plugins : pas les clignements ni les regards de côté de l'animation automatique, ni l'aperçu du
 *  menu « Expression ». */
const UNTOLD = new Set(["blink", "look_left", "look_right"]);
let told = "neutral";
function tellMood(name: string) {
  if (UNTOLD.has(name) || previewFace !== null || name === told) return;
  invoke("avatar_mood", { mood: name, previous: told });
  told = name;
}

function after(minMs: number, spreadMs: number) {
  nextAt = performance.now() + minMs + rand(spreadMs);
}

/** Expression imposée, par priorité : aperçu du menu, fichiers glissés au-dessus, expression
 *  demandée ; `null` : animation automatique. */
function imposed(): string | null {
  return previewFace ?? dropFace ?? manual ?? held.mood;
}

/** Montre l'expression imposée, sinon reprend l'animation automatique. */
function refresh() {
  const name = imposed();
  show(name ?? "neutral");
  if (name === null) after(1000, 2000);
}

/** Animation automatique : clignements, et regards de côté quand les yeux ne suivent pas la souris. */
function tick() {
  if (imposed() !== null || performance.now() < nextAt) return;
  // Le personnage paramétrique cligne et regarde autour de lui tout seul : il ne reste qu'à
  // revenir au repos après une réaction (double-clic).
  if (puppet) {
    if (current !== "neutral") show("neutral");
    return;
  }
  if (current !== "neutral") {
    show("neutral");
    after(2000, 3500);
    return;
  }
  const r = rand(100);
  if (r < 65 && faces.has("blink")) {
    show("blink");
    after(140, 40);
  } else if (r < 85 && !follow && faces.has("look_left") && faces.has("look_right")) {
    show(rand(2) ? "look_left" : "look_right");
    after(900, 700);
  } else {
    after(1000, 2000);
  }
}

function react() {
  const choices = REACTIONS.filter(hasFace);
  if (imposed() !== null || !choices.length) return;
  show(choices[rand(choices.length)]);
  after(2000, 500);
  jump();
}

/** Petit saut (style.css, `.jump`), relancé s'il est en cours. Le personnage bouge sous un curseur
 *  immobile : à l'arrivée, les clics traversent de nouveau là où il n'est plus. */
function jump() {
  pose.classList.remove("jump");
  void pose.offsetWidth;
  pose.classList.add("jump");
}
pose.addEventListener("animationend", (e) => {
  if (e.animationName !== "pose-jump") return;
  pose.classList.remove("jump");
  updateClickThrough();
});

/** Téléportation (mode gravité, gravity.rs) : il disparaît, le cœur déplace la fenêtre pendant
 *  qu'il est invisible, puis il réapparaît (style.css, `.teleport`). */
function teleport() {
  rig.classList.remove("teleport");
  void rig.offsetWidth;
  rig.classList.add("teleport");
}
rig.addEventListener("animationend", (e) => {
  if (e.animationName === "rig-teleport") rig.classList.remove("teleport");
});

/** Dernier décalage donné aux yeux : un décalage inchangé ne redessine rien. */
let eyesShift = "";

function lookAtCursor() {
  if (puppet) return puppet.look(cursor.x, cursor.y, follow, walkDir);
  let dx = 0;
  let dy = 0;
  if (walkDir) {
    // En marche (mode gravité), il regarde devant lui, un peu vers le bas.
    dx = walkDir * 0.8 * eyesRange.x;
    dy = 0.3 * eyesRange.y;
  } else if (follow) {
    const box = avatarEl.getBoundingClientRect();
    // Direction du regard, de -1 à 1 sur chaque axe, bornée à une ellipse : dans un coin, l'œil
    // n'est pas au bout des deux courses à la fois, et reste dans son orbite, ovale elle aussi.
    let u = (cursor.x - (box.left + eyesAt.x * box.width)) / (box.width * 0.6);
    let v = (cursor.y - (box.top + eyesAt.y * box.height)) / (box.height * 0.6);
    const length = Math.hypot(u, v);
    if (length > 1) {
      u /= length;
      v /= length;
    }
    dx = u * eyesRange.x;
    dy = v * eyesRange.y;
  }
  const shift = `translate(${dx.toFixed(1)} ${dy.toFixed(1)})`;
  if (shift === eyesShift && eyes.every((g) => g.getAttribute("transform") === shift)) return;
  eyesShift = shift;
  for (const g of eyes) g.setAttribute("transform", shift);
}

/** Surface visible sous le point (coordonnées de la page) : `avatar`, `bubble`, `card`,
 *  `plugin-card`, `menu`, ou `null` (pixel transparent). */
function surfaceAt(x: number, y: number): string | null {
  if (x < 0 || y < 0 || x >= innerWidth || y >= innerHeight) return null;
  const el = document.elementFromPoint(x, y);
  if (!el) return null;
  if (el.closest("#menu.open")) return "menu";
  if (el.closest(".live-card.visible")) return "plugin-card";
  if (el.closest("#card.visible")) return "card";
  if (el.closest("#bubble.visible")) return "bubble";
  // Dans le cadre du SVG mais hors de ses formes : c'est la racine <svg> qui est touchée.
  return el.closest(".face.on") !== null && el.tagName.toLowerCase() !== "svg" ? "avatar" : null;
}

/** Vrai si un pixel visible de l'avatar, la bulle, une carte ou le menu est sous le point. */
function solidAt(x: number, y: number): boolean {
  return surfaceAt(x, y) !== null;
}

/** Laisse passer les clics hors des pixels visibles ; on reste cliquable pendant un glisser, et
 *  partout pendant un redimensionnement (molette, clic qui le termine). */
function updateClickThrough() {
  const solid = solidAt(cursor.x, cursor.y);
  const ignore = !dragging && !resizing() && !sliding() && !solid;
  if (ignore !== ignoring) {
    ignoring = ignore;
    invoke("set_click_through", { ignore });
  }
  // Mode gravité : il ne marche pas pendant qu'on s'occupe de lui (curseur dessus, menu, carte,
  // redimensionnement).
  const hold = gravityOn && (solid || menuOpen() || resizing() || card.classList.contains("visible"));
  if (hold !== holding) {
    holding = hold;
    invoke("gravity_hold", { hold });
  }
}

/** Affiche la bulle ; renvoie sa durée en millisecondes (0 si rien à dire). */
function say(text: string): number {
  text = text.trim();
  if (!text || asking) return 0;
  answerCard(null);
  bubble.textContent = text;
  placePopup(bubble);
  bubble.classList.add("visible");
  const ms = 2500 + 60 * text.length;
  clearTimeout(bubbleTimer);
  bubbleTimer = window.setTimeout(() => {
    bubble.classList.remove("visible");
    updateTalking();
    updateClickThrough();
  }, ms);
  updateTalking();
  updateClickThrough();
  return ms;
}

/** Il parle tant que sa bulle est affichée, ou qu'une humeur le demande (`mood --talking`). */
function updateTalking() {
  puppet?.setTalking(held.talking || bubble.classList.contains("visible"));
}

/** Impose une émotion pendant `ms` millisecondes (0 : jusqu'à la suivante) ; `auto` rend
 *  l'animation automatique. Une émotion absente de l'avatar est ignorée. */
function emote(name: string, ms: number) {
  clearTimeout(emoteTimer);
  if (name === "auto" || !hasFace(name)) {
    if (name === "auto") {
      // Retour à l'animation automatique : l'humeur de fond s'en va aussi.
      dropHeld();
      release();
    }
    return;
  }
  manual = name;
  refresh();
  if (ms > 0) emoteTimer = window.setTimeout(release, ms);
}

function release() {
  manual = null;
  refresh();
}

/** Commande `mood` : ce qui est donné change, le reste est gardé. `auto` oublie tout. */
function setHeld(cmd: Extract<Command, { kind: "mood" }>) {
  clearTimeout(held.timer);
  if (cmd.mood === "auto") {
    dropHeld();
    refresh();
    return;
  }
  // Une humeur que le personnage n'a pas est ignorée, comme `emote`.
  if (cmd.mood && hasFace(cmd.mood)) held.mood = cmd.mood;
  if (Object.keys(cmd.values).length) held.values = { ...held.values, ...cmd.values };
  if (cmd.talking !== null) held.talking = cmd.talking;
  held.from = cmd.from;
  if (cmd.seconds > 0)
    held.timer = window.setTimeout(() => {
      dropHeld();
      refresh();
    }, cmd.seconds * 1000);
  applyHeld();
  refresh();
}

/** Plus d'humeur de fond (sans redessiner : à l'appelant de faire `refresh`). */
function dropHeld() {
  clearTimeout(held.timer);
  held.mood = null;
  held.values = {};
  held.talking = false;
  held.from = null;
  applyHeld();
}

/** Valeurs brutes et parole de l'humeur de fond, vers le personnage paramétrique. */
function applyHeld() {
  puppet?.setValues(fromProtocol(held.values));
  updateTalking();
}

/** Aperçu de l'élément du menu qui a le focus : une expression (`face:…`) sur le personnage
 *  actuel, ou un autre personnage (`profile:…`) à sa place. Tout autre élément y met fin. */
async function preview(id: string | undefined) {
  const token = ++previewToken;
  clearTimeout(previewTimer);
  const face = id?.startsWith("face:") ? id.slice("face:".length) : null;
  previewFace = face === "auto" ? "neutral" : face;
  const other = id?.startsWith("profile:") ? id.slice("profile:".length) : null;
  if (!other || other === profile) {
    showPreview(null);
    refresh();
    return;
  }
  let svg = previews.get(other);
  if (svg === undefined) {
    // Un personnage illisible n'a pas d'aperçu : l'actuel reste affiché.
    svg = await invoke<string>("preview_profile", { profile: other }).catch(() => "");
    previews.set(other, svg);
  }
  if (token === previewToken) showPreview(svg || null);
}

/** Montre un autre personnage, au repos, par-dessus l'actuel caché (`null` : fin de l'aperçu). */
function showPreview(svg: string | null) {
  previewEl?.remove();
  previewEl = null;
  avatarEl.classList.toggle("previewing", svg !== null);
  if (svg === null) return;
  previewEl = document.createElement("div");
  previewEl.className = "face on preview";
  previewEl.innerHTML = prefixIds(svg, "preview");
  pose.appendChild(previewEl);
}

/** Fin de tout aperçu, sans toucher à l'expression affichée (l'appelant s'en charge). */
function endPreview() {
  previewToken++;
  clearTimeout(previewTimer);
  previewFace = null;
  showPreview(null);
}

/** Focus du menu (voir menu.ts). Un personnage ou une expression choisi garde son aperçu jusqu'à
 *  ce qu'il arrive (`avatar` ou `menu`), pour ne pas revoir l'ancien entre les deux. */
function menuFocus(id: string | undefined, chosen: boolean) {
  if (!menuOpen()) previews.clear();
  if (chosen && (id?.startsWith("profile:") || id?.startsWith("face:"))) {
    clearTimeout(previewTimer);
    previewTimer = window.setTimeout(() => preview(undefined), CHOSEN_MS);
    return;
  }
  preview(id);
}

// Glisser-déposer HTML5 (celui de Tauri est coupé : sous Windows, il ne prend que des fichiers) :
// fichiers, liens, texte… L'avatar est surpris tant que quelque chose passe au-dessus de lui ; au
// dépôt, tous les formats vont au cœur, qui les publie dans le journal (voir dragdrop.rs). La
// fenêtre ne reçoit le glisser qu'au-dessus de ses surfaces visibles : ailleurs, elle laisse passer
// la souris.
let dragLeaveTimer = 0;

function setDropFace(face: string | null) {
  if (face !== dropFace) {
    dropFace = face;
    refresh();
  }
}

function onDragOver(e: DragEvent) {
  // Accepte le dépôt (sinon la webview ouvrirait le fichier ou le lien à la place de la page).
  e.preventDefault();
  clearTimeout(dragLeaveTimer);
  const dt = e.dataTransfer;
  if (dt) {
    const allowed = dt.effectAllowed.toLowerCase();
    dt.dropEffect = /copy|all|uninitialized/.test(allowed) ? "copy" : allowed.includes("link") ? "link" : "move";
  }
  setDropFace(surfaceAt(e.clientX, e.clientY) === "avatar" ? "surprised" : null);
}

/** Contenu d'un fichier, en base64. */
function base64Of(file: File): Promise<string> {
  return new Promise((ok, ko) => {
    const reader = new FileReader();
    reader.onload = () => ok(String(reader.result).replace(/^[^,]*,/, ""));
    reader.onerror = () => ko(reader.error);
    reader.readAsDataURL(file);
  });
}

/** Envoie au cœur tout ce que porte le dépôt. Sous WebView2, les fichiers sont joints au message :
 *  le cœur en reçoit le chemin, que la page ne connaît pas. Un fichier qui n'existe qu'en mémoire
 *  (image glissée depuis une page web…) fait refuser les objets joints : la page envoie alors le
 *  contenu des fichiers, dont le cœur fait une copie. WKWebView (macOS) ne donne pas les chemins :
 *  le cœur les retrouve par leurs noms (`drag_paths`), et seuls les autres fichiers sont lus. Le
 *  dépôt lui-même n'est jamais perdu. */
async function sendDrop(target: string | null, dt: DataTransfer) {
  // Le contenu du glisser n'est lisible que pendant l'événement : tout est relevé avant d'attendre.
  const strings = Object.fromEntries(
    [...dt.types].filter((t) => t !== "Files").map((t) => [t, dt.getData(t).slice(0, DROP_TEXT_MAX)]),
  );
  const list = [...dt.files];
  const files: DropFile[] = list.map((f) => ({ name: f.name, bytes: f.size, mime: f.type || null }));
  const message = () => JSON.stringify({ pooka: "drop", target, data: { strings, files } });
  const host = (window as { chrome?: { webview?: HostWebview } }).chrome?.webview;
  if (host?.postMessageWithAdditionalObjects) {
    try {
      host.postMessageWithAdditionalObjects(message(), dt.files);
      return;
    } catch {
      // Fichier sans chemin : on envoie le contenu à la place.
    }
  }
  // Ailleurs (macOS) : les chemins des fichiers que le cœur retrouve ; le contenu des autres.
  const paths = await invoke<(string | null)[]>("drag_paths", { names: list.map((f) => f.name) }).catch(() => []);
  paths.forEach((path, i) => {
    if (path) files[i].path = path;
  });
  const unknown = list.filter((_, i) => !files[i].path);
  if (unknown.reduce((sum, f) => sum + f.size, 0) <= DROP_CONTENT_MAX) {
    try {
      for (const [i, f] of list.entries()) if (!files[i].path) files[i].content = await base64Of(f);
    } catch {
      files.forEach((f) => delete f.content);
    }
  }
  if (host) host.postMessage(message());
  else invoke("avatar_drop", { target, data: { strings, files } });
}

window.addEventListener("dragenter", onDragOver);
window.addEventListener("dragover", onDragOver);
// `dragleave` arrive aussi en passant d'un élément à l'autre : la surprise ne s'arrête que si aucun
// `dragover` ne suit.
window.addEventListener("dragleave", () => {
  clearTimeout(dragLeaveTimer);
  dragLeaveTimer = window.setTimeout(() => setDropFace(null), 150);
});
window.addEventListener("drop", (e) => {
  e.preventDefault();
  clearTimeout(dragLeaveTimer);
  setDropFace(null);
  if (e.dataTransfer) sendDrop(surfaceAt(e.clientX, e.clientY), e.dataTransfer);
});

/** Carte vivante de la ligne de commande (outils MCP `show_card` avec un id, `update_card`,
 *  `card_result`), par id : chaque appel ne change que les champs qu'il donne. `reply` : le fichier
 *  où écrire la réponse attendue (le bouton cliqué, ou rien à la fermeture sans choix), `null` une
 *  fois donnée ; `closed` : fermée par l'utilisateur, une simple mise à jour ne la rouvre pas. La
 *  carte reste dans la pile, et garde sa place d'une mise à jour à l'autre. */
type CliCard = { card: LiveCard; reply: string | null; closed: boolean };
const cliCards = new Map<string, CliCard>();

/** Réponse attendue par `card_result`, donnée une seule fois : un bouton, ou `null` sans choix. */
function answerCliCard(entry: CliCard, choice: string | null) {
  if (!entry.reply) return;
  invoke("answer", { reply: entry.reply, choice: choice ?? "", value: null });
  entry.reply = null;
}

/** L'utilisateur a cliqué un bouton de la carte, ou l'a fermée (`null`). Un bouton ne sert qu'une
 *  fois : la carte les perd, et une mise à jour la remontre sans eux. */
function cliCardChosen(id: string, choice: string | null) {
  const entry = cliCards.get(id);
  if (!entry) return;
  answerCliCard(entry, choice);
  if (choice === null) entry.closed = true;
  else entry.card = { ...entry.card, actions: undefined };
}

function updateCliCard(cmd: Extract<Command, { kind: "card" }>, quiet: boolean) {
  // Une carte et une barre de progression du même nom ne se remplacent pas.
  const id = `card:${cmd.id}`;
  const prev = cliCards.get(id);
  if (cmd.remove) {
    // Retirée par l'agent sans clic : pas de réponse, comme une carte fermée.
    if (prev) answerCliCard(prev, null);
    cliCards.delete(id);
    updateLive("cli", { id, remove: true }, false);
    return;
  }
  const card: LiveCard = { ...prev?.card, id, display: "always" };
  if (cmd.title !== null) card.title = cmd.title;
  if (cmd.body !== null) card.body = cmd.body;
  if (cmd.checklist !== null) card.checklist = cmd.checklist;
  let reply = prev?.reply ?? null;
  if (cmd.choices !== null) {
    card.actions = cmd.choices.map((label) => ({ id: label, label }));
    // Boutons retirés : plus rien à attendre. Un nouveau jeu repart à zéro, avec son fichier
    // (pooka-mcp a effacé l'ancienne réponse).
    if (prev && !cmd.choices.length) answerCliCard(prev, null);
    reply = cmd.reply;
  }
  const closed = !!prev?.closed && cmd.update && !cmd.choices?.length;
  cliCards.set(id, { card, reply, closed });
  if (closed) return;
  if (cmd.emotion) emote(cmd.emotion, 3000);
  updateLive("cli", card, true, false, quiet);
}

/** `quiet` : retenue par « Ne pas déranger » (seulement une carte vivante ou une barre). */
function run(cmd: Command, quiet = false) {
  if (cmd.kind === "say") {
    const ms = say(cmd.text);
    if (cmd.emotion) emote(cmd.emotion, ms || 3000);
  } else if (cmd.kind === "emote") {
    emote(cmd.emotion, cmd.seconds * 1000);
  } else if (cmd.kind === "mood") {
    setHeld(cmd);
  } else if (cmd.kind === "progress") {
    // Barre de la ligne de commande : une carte vivante comme celles des plugins.
    const progress = { value: cmd.value, text: cmd.text ?? undefined, state: cmd.state };
    updateLive("cli", { id: cmd.id, title: cmd.title, progress }, true, false, quiet);
  } else if (cmd.kind === "card") {
    if (cmd.id) updateCliCard(cmd, quiet);
    else {
      // Carte d'information : ses boutons la ferment, sans réponse à renvoyer — sauf avec `--reply`.
      if (cmd.emotion) emote(cmd.emotion, cmd.seconds > 0 ? cmd.seconds * 1000 : 3000);
      showCard({ title: cmd.title ?? "", body: cmd.body ?? "", checklist: cmd.checklist, actions: cmd.choices ?? [] }, cmd.seconds, false, (choice) => {
        // Fermée sans bouton cliqué : `choice` est nul.
        if (cmd.reply) invoke("answer", { reply: cmd.reply, choice: choice ?? "", value: null });
      });
    }
  } else {
    const { reply, emotion, seconds } = cmd;
    if (emotion) emote(emotion, seconds * 1000);
    const card = { title: cmd.title, body: cmd.body, actions: cmd.choices, field: cmd.input, submit: cmd.submit };
    showCard(
      card,
      seconds,
      true,
      (choice, value) => {
        if (reply) invoke("answer", { reply, choice: choice ?? "", value: value ?? null });
        if (emotion) release();
      },
      cmd.focus,
    );
  }
}

/** Appelée au choix d'un bouton (`null` si la carte est fermée par ×), avec la valeur saisie
 *  d'une carte de saisie. */
let onChoice: ((choice: string | null, value?: FieldValue) => void) | null = null;
/** La carte affichée attend une réponse (`ask`) : une bulle ne doit pas la remplacer. */
let asking = false;
let cardTimer = 0;
/** Plugin dont la carte de saisie est affichée : elle part avec lui. */
let cardPlugin: string | null = null;
/** La carte de saisie a pris le clavier : il revient à l'appli d'avant quand elle se ferme. */
let keyboard = false;

function button(label: string, className: string, onClick: () => void): HTMLButtonElement {
  const b = document.createElement("button");
  b.textContent = label;
  b.className = className;
  b.onclick = onClick;
  return b;
}

/** Affiche une carte ; elle disparaît seule après `seconds` (0 : jamais) sans réponse. Une carte
 *  de saisie (`c.field`) prend le clavier au premier clic dans son champ, ou tout de suite avec
 *  `focus` (elle répond alors à un choix de l'utilisateur). */
function showCard(c: Card, seconds: number, isAsk: boolean, choose: NonNullable<typeof onChoice>, focus = false) {
  // Une nouvelle carte remplace l'ancienne : celle-ci est considérée comme fermée.
  answerCard(null);
  bubble.classList.remove("visible");
  updateTalking();
  onChoice = choose;
  asking = isAsk;
  clearTimeout(cardTimer);
  if (seconds > 0) cardTimer = window.setTimeout(hideCard, seconds * 1000);
  card.replaceChildren();
  card.classList.toggle("input", !!c.field);
  const close = button("×", "close", () => answerCard(null));
  const title = document.createElement("div");
  title.className = "title";
  title.textContent = c.title;
  const body = document.createElement("div");
  body.className = "body";
  body.textContent = c.body;
  const actions = document.createElement("div");
  actions.className = "actions";
  if (c.field) {
    const field = buildField(c.field, submit);
    function submit() {
      const value = field.read();
      if (value === undefined) return field.focus();
      // Secret laissé vide : rien ne change.
      if (value === null) return answerCard(null);
      answerCard(c.submit || "OK", value);
    }
    actions.append(button(c.submit || t("button-ok"), "primary", submit), button(t("button-cancel"), "", () => answerCard(null)));
    card.append(close, title, body, field.el, actions);
    field.el.addEventListener("mousedown", () => takeKeyboard(() => field.el.contains(document.activeElement) || field.focus()));
    card.onkeydown = (e) => {
      if (e.key === "Tab") return trapTab(e);
      if (e.key === "Escape") answerCard(null);
      // Entrée sur un bouton (atteint par Tab) le déclenche lui-même.
      else if (e.key === "Enter" && !(e.target instanceof HTMLButtonElement)) submit();
      else return;
      e.preventDefault();
    };
    if (focus) takeKeyboard(field.focus);
  } else {
    c.actions.forEach((label, i) => actions.append(button(label, i === 0 ? "primary" : "", () => answerCard(label))));
    card.onkeydown = null;
    const list = document.createElement("div");
    list.className = "checklist";
    renderChecklist(list, c.checklist);
    card.append(close, title, body, ...(c.checklist?.length ? [list] : []), actions);
  }
  placePopup(card);
  card.classList.add("visible");
  updateClickThrough();
}

/** Le clavier vient à l'avatar (une fois par saisie), puis `then` (mettre le champ en focus). */
async function takeKeyboard(then?: () => void) {
  if (!keyboard) {
    keyboard = true;
    await invoke("input_focus");
  }
  then?.();
}

/** Tab reste dans la carte : sans ça, il irait au filtre du menu, caché mais dans la page. */
function trapTab(e: KeyboardEvent) {
  const stops = [...card.querySelectorAll<HTMLElement>("input, button, [tabindex]")];
  const i = stops.indexOf(document.activeElement as HTMLElement);
  e.preventDefault();
  stops[(i + (e.shiftKey ? -1 : 1) + stops.length) % stops.length]?.focus();
}

function answerCard(choice: string | null, value?: FieldValue) {
  const choose = onChoice;
  hideCard();
  choose?.(choice, value);
}

/** Cache la carte sans répondre (délai écoulé : l'appelant a déjà renoncé). */
function hideCard() {
  onChoice = null;
  asking = false;
  cardPlugin = null;
  clearTimeout(cardTimer);
  card.classList.remove("visible");
  if (keyboard) {
    keyboard = false;
    invoke("input_end");
  }
  updateClickThrough();
}

// Un clic dans une autre fenêtre : la carte de saisie reste, sans le clavier (un clic dans son
// champ le reprend). La perte de focus du menu qui se ferme peut arriver après que la carte a
// repris le clavier : le cœur dit s'il est vraiment perdu.
window.addEventListener("blur", async () => {
  if (keyboard && !(await invoke<boolean>("input_blur"))) keyboard = false;
});

// Glisser : on démarre le déplacement de la fenêtre après quelques pixels, pour garder le double-clic.
// Le cœur fait suivre le curseur à la fenêtre (`drag_start`) : le glisser natif de Windows ne
// laisse pas l'avatar monter jusqu'en haut de l'écran.
let pressed: { x: number; y: number } | null = null;
let dragging = false;
/** Un glisser a eu lieu depuis l'appui : le relâché n'est pas un clic. */
let dragged = false;
avatarEl.addEventListener("mousedown", (e) => {
  if (e.button !== 0) return;
  pressed = { x: e.screenX, y: e.screenY };
  dragged = false;
  // Clic avec la touche Windows (Super+double-clic) : le cœur empêche le menu Démarrer de s'ouvrir
  // à son relâché (il lit lui-même la touche, `metaKey` n'y suffit pas forcément).
  invoke("avatar_press", { meta: e.metaKey });
});
window.addEventListener("mousemove", (e) => {
  if (pressed && e.buttons === 1 && Math.hypot(e.screenX - pressed.x, e.screenY - pressed.y) > 4) {
    pressed = null;
    dragging = true;
    dragged = true;
    invoke("drag_start");
  }
});
window.addEventListener("mouseup", () => {
  pressed = null;
  if (dragging) invoke("drag_end");
});
listen("drag_end", () => {
  dragging = false;
  updateClickThrough();
});
// Un double-clic peut faire l'action choisie dans Réglages › Double-clic, ou être le geste d'un
// plugin (`Super+DoubleClick`…) : le cœur s'en charge. Pour un élément du cœur, l'avatar fait un
// petit saut pour dire qu'il a compris ; pour un plugin, rien (il montre ce qu'il fait, et une
// capture d'écran prise tout de suite le figerait en plein saut). Sinon, la réaction habituelle.
// Clic simple : publié par le cœur (`avatar.click`) pour les scripts, sans autre effet. Il attend
// `CLICK_MS` pour ne pas compter le premier clic d'un double-clic.
const CLICK_MS = 400;
let clickTimer = 0;
avatarEl.addEventListener("click", (e) => {
  clearTimeout(clickTimer);
  if (e.detail !== 1 || dragged) return;
  const mods = { ctrl: e.ctrlKey, alt: e.altKey, shift: e.shiftKey, meta: e.metaKey };
  clickTimer = window.setTimeout(() => invoke("avatar_click", mods), CLICK_MS);
});
avatarEl.addEventListener("dblclick", async (e) => {
  clearTimeout(clickTimer);
  const mods = { ctrl: e.ctrlKey, alt: e.altKey, shift: e.shiftKey, meta: e.metaKey };
  const done = await invoke<"none" | "jump" | "plugin">("avatar_gesture", mods).catch(() => "none");
  if (done !== "none") {
    if (done === "jump") jump();
    return;
  }
  react();
  say(phrase());
});
window.addEventListener("contextmenu", (e) => {
  e.preventDefault();
  if (!menuOpen() && !resizing() && solidAt(e.clientX, e.clientY)) openMenu(e.clientY);
});

/** La fenêtre a bougé (glisser, `move`, autre écran) ou l'avatar a changé de taille : les surfaces
 *  visibles changent de côté si besoin. Une seule mise à jour à la fois ; un déplacement reçu
 *  pendant ce temps en relance une. */
let repositioning = false;
let again = false;
async function reposition() {
  if (repositioning) {
    again = true;
    return;
  }
  repositioning = true;
  do {
    again = false;
    await refreshScreen();
    if (bubble.classList.contains("visible")) placePopup(bubble);
    if (card.classList.contains("visible")) placePopup(card);
    repositionLive();
    repositionResize();
  } while (again);
  repositioning = false;
}

/** La fenêtre a bougé. En mode gravité, elle bouge sans cesse (chute, marche) : les surfaces sont
 *  replacées au plus toutes les `MOVED_MS`, et une dernière fois à l'arrêt. Elles suivent de toute
 *  façon l'avatar, dans la même fenêtre : seul leur côté peut changer. */
const MOVED_MS = 300;
let movedAt = 0;
let movedTimer = 0;
function moved() {
  if (!gravityOn) return reposition();
  clearTimeout(movedTimer);
  const wait = movedAt + MOVED_MS - performance.now();
  if (wait <= 0) {
    movedAt = performance.now();
    reposition();
  } else {
    movedTimer = window.setTimeout(moved, wait);
  }
}

async function main() {
  await initI18n();
  setAnimations(await invoke<boolean>("animations").catch(() => true));
  await listen<boolean>("animations", (e) => setAnimations(e.payload));
  gravityOn = await invoke<boolean>("gravity").catch(() => false);
  await listen<{ on: boolean; walking: number }>("gravity", (e) => {
    gravityOn = e.payload.on;
    walkDir = e.payload.walking;
    lookAtCursor();
    updateClickThrough();
  });
  await listen("teleport", teleport);
  await refreshScreen();
  await getCurrentWindow().onMoved(moved);
  await getCurrentWindow().onResized(reposition);
  await getCurrentWindow().onScaleChanged(reposition);
  try {
    mount(await invoke<Avatar>("load_avatar"));
  } catch (e) {
    document.body.style.setProperty("--size", "0px");
    say(String(e));
  }
  setInterval(tick, 50);
  setInterval(idle, IDLE_MS);
  await listen<[number, number]>("cursor", (e) => {
    cursor = { x: e.payload[0], y: e.payload[1] };
    setCursor(cursor.x, cursor.y);
    lookAtCursor();
    updateClickThrough();
  });
  await listen<Command>("command", (e) => run(e.payload));
  await listen<Command>("quiet_command", (e) => run(e.payload, true));
  const showDnd = (on: boolean) => avatarEl.classList.toggle("dnd", on);
  await listen<boolean>("dnd", (e) => {
    showDnd(e.payload);
    if (!e.payload) releaseHeld();
  });
  showDnd(await invoke<boolean>("dnd"));
  await listen<Avatar>("avatar", (e) => remount(e.payload));
  // Fin d'une barre de progression : content, ou triste si elle a échoué.
  initLive(
    updateClickThrough,
    await invoke<Record<string, Display>>("card_displays"),
    await invoke<Record<string, { mode?: Placement }>>("card_windows"),
    (state) => (state === "done" ? emote("happy", 3000) : emote("sad", 4000)),
    cliCardChosen,
  );
  // Carte détachée (cardwin.ts) : son ×, ou un mode choisi dans son engrenage.
  await listen<{ key: string; command: string; value?: string }>("card_command", (e) =>
    cardCommand(e.payload.key, e.payload.command, e.payload.value),
  );
  initMenu(updateClickThrough, menuFocus);
  const resized = (px: number) => {
    setSize(px);
    lookAtCursor();
    reposition();
  };
  initResize(resized, updateClickThrough);
  // `resize` de la ligne de commande (ou de l'outil MCP) : il l'emporte sur « Redimensionner » en cours.
  await listen<number>("avatar_size", (e) => {
    stopResize();
    resized(e.payload);
  });
  // Fichiers déposés sur l'avatar : le menu de leurs actions, près de sa tête.
  await listen("drop_menu", () => {
    if (menuOpen()) closeMenu();
    const r = avatarEl.getBoundingClientRect();
    openMenu(r.top + r.height * 0.15, true);
  });
  // Raccourci global (Win+Alt+Espace par défaut, Cmd+Maj+Espace sous macOS) : le menu s'ouvre près de la tête de l'avatar.
  await listen("hotkey_menu", () => {
    if (menuOpen()) return closeMenu();
    const r = avatarEl.getBoundingClientRect();
    openMenu(r.top + r.height * 0.15);
  });
  await listen<{ plugin: string; card: LiveCard; event: boolean; open: boolean; quiet: boolean }>("plugin_card", (e) =>
    updateLive(e.payload.plugin, e.payload.card, e.payload.event, e.payload.open, e.payload.quiet),
  );
  await listen<{ plugin: string; card: InputCard }>("plugin_input", (e) => {
    const { plugin, card: c } = e.payload;
    if (c.emotion) emote(c.emotion, c.seconds * 1000);
    const shown = { title: c.title, body: c.body, actions: c.field ? [] : c.choices, field: c.field ?? undefined, submit: c.submit };
    showCard(
      shown,
      c.seconds,
      true,
      (choice, value) => {
        invoke("plugin_input", { plugin, id: c.id, value: (c.field ? value : choice) ?? null });
        if (c.emotion) release();
      },
      c.focus,
    );
    // Délai écoulé : le plugin l'apprend, comme si on l'avait fermée.
    if (c.seconds > 0) {
      clearTimeout(cardTimer);
      cardTimer = window.setTimeout(() => answerCard(null), c.seconds * 1000);
    }
    cardPlugin = plugin;
  });
  await listen<string>("plugin_gone", (e) => {
    pluginGone(e.payload);
    if (cardPlugin === e.payload) hideCard();
    if (held.from === e.payload) {
      dropHeld();
      refresh();
    }
  });
  const pending = await invoke<Command | null>("take_pending");
  if (pending) run(pending);
  await listen<boolean>("follow", (e) => {
    follow = e.payload;
    lookAtCursor();
  });
  await listen<string>("menu", (e) => {
    const id = e.payload;
    if (id === "say") say(phrase());
    else if (id === "resize") startResize(size);
    else if (id.startsWith("face:")) {
      // L'expression choisie remplace son aperçu, puis l'animation automatique reprend.
      endPreview();
      emote(id.slice("face:".length), MENU_EMOTE_MS);
    }
  });
}

main();
