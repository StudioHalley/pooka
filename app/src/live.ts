// Cartes vivantes des plugins : le cœur les affiche sans savoir ce qu'elles représentent.
// Un plugin les crée et les met à jour (événement `plugin_card`), et reçoit les clics sur leurs
// boutons (commande `plugin_action`). Une carte apparaît en fondu quand le plugin signale un
// événement, puis disparaît en fondu, sauf tant que la souris est dessus.
// Une carte qui déclare `display` a son mode d'affichage, choisi dans son engrenage et gardé dans
// state.json : « toujours affichée », « seulement aux événements », ou « ne pas afficher » (elle
// ne vient alors que si on l'ouvre depuis le menu du plugin). Ouverte depuis ce menu (`open`), une
// carte reste jusqu'à ce qu'on la ferme, quel que soit son mode.
// Sa place se choisit aussi dans l'engrenage, comme les modes du terminal, et se garde dans
// state.json (`card_windows`, voir cards.rs) : « Mini », dans la pile à côté de l'avatar ;
// « Normal » ou « Au premier plan », détachée dans sa propre fenêtre (cardwin.ts), qu'on pose où
// on veut. Ce module décide toujours quand elle se montre ; détachée, elle ne s'efface plus seule
// après un événement : elle reste jusqu'à ce qu'on la ferme.
// Une carte avec `progress` est une barre de progression, en forme compacte : elle reste tant que
// la tâche tourne, disparaît seule peu après `done`, et reste après `error` jusqu'à ce qu'on la
// ferme. Au plus `MAX_PROGRESS` barres, puis « + N autres ». Une barre reste dans la pile.
// En haut à droite, × ferme la carte : le `close` du menu du plugin s'il en a un, sinon le cœur la
// cache, sans prévenir le plugin, jusqu'à son prochain événement (morceau suivant…) ; une barre,
// jusqu'à ce que son état change (finie, en erreur). À sa gauche, un engrenage ouvre le reste du
// menu du plugin, puis les modes ; sans rien à y mettre, pas d'engrenage.
// Après les boutons, des curseurs (`sliders` : volume, luminosité…) : relâché, un curseur renvoie
// sa valeur au plugin (voir cardview.ts).
// Une carte avec `web` montre une page web (une mini appli) dans un cadre, sous son titre. La page
// n'est chargée qu'au premier affichage de la carte, puis reste chargée, même cachée. Elle est
// isolée (`sandbox`) : elle ne peut ni remplacer la page de l'avatar ni appeler le cœur. La souris
// y marche comme ailleurs ; le clavier, lui, ne vient que si on le demande (bouton clavier, à
// gauche de l'engrenage), parce que la fenêtre de l'avatar ne prend jamais le clavier d'elle-même :
// il revient à l'appli d'avant quand on reclique le bouton, et la carte le perd dès qu'on clique
// ailleurs. La pile s'élargit pour la carte web la plus large, tant que la fenêtre a la place.
import { invoke } from "@tauri-apps/api/core";
import { createView, Display, Hooks, LiveCard, loadWeb, modeItems, Placement, renderView, sliding, View, webUrl } from "./cardview";
import { t } from "./i18n";
import { placeLive } from "./layout";

export type { Display, LiveCard, Placement, Progress, Slider, Stat, Web } from "./cardview";
export { sliding } from "./cardview";

type Shown = {
  plugin: string;
  /** Dernière version de la carte reçue du plugin. */
  card: LiveCard;
  view: View;
  hooks: Hooks;
  timer: number;
  /** État de la barre au dernier affichage, pour réagir à sa fin. */
  state: string;
  /** Fermée par le « Fermer » du cœur : cachée jusqu'au prochain événement (voir `updateLive`). */
  dismissed: boolean;
  /** Ouverte depuis le menu du plugin : elle reste jusqu'à ce qu'on la ferme. */
  opened: boolean;
  /** Visible, dans la pile ou dans sa fenêtre. */
  visible: boolean;
  /** Retenue par « Ne pas déranger » : elle attend la fin du mode pour se montrer. */
  held: boolean;
  /** Montrée dans sa propre fenêtre : dans quel mode, et sous quel titre. */
  windowed: { mode: Placement; title: string; web: boolean } | null;
};

/** Temps d'affichage d'une carte après un événement, en mode « seulement aux événements ». */
const EVENT_MS = 8000;
/** Temps d'affichage d'une barre terminée. */
const DONE_MS = 4000;
/** Durée du fondu de sortie (voir `.live-card` dans style.css). */
const FADE_MS = 400;
/** Barres de progression affichées à la fois ; les suivantes sont résumées. */
const MAX_PROGRESS = 4;
/** Largeur de la pile (voir `#live` dans style.css), et marges d'une carte autour de son cadre. */
const ZONE = 300;
const CARD_PAD = 20;
/** Cadre d'une carte web : taille par défaut, et hauteur minimale. */
const WEB_WIDTH = ZONE - CARD_PAD;
const WEB_HEIGHT = 200;
const WEB_MIN = 60;
/** Place du titre d'une carte web au-dessus de son cadre. */
const WEB_HEAD = 36;
/** La carte web qui a le clavier le perd quand la fenêtre de l'avatar n'est plus devant : vérifié
 *  à ce rythme (la page, d'une autre origine, ne dit rien de son focus). */
const TYPING_MS = 500;

const zone = document.getElementById("live")!;
/** Résumé des barres en trop, toujours au bout de la pile (loin de l'avatar). */
const more = document.createElement("div");
more.className = "live-more";
const shown = new Map<string, Shown>();
/** Modes choisis dans l'engrenage, par `plugin/carte` (state.json). */
let displays: Record<string, Display> = {};
/** Places choisies dans l'engrenage, par `plugin/carte` ; absente : `mini`. */
let placements: Record<string, Placement> = {};
let cursor = { x: -1, y: -1 };
/** Appelée quand ce qui est visible change (pour le clic à travers). */
let changed = () => {};
/** Appelée quand une barre en cours se termine ou échoue (l'avatar réagit). */
let finished: (state: "done" | "error") => void = () => {};
/** Appelée quand l'utilisateur clique un bouton d'une carte de la ligne de commande, ou la ferme
 *  sans cliquer (`null`) : main.ts écrit la réponse de l'agent (`card_result`). */
let cliChoice: (id: string, choice: string | null) => void = () => {};

export function initLive(
  onChange: () => void,
  chosen: Record<string, Display>,
  windows: Record<string, { mode?: Placement }>,
  onFinish: (state: "done" | "error") => void,
  onCliChoice: (id: string, choice: string | null) => void = () => {},
) {
  changed = onChange;
  displays = chosen;
  placements = {};
  for (const [key, w] of Object.entries(windows)) if (w.mode === "normal" || w.mode === "on_top") placements[key] = w.mode;
  finished = onFinish;
  cliChoice = onCliChoice;
}

/** La fenêtre a bougé : la pile change de côté si besoin. */
export function repositionLive() {
  placeLive(zone);
}

export function setCursor(x: number, y: number) {
  cursor = { x, y };
}

/** Mode d'une carte : celui choisi dans son engrenage, sinon celui proposé par le plugin ; sans
 *  `display`, seulement aux événements. */
function display(key: string, s: Shown): Display {
  return s.card.display ? (displays[key] ?? s.card.display) : "events";
}

/** Place d'une carte ; une barre de progression reste dans la pile. */
function placement(key: string, s: Shown): Placement {
  return s.card.progress ? "mini" : (placements[key] ?? "mini");
}

/** La carte s'efface seule après un événement (dans la pile seulement). */
function fades(key: string, s: Shown) {
  return !s.opened && placement(key, s) === "mini" && display(key, s) === "events";
}

/** `open` : la carte est ouverte depuis le menu du plugin (elle se montre quel que soit son mode).
 *  `quiet` (« Ne pas déranger ») : à jour, mais elle ne se montre pas si elle ne l'est pas déjà ;
 *  voir `releaseHeld`. */
export function updateLive(plugin: string, card: LiveCard, event: boolean, open = false, quiet = false) {
  const key = `${plugin}/${card.id}`;
  let s = shown.get(key);
  if (card.remove) {
    if (s) hide(key, s, true);
    return;
  }
  if (!s) {
    const hooks: Hooks = {
      action: (id, value) => {
        const s = shown.get(key);
        if (!s) return;
        // Carte de la ligne de commande (un agent) : un bouton la ferme, en donnant son libellé à
        // `card_result`, comme une carte simple.
        if (plugin === "cli") {
          cliChoice(s.card.id, id ?? "");
          dismiss(key, s);
          return;
        }
        invoke("plugin_action", { plugin, card: s.card.id, action: id, value });
        // On s'en sert : elle reste le temps d'un nouvel événement.
        if (!s.card.progress && fades(key, s)) scheduleHide(key, s);
      },
      dismiss: () => {
        const s = shown.get(key);
        if (!s) return;
        // Fermée sans bouton : pas de réponse (une carte de la ligne de commande le dit à l'agent).
        if (plugin === "cli") cliChoice(s.card.id, null);
        dismiss(key, s);
      },
      modes: () => {
        const s = shown.get(key);
        if (!s || s.card.progress) return [];
        return modeItems({
          display: s.card.display ? display(key, s) : undefined,
          // Carte de la ligne de commande : elle reste dans la pile (rien ne l'envoie à une
          // fenêtre détachée, qui ne reçoit que les `plugin_card` de Rust).
          placement: plugin === "cli" ? undefined : placement(key, s),
          onDisplay: (mode) => setDisplay(key, s, mode),
          onPlacement: (mode) => setPlacement(key, s, mode),
        });
      },
      keyboard: () => toggleTyping(key),
      webHeight: (web) => Math.max(WEB_MIN, Math.min(web.height ?? WEB_HEIGHT, innerHeight - 140)),
      grip: () => changed(),
    };
    const view = createView(hooks);
    zone.appendChild(view.el);
    s = { plugin, card, view, hooks, timer: 0, state: "", dismissed: false, opened: false, visible: false, held: false, windowed: null };
    shown.set(key, s);
  }
  s.card = card;
  render(key, s);
  const state = card.progress && (card.progress.state ?? "running");
  // Seulement une barre vue en cours : pas de réaction aux tâches déjà finies qu'un plugin
  // republie à son lancement.
  if (s.state === "running" && (state === "done" || state === "error")) finished(state);
  // Une carte fermée revient au prochain événement, ou quand on l'ouvre ; une barre, quand son
  // état change.
  if (s.dismissed && (state ? state !== s.state : event || open)) s.dismissed = false;
  s.state = state ?? "";
  if (s.dismissed) return;
  if (quiet && !s.visible) {
    s.held = true;
    // Elle devait rester jusqu'à ce qu'on la ferme : elle se montrera à la fin du mode.
    if (open) s.opened = true;
    if (state === "done") hide(key, s, true);
    return;
  }
  if (state) {
    show(key, s);
    clearTimeout(s.timer);
    if (state === "done") s.timer = window.setTimeout(() => hide(key, s, true), DONE_MS);
  } else if (open) {
    s.opened = true;
    clearTimeout(s.timer);
    show(key, s);
  } else if (!s.opened) {
    const mode = display(key, s);
    if (mode === "always") show(key, s);
    else if (mode === "events" && event) {
      show(key, s);
      scheduleHide(key, s);
    }
  }
  // Déjà dans sa fenêtre : elle suit son titre (`show` ne refait rien si rien n'a changé).
  if (s.visible && s.windowed) show(key, s);
  cap();
}

function render(key: string, s: Shown) {
  renderView(s.view, s.card, s.hooks);
  if (typing === key && !webUrl(s.card.web)) endTyping(true);
}

/** Commande d'une carte détachée (événement `card_command` de cardwin.ts) : son ×, ou un mode
 *  choisi dans son engrenage. */
export function cardCommand(key: string, command: string, value?: string) {
  const s = shown.get(key);
  if (!s) return;
  if (command === "close") dismiss(key, s);
  else if (command === "display" && (value === "always" || value === "events" || value === "hidden")) setDisplay(key, s, value);
  else if (command === "placement" && (value === "mini" || value === "normal" || value === "on_top")) setPlacement(key, s, value);
}

/** La pile prend la largeur de sa carte web visible la plus large, sans dépasser la place qu'il y
 *  a dans la fenêtre à côté de l'avatar (il est au milieu). */
function fit() {
  const avatar = document.getElementById("avatar")!.getBoundingClientRect();
  const room = Math.max(ZONE, Math.floor((innerWidth - avatar.width) / 2) - 16);
  const wanted = [...shown.values()].filter((s) => s.view.el.classList.contains("visible") && webUrl(s.card.web)).map((s) => (s.card.web!.width ?? WEB_WIDTH) + CARD_PAD);
  zone.style.width = `${Math.min(room, Math.max(ZONE, ...wanted))}px`;
}

/** Carte web qui a le clavier (sa clé), et la vérification qui va avec. */
let typing: string | null = null;
let typingTimer = 0;

/** Bouton clavier d'une carte web : le clavier vient à sa page, ou retourne d'où il venait. */
async function toggleTyping(key: string) {
  if (typing === key) return endTyping(true);
  if (typing) endTyping(false);
  const s = shown.get(key);
  if (!s?.view.frame) return;
  typing = key;
  s.view.kbd.classList.add("on");
  await invoke("input_focus");
  s.view.frame.focus();
  clearInterval(typingTimer);
  // Clic dans une autre fenêtre : le cœur rend l'avatar insensible au clavier (`input_blur`).
  typingTimer = window.setInterval(async () => {
    if (typing && !(await invoke<boolean>("input_blur"))) endTyping(false);
  }, TYPING_MS);
}

/** Fin de la saisie dans une carte web. `restore` : le clavier retourne à la fenêtre d'avant. */
function endTyping(restore: boolean) {
  const s = typing ? shown.get(typing) : undefined;
  typing = null;
  clearInterval(typingTimer);
  s?.view.kbd.classList.remove("on");
  s?.view.frame?.blur();
  if (restore) invoke("input_end");
}

/** Mode choisi dans l'engrenage : gardé (state.json) et appliqué tout de suite. */
function setDisplay(key: string, s: Shown, mode: Display) {
  displays[key] = mode;
  invoke("set_card_display", { card: key, display: mode });
  s.opened = false;
  clearTimeout(s.timer);
  render(key, s);
  if (mode === "always") show(key, s);
  else if (mode === "events") scheduleHide(key, s);
  else hide(key, s, false);
}

/** Place choisie dans l'engrenage : gardée (state.json), et la carte visible change de place. */
function setPlacement(key: string, s: Shown, mode: Placement) {
  if (mode === "mini") delete placements[key];
  else placements[key] = mode;
  invoke("card_set_placement", { card: key, mode });
  render(key, s);
  if (!s.visible) return;
  show(key, s);
  // Revenue dans la pile, elle s'efface de nouveau après un moment.
  if (fades(key, s)) scheduleHide(key, s);
}

/** « Fermer » du cœur : la carte est cachée, sans prévenir le plugin, jusqu'à son prochain
 *  événement (voir `updateLive`). */
function dismiss(key: string, s: Shown) {
  s.dismissed = true;
  s.opened = false;
  hide(key, s, false);
}

/** Montre la carte à sa place : dans la pile, ou dans sa fenêtre (cards.rs la crée au besoin). */
function show(key: string, s: Shown) {
  s.visible = true;
  s.held = false;
  const mode = placement(key, s);
  if (mode === "mini") {
    if (s.windowed) {
      s.windowed = null;
      invoke("card_window_hide", { card: key });
    }
    s.view.el.classList.add("visible");
    loadWeb(s.view, s.card);
  } else {
    if (typing === key) endTyping(true);
    s.view.el.classList.remove("visible");
    s.view.menu.classList.remove("open");
    const web = webUrl(s.card.web) ? s.card.web! : null;
    const wanted = { mode, title: s.card.title ?? "", web: !!web };
    const w = s.windowed;
    if (!w || w.mode !== wanted.mode || w.title !== wanted.title || w.web !== wanted.web) {
      s.windowed = wanted;
      // Taille à la création, en pixels CSS : celle d'une carte web, sinon une carte que sa page
      // ajuste aussitôt (cardwin.ts).
      const size = web ? [(web.width ?? WEB_WIDTH) + CARD_PAD, (web.height ?? WEB_HEIGHT) + CARD_PAD + WEB_HEAD] : [ZONE, 120];
      invoke("card_window_show", { card: key, ...wanted, width: size[0], height: size[1] });
    }
  }
  fit();
  placeLive(zone);
  changed();
}

/** Au-delà de `MAX_PROGRESS` barres visibles, les plus récentes attendent leur tour. */
function cap() {
  const bars = [...shown.values()].filter((s) => s.view.el.classList.contains("compact") && s.view.el.classList.contains("visible"));
  bars.forEach((s, i) => s.view.el.classList.toggle("over", i >= MAX_PROGRESS));
  const extra = bars.length - MAX_PROGRESS;
  more.textContent = extra > 0 ? t("live-more", { count: extra }) : "";
  more.classList.toggle("visible", extra > 0);
  zone.appendChild(more);
}

/** Fondu de sortie après `EVENT_MS`, reporté tant que la souris est sur la carte. */
function scheduleHide(key: string, s: Shown) {
  clearTimeout(s.timer);
  s.timer = window.setTimeout(() => {
    if (!fades(key, s)) return;
    const r = s.view.el.getBoundingClientRect();
    const over = cursor.x >= r.left && cursor.x <= r.right && cursor.y >= r.top && cursor.y <= r.bottom;
    if (over || sliding()) scheduleHide(key, s);
    else hide(key, s, false);
  }, EVENT_MS);
}

function hide(key: string, s: Shown, remove: boolean) {
  clearTimeout(s.timer);
  if (typing === key) endTyping(true);
  s.visible = false;
  s.view.el.classList.remove("visible");
  s.view.menu.classList.remove("open");
  if (s.windowed) {
    s.windowed = null;
    invoke("card_window_hide", { card: key });
  }
  fit();
  placeLive(zone);
  if (remove) {
    shown.delete(key);
    window.setTimeout(() => s.view.el.remove(), FADE_MS);
  }
  cap();
  changed();
}

/** Fin de « Ne pas déranger » : les cartes des agents, les barres en cours et les cartes toujours
 *  affichées ou à garder (`open`), retenues, se montrent. Les autres n'étaient qu'une annonce : elles sont au résumé. */
export function releaseHeld() {
  shown.forEach((s, key) => {
    if (!s.held) return;
    s.held = false;
    if (!s.dismissed && (s.plugin === "cli" || s.card.progress || s.opened || display(key, s) === "always")) show(key, s);
  });
  cap();
}

/** Le plugin s'est arrêté : ses cartes disparaissent. */
export function pluginGone(plugin: string) {
  shown.forEach((s, key) => s.plugin === plugin && hide(key, s, true));
}
