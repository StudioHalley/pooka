// Dessin d'une carte vivante de plugin, commun à la pile de l'avatar (live.ts) et aux cartes
// détachées, chacune dans sa fenêtre (cardwin.ts). Ce module construit et met à jour le DOM d'une
// carte ; ce qu'on fait des clics (le plugin, le « Fermer » du cœur, les modes de l'engrenage) est
// l'affaire de celui qui l'affiche, par ses `Hooks`.
import { t } from "./i18n";
import { ICONS } from "./icons";

export type Progress = {
  /** De 0 à 1 ; absent ou `null` : barre indéterminée. */
  value?: number | null;
  /** Texte court à droite du titre (« 128 / 300 », « 4,2 Mo/s »…). */
  text?: string;
  state?: "running" | "done" | "error";
};

/** Mode d'affichage d'une carte : toujours, seulement aux événements, ou seulement ouverte depuis
 *  le menu du plugin. */
export type Display = "always" | "events" | "hidden";

/** Place d'une carte, comme les modes du terminal : `mini`, dans la pile de l'avatar (elle le
 *  suit) ; `normal`, dans sa propre fenêtre, ordinaire ; `on_top`, dans sa propre fenêtre, au-dessus
 *  des autres et hors de la barre des tâches. */
export type Placement = "mini" | "normal" | "on_top";

export type Stat = { value: string; label?: string; accent?: boolean };

export type Slider = { id: string; value: number; min?: number; max?: number; step?: number; label?: string; unit?: string };

/** Étape à cocher d'une carte vivante (`checklist`) : son texte, et la case déjà cochée. */
export type Step = { text: string; done?: boolean };

/** Page web d'une carte. `width` et `height` : la taille du cadre, en pixels (280 × 200 par
 *  défaut, bornés par la place autour de l'avatar) ; `key` : la page est rechargée quand il change. */
export type Web = { url: string; width?: number; height?: number; key?: string | number };

export type LiveCard = {
  id: string;
  title?: string;
  subtitle?: string;
  body?: string;
  /** Étapes à cocher, sous le texte : le plan d'une tâche, les points faits puis ceux qui restent. */
  checklist?: Step[];
  /** Valeurs en gros, côte à côte (une température et sa consigne, une heure…), chacune avec une
   *  petite étiquette dessous ; `accent` : la valeur qu'on règle, en couleur. */
  stats?: Stat[];
  image?: string;
  progress?: Progress;
  /** Une page web dans la carte, en `http(s)` (pas la page de l'avatar elle-même). */
  web?: Web;
  /** Boutons visibles. `icon` : une icône du cœur (`ICONS` de icons.ts : `edit`, `open`, `folder`,
   *  `copy`…) à la place du libellé, qui devient l'infobulle ; inconnue, le libellé reste. */
  actions?: { id: string; label: string; icon?: string }[];
  /** Curseurs, après les boutons ; relâché, un curseur appelle `plugin_action` avec son id et sa
   *  valeur. `label` : un court texte devant (🔊, ☀…) ; `unit` : la valeur s'affiche après, avec
   *  cette unité (°, %…). De 0 à 100 par pas de 1, par défaut. */
  sliders?: Slider[];
  /** Actions secondaires, dans le menu de l'engrenage ; `close` est celle du ×, à la place du
   *  « Fermer » du cœur. */
  menu?: { id: string; label: string }[];
  /** Mode d'affichage par défaut ; présent, l'engrenage propose d'en changer pour cette carte. */
  display?: Display;
  remove?: boolean;
  /** Tout le texte, sans le couper à trois lignes (le résumé de « Ne pas déranger »). */
  full?: boolean;
};

/** Ce que fait celui qui affiche la carte. */
export type Hooks = {
  /** Un bouton (de la carte ou de son engrenage) est cliqué, ou un curseur relâché (`value`). */
  action(id: string, value?: number): void;
  /** × sans `close` du plugin : le « Fermer » du cœur. */
  dismiss(): void;
  /** Éléments du cœur à la fin du menu de l'engrenage (les modes, voir `modeItems`). */
  modes(): HTMLElement[];
  /** Bouton clavier d'une carte web ; absent, pas de bouton (une fenêtre à elle a le clavier). */
  keyboard?: () => void;
  /** Hauteur du cadre d'une carte web, en pixels ; absent, la feuille de style en décide. */
  webHeight?: (web: Web) => number;
  /** Un curseur vient d'être pris, ou lâché. */
  grip?: () => void;
};

/** Le DOM d'une carte. */
export type View = {
  el: HTMLElement;
  img: HTMLImageElement;
  title: HTMLElement;
  ptext: HTMLElement;
  subtitle: HTMLElement;
  body: HTMLElement;
  list: HTMLElement;
  stats: HTMLElement;
  /** Place du cadre d'une carte web, et le cadre une fois la page chargée. */
  webbox: HTMLElement;
  frame: HTMLIFrameElement | null;
  /** Bouton clavier d'une carte web. */
  kbd: HTMLButtonElement;
  bar: HTMLElement;
  fill: HTMLElement;
  actions: HTMLElement;
  buttons: HTMLElement;
  sliders: HTMLElement;
  gear: HTMLButtonElement;
  close: HTMLButtonElement;
  menu: HTMLElement;
};

/** Un curseur lâché garde sa position ce temps-là, que le plugin renvoie le nouvel état. */
const HOLD_MS = 2000;
/** Un curseur tenu plus longtemps est considéré comme lâché (relâché hors de la fenêtre…). */
const GRIP_MS = 15000;
/** Ce qu'une page web a le droit de faire : pas de navigation de la page qui l'affiche. */
const SANDBOX = "allow-scripts allow-same-origin allow-forms allow-popups allow-modals allow-downloads";

export function el(cls: string, tag = "div") {
  const e = document.createElement(tag);
  e.className = cls;
  return e;
}

/** Une carte vide, à remplir par `renderView`. */
export function createView(hooks: Hooks): View {
  const root = el("live-card");
  const img = el("art", "img") as HTMLImageElement;
  img.onerror = () => (img.style.display = "none");
  img.onload = () => (img.style.display = "");
  const text = el("text");
  const head = el("head");
  const title = el("title");
  const ptext = el("ptext");
  head.append(title, ptext);
  const subtitle = el("subtitle");
  const body = el("body");
  const list = el("checklist");
  const stats = el("stats");
  const webbox = el("webbox");
  const kbd = el("kbd", "button") as HTMLButtonElement;
  kbd.innerHTML = ICONS.keyboard;
  kbd.onclick = () => hooks.keyboard?.();
  const bar = el("bar");
  const fill = el("fill");
  bar.append(fill);
  const actions = el("actions");
  const buttons = el("buttons");
  const sliders = el("sliders");
  actions.append(buttons, sliders);
  const menu = el("menu");
  // Un choix dans l'engrenage le referme.
  menu.addEventListener("click", (e) => (e.target as Element).closest("button") && menu.classList.remove("open"));
  const gear = el("gear", "button") as HTMLButtonElement;
  gear.innerHTML = ICONS.gear;
  gear.onclick = () => menu.classList.toggle("open");
  const close = el("close", "button") as HTMLButtonElement;
  close.textContent = "×";
  const corner = el("corner");
  corner.append(kbd, gear, close);
  text.append(head, subtitle, body, list, stats, webbox, bar, actions);
  root.append(img, text, corner, menu);
  return { el: root, img, title, ptext, subtitle, body, list, stats, webbox, frame: null, kbd, bar, fill, actions, buttons, sliders, gear, close, menu };
}

/** Étapes à cocher d'une carte, vivante ou simple (main.ts), dans `list`. */
export function renderChecklist(list: HTMLElement, steps?: Step[] | null) {
  list.replaceChildren(
    ...(steps ?? []).map((step) => {
      const row = el(step.done ? "step done" : "step");
      const box = el("box", "span");
      box.textContent = step.done ? "✓" : "";
      const text = el("label", "span");
      text.textContent = step.text;
      row.append(box, text);
      return row;
    }),
  );
}

/** Met la carte à jour sur place, d'après la dernière version reçue du plugin. */
export function renderView(v: View, card: LiveCard, hooks: Hooks) {
  if (card.image && v.img.getAttribute("src") !== card.image) v.img.src = card.image;
  if (!card.image) v.img.style.display = "none";
  v.title.textContent = card.title ?? "";
  v.subtitle.textContent = card.subtitle ?? "";
  v.body.textContent = card.body ?? "";
  v.el.classList.toggle("full", !!card.full);
  renderChecklist(v.list, card.checklist);
  v.list.style.display = card.checklist?.length ? "" : "none";
  v.el.classList.toggle("has-checklist", !!card.checklist?.length);
  v.stats.replaceChildren(
    ...(card.stats ?? []).map((st) => {
      const box = el(st.accent ? "stat accent" : "stat");
      const value = el("value");
      value.textContent = st.value;
      const label = el("label");
      label.textContent = st.label ?? "";
      box.append(value, label);
      return box;
    }),
  );
  v.stats.style.display = card.stats?.length ? "" : "none";
  renderWeb(v, card, hooks);
  const p = card.progress;
  v.el.classList.toggle("compact", !!p);
  v.el.dataset.state = p ? (p.state ?? "running") : "";
  const known = typeof p?.value === "number";
  // Sans texte, le pourcentage.
  v.ptext.textContent = p?.text ?? (known && p!.state !== "done" ? `${Math.round(p!.value! * 100)} %` : "");
  v.bar.style.display = p ? "" : "none";
  v.bar.classList.toggle("indeterminate", !!p && !known && (p.state ?? "running") === "running");
  // Finie, ou en erreur sans valeur connue : barre pleine (verte ou rouge).
  const full = p?.state === "done" || (p?.state === "error" && !known);
  v.fill.style.width = full ? "100%" : known ? `${Math.max(0, Math.min(1, p!.value!)) * 100}%` : "";
  const button = (a: { id: string; label: string; icon?: string }) => {
    const b = document.createElement("button");
    const icon = a.icon && ICONS[a.icon];
    if (icon) {
      b.className = "icon";
      b.innerHTML = icon;
      b.title = a.label;
      b.setAttribute("aria-label", a.label);
    } else {
      b.textContent = a.label;
    }
    b.onclick = () => {
      v.menu.classList.remove("open");
      hooks.action(a.id);
    };
    return b;
  };
  v.buttons.replaceChildren(...(card.actions ?? []).map(button));
  renderSliders(v, card, hooks);
  v.actions.style.display = card.actions?.length || card.sliders?.length ? "" : "none";
  // × : le `close` du plugin s'il en a un, sinon le « Fermer » du cœur.
  const close = card.menu?.find((m) => m.id === "close");
  v.close.title = close?.label ?? t("button-close");
  v.close.setAttribute("aria-label", v.close.title);
  v.close.onclick = () => {
    v.menu.classList.remove("open");
    if (close) hooks.action(close.id);
    else hooks.dismiss();
  };
  v.gear.title = t("card-options");
  v.gear.setAttribute("aria-label", v.gear.title);
  v.kbd.title = t("card-keyboard");
  v.kbd.setAttribute("aria-label", v.kbd.title);
  // L'engrenage : le reste du menu du plugin, puis les modes du cœur.
  const items: HTMLElement[] = (card.menu ?? []).filter((m) => m.id !== "close").map(button);
  const modes = hooks.modes();
  if (items.length && modes.length) items.push(el("sep"));
  items.push(...modes);
  v.menu.replaceChildren(...items);
  v.gear.style.display = items.length ? "" : "none";
  v.el.classList.toggle("has-gear", items.length > 0);
  if (!items.length) v.menu.classList.remove("open");
}

/** Les modes de l'engrenage, cochés comme dans le menu de l'avatar : l'affichage (si `display`
 *  est donné), puis la place (si `placement` l'est), séparés par un trait. */
export function modeItems(o: { display?: Display; placement?: Placement; onDisplay(d: Display): void; onPlacement(p: Placement): void }) {
  const items: HTMLElement[] = [];
  const check = <T,>(value: T, current: T, label: string, pick: (v: T) => void) => {
    const b = document.createElement("button");
    const mark = el("check", "span");
    mark.textContent = value === current ? "✓" : "";
    b.append(mark, label);
    b.onclick = () => pick(value);
    items.push(b);
  };
  if (o.display) {
    const displays: [Display, string][] = [
      ["always", t("card-display-always")],
      ["events", t("card-display-events")],
      ["hidden", t("card-display-hidden")],
    ];
    for (const [d, label] of displays) check(d, o.display, label, o.onDisplay);
  }
  if (o.placement) {
    if (items.length) items.push(el("sep"));
    const placements: [Placement, string][] = [
      ["mini", t("card-placement-mini")],
      ["normal", t("card-placement-normal")],
      ["on_top", t("card-placement-on-top")],
    ];
    for (const [p, label] of placements) check(p, o.placement, label, o.onPlacement);
  }
  return items;
}

/** Adresse de la page d'une carte web ; `null` : pas de page, ou une adresse refusée (autre chose
 *  que `http(s)`, ou une page de Pooka lui-même, qui aurait alors la main sur le cœur). */
export function webUrl(web: Web | undefined): string | null {
  try {
    const url = new URL(web?.url ?? "");
    return (url.protocol === "http:" || url.protocol === "https:") && url.origin !== location.origin ? url.href : null;
  } catch {
    return null;
  }
}

/** Le cadre d'une carte web : sa place tout de suite, sa page quand la carte est visible. */
function renderWeb(v: View, card: LiveCard, hooks: Hooks) {
  const url = webUrl(card.web);
  v.el.classList.toggle("web", !!url);
  v.kbd.style.display = url && hooks.keyboard ? "" : "none";
  if (!url) {
    v.frame?.remove();
    v.frame = null;
    return;
  }
  v.webbox.style.height = hooks.webHeight ? `${hooks.webHeight(card.web!)}px` : "";
  if (v.el.classList.contains("visible")) loadWeb(v, card);
}

/** Charge la page de la carte, ou la recharge si son adresse ou son `key` a changé. */
export function loadWeb(v: View, card: LiveCard) {
  const url = webUrl(card.web);
  if (!url) return;
  const stamp = `${url}\n${card.web!.key ?? ""}`;
  if (!v.frame) {
    v.frame = document.createElement("iframe");
    v.frame.setAttribute("sandbox", SANDBOX);
    v.frame.referrerPolicy = "no-referrer";
    v.webbox.append(v.frame);
  }
  if (v.frame.dataset.stamp !== stamp) {
    v.frame.dataset.stamp = stamp;
    v.frame.title = card.title ?? "";
    v.frame.src = url;
  }
}

/** Curseur tenu : un seul à la fois, comme le pointeur. */
let gripped: { input: HTMLInputElement; since: number; hooks: Pick<Hooks, "grip"> } | null = null;

/** L'utilisateur tient ce curseur (ou le bouge encore) : voir `sliding`. */
export function grip(input: HTMLInputElement, hooks: Pick<Hooks, "grip"> = {}) {
  gripped = { input, since: Date.now(), hooks };
  hooks.grip?.();
}

/** Un curseur est tenu : la fenêtre garde la souris (`updateClickThrough` de main.ts), même hors
 *  de la carte, jusqu'à ce qu'on le lâche. */
export function sliding() {
  return !!gripped && Date.now() - gripped.since < GRIP_MS;
}

function release() {
  if (!gripped) return;
  const { input, hooks } = gripped;
  input.dataset.until = String(Date.now() + HOLD_MS);
  gripped = null;
  hooks.grip?.();
}
window.addEventListener("pointerup", release);
window.addEventListener("pointercancel", release);

/** Les curseurs de la carte, mis à jour sur place : celui qu'on tient, ou qu'on vient de lâcher le
 *  temps que le plugin renvoie le nouvel état (`HOLD_MS`), garde sa position. */
function renderSliders(v: View, card: LiveCard, hooks: Hooks) {
  const rows = new Map([...v.sliders.children].map((row) => [(row as HTMLElement).dataset.id, row as HTMLElement]));
  const wanted = (card.sliders ?? []).map((w) => {
    const row = rows.get(w.id) ?? slider(w.id, hooks);
    const input = row.querySelector("input")!;
    input.min = String(w.min ?? 0);
    input.max = String(w.max ?? 100);
    input.step = String(w.step ?? 1);
    const held = (gripped?.input === input && sliding()) || Number(input.dataset.until ?? 0) > Date.now();
    if (!held) input.value = String(w.value);
    input.dataset.unit = w.unit ?? "";
    fill(input);
    row.querySelector(".slabel")!.textContent = w.label ?? "";
    return row;
  });
  // Seulement si la liste change : déplacer le curseur qu'on tient le lâcherait.
  const current = [...v.sliders.children];
  if (wanted.length !== current.length || wanted.some((row, i) => current[i] !== row)) v.sliders.replaceChildren(...wanted);
}

/** Partie remplie du rail, jusqu'au bouton (`--fill` dans style.css), et la valeur affichée
 *  après le curseur s'il a une unité. */
function fill(input: HTMLInputElement) {
  const [min, max] = [Number(input.min), Number(input.max)];
  const part = max > min ? (Number(input.value) - min) / (max - min) : 0;
  input.style.setProperty("--fill", `${part * 100}%`);
  const unit = input.dataset.unit;
  input.nextElementSibling!.textContent = unit ? `${Number(input.value).toLocaleString(document.documentElement.lang)}${unit}` : "";
}

function slider(id: string, hooks: Hooks) {
  const row = el("slider", "label");
  row.dataset.id = id;
  const input = Object.assign(document.createElement("input"), { type: "range" });
  input.oninput = () => fill(input);
  input.onpointerdown = () => grip(input, hooks);
  input.onchange = () => {
    input.dataset.until = String(Date.now() + HOLD_MS);
    hooks.action(id, Number(input.value));
  };
  row.append(el("slabel", "span"), input, el("svalue", "span"));
  return row;
}
