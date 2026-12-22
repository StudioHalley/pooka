// Carte détachée : une carte vivante de plugin dans sa propre fenêtre (créée par cards.rs), en
// mode « Normal » ou « Au premier plan ». La page de l'avatar (live.ts) décide toujours quand elle
// se montre ; ici, on la dessine (cardview.ts) et on renvoie les clics : boutons et curseurs au
// plugin, directement ; le × et les modes de l'engrenage à live.ts (événement `card_command`).
// La fenêtre prend la taille de la carte, et grandit le temps que le menu de l'engrenage est
// ouvert. Une carte web, elle, se redimensionne à la main (coin en bas à droite) et sa page suit ;
// sa fenêtre a le clavier comme toute autre, sans bouton clavier.
// On la déplace en la tirant par n'importe quel endroit qui n'est pas un bouton, un curseur ou la
// page web ; cards.rs retient sa place et sa taille.
import { invoke } from "@tauri-apps/api/core";
import { emitTo, listen } from "@tauri-apps/api/event";
import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";
import { createView, Display, Hooks, LiveCard, loadWeb, modeItems, Placement, renderView, webUrl } from "./cardview";
import { initI18n, onLocaleChange } from "./i18n";

type Saved = { mode?: Placement };

const win = getCurrentWindow();
/** `plugin/carte`, en hexadécimal dans l'étiquette de la fenêtre (`card-…`, voir cards.rs). */
const key = new TextDecoder().decode(new Uint8Array((win.label.replace(/^card-/, "").match(/../g) ?? []).map((b) => parseInt(b, 16))));
let plugin = "";
let card: LiveCard | null = null;
let display: Display | undefined;
let placement: Placement = "normal";
let lastSize = "";

function command(command: string, value?: string) {
  emitTo("avatar", "card_command", { key, command, value });
}

const hooks: Hooks = {
  action: (id, value) => {
    if (!card) return;
    // Carte de la ligne de commande (un agent) : un bouton la ferme, comme dans la pile.
    if (plugin === "cli") command("close");
    else invoke("plugin_action", { plugin, card: card.id, action: id, value });
  },
  dismiss: () => command("close"),
  modes: () =>
    modeItems({
      display: card?.display ? (display ?? card.display) : undefined,
      placement,
      onDisplay: (mode) => {
        display = mode;
        command("display", mode);
        draw();
      },
      onPlacement: (mode) => {
        placement = mode;
        command("placement", mode);
        draw();
      },
    }),
};

const view = createView(hooks);
document.body.append(view.el);
const grip = document.createElement("div");
grip.className = "grip";
grip.onpointerdown = (e) => {
  e.preventDefault();
  win.startResizeDragging("SouthEast");
};
view.el.append(grip);

function draw() {
  if (!card) return;
  view.el.classList.add("visible");
  renderView(view, card, hooks);
  loadWeb(view, card);
  fit();
}

/** La fenêtre à la taille de la carte (et de son menu ouvert) ; une carte web garde la sienne
 *  (donnée par cards.rs à la création, puis celle qu'on lui donne à la main). */
function fit() {
  if (!card || webUrl(card.web)) return;
  const r = view.el.getBoundingClientRect();
  let [w, h] = [r.right, r.bottom];
  if (view.menu.classList.contains("open")) {
    const m = view.menu.getBoundingClientRect();
    [w, h] = [Math.max(w, m.right + 4), Math.max(h, m.bottom + 4)];
  }
  const size = `${Math.ceil(w)}x${Math.ceil(h)}`;
  if (size === lastSize) return;
  lastSize = size;
  win.setSize(new LogicalSize(Math.ceil(w), Math.ceil(h)));
}

new ResizeObserver(fit).observe(view.el);
new MutationObserver(fit).observe(view.menu, { attributes: true, attributeFilter: ["class"] });

// Tirer la carte déplace la fenêtre, sauf sur ce qui se clique ou se règle.
view.el.addEventListener("mousedown", (e) => {
  if (e.button === 0 && !(e.target as Element).closest("button, input, label, iframe, .menu, .grip")) win.startDragging();
});

async function start() {
  await initI18n();
  onLocaleChange(draw);
  const displays = await invoke<Record<string, Display>>("card_displays");
  const saved = (await invoke<Record<string, Saved>>("card_windows"))[key] ?? {};
  display = displays[key];
  placement = saved.mode ?? "normal";
  await listen<{ plugin: string; card: LiveCard }>("plugin_card", (e) => {
    if (`${e.payload.plugin}/${e.payload.card.id}` !== key || e.payload.card.remove) return;
    plugin = e.payload.plugin;
    card = e.payload.card;
    draw();
  });
  // Changé ailleurs (l'engrenage de cette fenêtre, ou live.ts) : on se remet à jour.
  await listen<{ mode: Placement }>("card_window_mode", (e) => {
    placement = e.payload.mode;
    draw();
  });
  const last = await invoke<{ plugin: string; card: LiveCard } | null>("card_get", { card: key });
  if (last && !card) {
    plugin = last.plugin;
    card = last.card;
    draw();
  }
}

start();
