// Fenêtre du terminal : xterm.js affiche le pseudo-terminal du plugin qui fournit `terminal`
// (voir terminal.rs). Ses touches et sa taille lui reviennent par le cœur. À l'ouverture, ce
// qui a été écrit avant est rejoué ; les morceaux sont numérotés pour n'en afficher aucun deux fois.
// La barre de titre est celle de la page : on y choisit le mode (normal, mini, dock).
import "@xterm/xterm/css/xterm.css";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import { initI18n } from "./i18n";

type Mode = "normal" | "mini" | "dock";

/** Morceau de sortie du terminal : numéro et octets en base64. */
type Chunk = [number, string];

const el = document.getElementById("term")!;
const term = new Terminal({
  fontFamily: '"Cascadia Mono", Consolas, monospace',
  fontSize: 14,
  cursorBlink: true,
  scrollback: 5000,
  theme: { background: "#1e1f24" },
});
/** Taille du texte selon le mode : plus petite dans la fenêtre mini. */
const FONT = { normal: 14, mini: 12, dock: 14 };
const fit = new FitAddon();
term.loadAddon(fit);
term.open(el);

const bytes = (b64: string) => Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));

/** Dernier morceau affiché ; `null` tant que le rejeu n'est pas fini (les nouveaux attendent). */
let last: number | null = null;
const waiting: Chunk[] = [];

function write([seq, data]: Chunk) {
  if (last !== null && seq <= last) return;
  last = seq;
  term.write(bytes(data));
}

function resize() {
  fit.fit();
  invoke("terminal_resize", { cols: term.cols, rows: term.rows });
}

// Ctrl+C (Cmd+C sous macOS) copie quand du texte est sélectionné ; sinon Ctrl+C interrompt, comme
// d'habitude.
term.attachCustomKeyEventHandler((e) => {
  if (e.type === "keydown" && (e.ctrlKey || e.metaKey) && e.key === "c" && term.hasSelection()) {
    navigator.clipboard.writeText(term.getSelection());
    term.clearSelection();
    return false;
  }
  return true;
});

const win = getCurrentWindow();
let mode: Mode = "normal";

function setMode(m: Mode) {
  mode = m;
  document.body.dataset.mode = m;
  for (const b of document.querySelectorAll<HTMLButtonElement>("#modes button")) b.setAttribute("aria-pressed", String(b.dataset.mode === m));
  term.options.fontSize = FONT[m];
  resize();
}

/** Barre de titre : glisser déplace la fenêtre (en mini, l'avatar suit), sauf le panneau du bas,
 *  collé à sa place ; double-clic agrandit en mode normal. */
function titleBar() {
  const bar = document.getElementById("titlebar")!;
  bar.addEventListener("mousedown", (e) => {
    if (e.button !== 0 || (e.target as HTMLElement).closest("button") || mode === "dock") return;
    if (e.detail === 2) {
      if (mode === "normal") win.toggleMaximize();
      return;
    }
    win.startDragging();
  });
  for (const b of document.querySelectorAll<HTMLButtonElement>("#modes button")) {
    b.onclick = () => invoke("terminal_set_mode", { mode: b.dataset.mode });
  }
  document.getElementById("minimize")!.onclick = () => win.minimize();
  document.getElementById("maximize")!.onclick = () => win.toggleMaximize();
  document.getElementById("close")!.onclick = () => invoke("terminal_hide");
  document.getElementById("edge")!.addEventListener("mousedown", (e) => {
    if (e.button === 0) win.startResizeDragging("North");
  });
  // Les clics sur la barre ne prennent pas le clavier au terminal.
  bar.addEventListener("mouseup", () => term.focus());
}

async function main() {
  await initI18n();
  titleBar();
  setMode(await invoke<Mode>("terminal_mode"));
  await listen<Mode>("terminal_mode", (e) => setMode(e.payload));
  await listen<Chunk>("term_data", (e) => (last === null ? waiting.push(e.payload) : write(e.payload)));
  const replay = await invoke<Chunk[]>("terminal_replay");
  last = -1;
  [...replay, ...waiting].forEach(write);
  term.onData((data) => invoke("terminal_input", { data }));
  new ResizeObserver(resize).observe(el);
  resize();
  term.focus();
}

main();
