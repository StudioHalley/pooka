// Fenêtre du terminal : xterm.js affiche les pseudo-terminaux du plugin qui fournit `terminal`
// (voir terminal.rs), un par onglet. Leurs touches et leur taille leur reviennent par le cœur. À
// l'ouverture, ce qui a été écrit avant est rejoué ; les morceaux sont numérotés pour n'en afficher
// aucun deux fois.
// La barre de titre est celle de la page : on y choisit l'onglet (les terminaux, + pour en ouvrir
// un, le chat) et le mode (normal, mini, dock).
// Ouverte dans un navigateur (`npm run dev`, sans le cœur), la page est un aperçu : pas de shell,
// et le chat prend un connecteur de démonstration.
import "@xterm/xterm/css/xterm.css";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import { focusChat, initChat, setChatMode, startWith } from "./chat";
import { tauriBackend } from "./chat-tauri";
import { initI18n, onLocaleChange, t } from "./i18n";

type Mode = "normal" | "mini" | "dock";
/** Onglet ouvert : le chat, ou un terminal par son numéro. */
type Tab = "chat" | number;

/** Genre d'onglet retenu d'une ouverture à l'autre (`terminal` ou `chat`). */
const TAB_KEY = "pooka-terminal-tab";
/** Le premier terminal : toujours là, il reçoit les commandes du menu. */
const MAIN = 1;
const tauri = isTauri();

/** Morceau de sortie : numéro du terminal, numéro du morceau, octets en base64. */
type Chunk = [number, number, string];

/** Taille du texte selon le mode : plus petite dans la fenêtre mini. */
const FONT = { normal: 14, mini: 12, dock: 14 };

interface Shell {
  id: number;
  el: HTMLDivElement;
  term: Terminal;
  fit: FitAddon;
  /** xterm s'ouvre la première fois qu'on le montre : caché, il ne peut pas mesurer ses lettres. */
  opened: boolean;
  /** Dernier morceau affiché. */
  last: number;
}

const host = document.getElementById("term")!;
const tabs = document.getElementById("tabs")!;
const newButton = document.getElementById("term-new")!;
/** Les terminaux, dans l'ordre de leurs onglets (leur numéro croît). */
const shells = new Map<number, Shell>();
/** `false` tant que le rejeu n'est pas fini (les nouveaux morceaux attendent). */
let ready = false;
const waiting: Chunk[] = [];

const bytes = (b64: string) => Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));

const win = tauri ? getCurrentWindow() : null;
let mode: Mode = "normal";
let tab: Tab = MAIN;
/** Le dernier terminal regardé : celui du menu « Terminal ». */
let current = MAIN;

function addShell(id: number): Shell {
  const el = document.createElement("div");
  el.hidden = true;
  host.append(el);
  const term = new Terminal({
    fontFamily: '"Cascadia Mono", Consolas, monospace',
    fontSize: FONT[mode],
    cursorBlink: true,
    scrollback: 5000,
    theme: { background: "#1e1f24" },
  });
  const fit = new FitAddon();
  term.loadAddon(fit);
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
  if (tauri) term.onData((data) => invoke("terminal_input", { id, data }));
  else term.write(`\x1b[90m[aperçu] terminal ${id} : pas de shell hors de pooka\x1b[0m\r\n`);
  const shell = { id, el, term, fit, opened: false, last: -1 };
  shells.set(id, shell);
  renderTabs();
  return shell;
}

function write([id, seq, data]: Chunk) {
  const shell = shells.get(id) ?? addShell(id);
  if (seq <= shell.last) return;
  shell.last = seq;
  shell.term.write(bytes(data));
}

/** Onglets des terminaux, avant le + : « Terminal » s'il est seul, sinon numérotés par leur rang. */
function renderTabs() {
  for (const old of tabs.querySelectorAll("[data-tab=terminal]")) old.remove();
  let rank = 0;
  for (const shell of shells.values()) {
    rank++;
    const b = document.createElement("button");
    b.type = "button";
    b.setAttribute("role", "tab");
    b.dataset.tab = "terminal";
    b.setAttribute("aria-selected", String(tab === shell.id));
    const label = document.createElement("span");
    label.textContent = shells.size === 1 ? t("tab-terminal") : t("tab-terminal-n", { n: rank });
    b.append(label);
    b.onclick = () => setTab(shell.id);
    if (shell.id !== MAIN) {
      const close = document.createElement("span");
      close.className = "close";
      close.title = t("tab-close-terminal");
      close.innerHTML = '<svg viewBox="0 0 10 10"><path d="M2 2l6 6M8 2l-6 6" /></svg>';
      close.onclick = (e) => (e.stopPropagation(), closeShell(shell.id));
      b.append(close);
      // Clic du milieu : ferme, comme les onglets d'un navigateur.
      b.addEventListener("auxclick", (e) => e.button === 1 && closeShell(shell.id));
    }
    tabs.insertBefore(b, newButton);
  }
}

async function newShell() {
  const id = tauri ? await invoke<number>("terminal_open") : Math.max(...shells.keys()) + 1;
  addShell(id);
  setTab(id);
}

function closeShell(id: number) {
  const shell = shells.get(id);
  if (!shell || id === MAIN) return;
  // L'onglet d'avant prend sa place.
  const ids = [...shells.keys()];
  const before = ids[ids.indexOf(id) - 1] ?? MAIN;
  shells.delete(id);
  shell.term.dispose();
  shell.el.remove();
  if (tauri) invoke("terminal_close", { id });
  if (current === id) current = before;
  if (tab === id) setTab(before);
  else renderTabs();
}

function setTab(next: Tab) {
  if (typeof next === "number" && !shells.has(next)) next = MAIN;
  tab = next;
  if (typeof next === "number") current = next;
  const kind = next === "chat" ? "chat" : "terminal";
  document.body.dataset.tab = kind;
  localStorage.setItem(TAB_KEY, kind);
  renderTabs();
  tabs.querySelector("[data-tab=chat]")!.setAttribute("aria-selected", String(next === "chat"));
  host.hidden = next === "chat";
  document.getElementById("chat")!.hidden = next !== "chat";
  for (const shell of shells.values()) shell.el.hidden = shell.id !== next;
  const shell = shells.get(current)!;
  if (next !== "chat" && !shell.opened) {
    shell.term.open(shell.el);
    shell.opened = true;
  }
  focusPane();
  resize();
}

function focusPane() {
  if (tab === "chat") focusChat();
  else shells.get(tab)?.term.focus();
}

function resize() {
  if (tab === "chat") return;
  const shell = shells.get(tab);
  if (!shell?.opened) return;
  shell.fit.fit();
  if (tauri) invoke("terminal_resize", { id: shell.id, cols: shell.term.cols, rows: shell.term.rows });
}

function setMode(m: Mode) {
  mode = m;
  document.body.dataset.mode = m;
  for (const b of document.querySelectorAll<HTMLButtonElement>("#modes button")) b.setAttribute("aria-pressed", String(b.dataset.mode === m));
  for (const shell of shells.values()) shell.term.options.fontSize = FONT[m];
  setChatMode(m);
  resize();
}

/** Barre de titre : glisser déplace la fenêtre (en mini, l'avatar suit), sauf le panneau du bas,
 *  collé à sa place ; double-clic agrandit en mode normal. */
function titleBar() {
  const bar = document.getElementById("titlebar")!;
  bar.addEventListener("mousedown", (e) => {
    if (e.button !== 0 || (e.target as HTMLElement).closest("button") || mode === "dock") return;
    if (e.detail === 2) {
      if (mode === "normal") win?.toggleMaximize();
      return;
    }
    win?.startDragging();
  });
  tabs.querySelector<HTMLButtonElement>("[data-tab=chat]")!.onclick = () => setTab("chat");
  newButton.onclick = newShell;
  for (const b of document.querySelectorAll<HTMLButtonElement>("#modes button")) {
    b.onclick = () => (tauri ? invoke("terminal_set_mode", { mode: b.dataset.mode }) : setMode(b.dataset.mode as Mode));
  }
  document.getElementById("minimize")!.onclick = () => win?.minimize();
  document.getElementById("maximize")!.onclick = () => win?.toggleMaximize();
  document.getElementById("close")!.onclick = () => tauri && invoke("terminal_hide");
  document.getElementById("edge")!.addEventListener("mousedown", (e) => {
    if (e.button === 0) win?.startResizeDragging("North");
  });
  // Les clics sur la barre ne prennent pas le clavier à l'onglet ouvert.
  bar.addEventListener("mouseup", focusPane);
}

// Un fichier lâché ailleurs que sur la discussion ne doit pas ouvrir le fichier à la place de la
// page (le chat, lui, prend ceux qu'on dépose sur lui).
for (const type of ["dragover", "drop"]) document.addEventListener(type, (e) => e.preventDefault());

/** Onglet demandé par le cœur : un terminal (0 : le dernier regardé). */
const showTerminal = (id: number) => setTab(id || current);

async function main() {
  await initI18n();
  onLocaleChange(renderTabs);
  titleBar();
  // Dans l'aperçu (navigateur), des discussions de démonstration.
  await initChat(tauri ? tauriBackend : (await import("./chat-demo")).demo);
  new ResizeObserver(resize).observe(host);
  const saved: Tab = localStorage.getItem(TAB_KEY) === "chat" ? "chat" : MAIN;
  if (!tauri) {
    addShell(MAIN);
    setMode("normal");
    setTab(saved);
    return;
  }
  setMode(await invoke<Mode>("terminal_mode"));
  await listen<Mode>("terminal_mode", (e) => setMode(e.payload));
  await listen<Chunk>("term_data", (e) => (ready ? write(e.payload) : waiting.push(e.payload)));
  const replay = await invoke<[number, [number, string][]][]>("terminal_replay");
  for (const [id, chunks] of replay) {
    addShell(id);
    for (const [seq, data] of chunks) write([id, seq, data]);
  }
  if (!shells.has(MAIN)) addShell(MAIN);
  ready = true;
  waiting.splice(0).forEach(write);
  setTab(saved);
  // Le menu « Terminal » (ou une commande du menu) montre un terminal ; l'élément de menu d'un
  // connecteur, l'onglet Chat, pour une discussion avec lui. Une demande faite avant que la page
  // écoute l'attend dans le cœur.
  const chatWith = (connector: string) => {
    setTab("chat");
    startWith(connector);
  };
  await listen<number>("terminal_show", (e) => (invoke("terminal_take_show"), showTerminal(e.payload)));
  await listen<{ connector: string }>("chat_show", (e) => (invoke("chat_take_show"), chatWith(e.payload.connector)));
  const terminal = await invoke<number | null>("terminal_take_show");
  if (terminal !== null) showTerminal(terminal);
  const asked = await invoke<string | null>("chat_take_show");
  if (asked) chatWith(asked);
}

main();
