// Fenêtre du journal : les événements de contexte qui passent par le cœur (voir events.rs), un
// par ligne, les plus récents en bas. À l'ouverture, ceux gardés par le cœur sont rejoués ; les
// numéros évitent d'en afficher un deux fois. Le filtre cherche dans toute la ligne.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { initI18n, onLocaleChange, t } from "./i18n";
import { ICONS } from "./icons";

type Event = { seq: number; v: number; time: number; source: string; type: string; data: unknown };

/** Lignes gardées dans la fenêtre, comme dans le cœur. */
const KEEP = 2000;

const log = document.getElementById("log")!;
const filter = document.getElementById("filter") as HTMLInputElement;
const pause = document.getElementById("pause") as HTMLButtonElement;
const count = document.getElementById("count")!;
const pin = document.getElementById("pin") as HTMLButtonElement;
/** Le journal reste-t-il au premier plan : choix gardé par la page, d'une ouverture à l'autre. */
const PIN_KEY = "pooka.journal.pinned";

const events: Event[] = [];
/** Dernier événement reçu ; `null` tant que le rejeu n'est pas fini (les nouveaux attendent). */
let last: number | null = null;
const waiting: Event[] = [];
let paused = false;
/** Reçus pendant la pause, affichés à la reprise. */
let held = 0;

/** Sans accents ni majuscules, pour le filtre. */
const fold = (s: string) => s.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase();

const pad = (n: number, w = 2) => String(n).padStart(w, "0");
function clock(ms: number) {
  const d = new Date(ms);
  return `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}.${pad(d.getMilliseconds(), 3)}`;
}

/** Source courte : `pooka-plugin-context` → `context`. */
const short = (source: string) => source.replace(/^pooka-plugin-/, "");

/** Données d'un objet en `clé=valeur`, le reste en JSON. */
function details(data: unknown) {
  if (data && typeof data === "object" && !Array.isArray(data)) {
    return Object.entries(data)
      .map(([k, v]) => `${k}=${JSON.stringify(v)}`)
      .join("  ");
  }
  return data === null || data === undefined ? "" : JSON.stringify(data);
}

const text = (e: Event) => `${short(e.source)} ${e.type} ${details(e.data)}`;

function matches(e: Event) {
  const words = fold(filter.value).split(/\s+/).filter(Boolean);
  const line = fold(text(e));
  return words.every((w) => line.includes(w));
}

const COPY_ICON = ICONS.copy;
const DONE_ICON = ICONS.done;

/** Bouton qui copie les données de l'événement (JSON indenté) dans le presse-papiers. */
function copyButton(e: Event) {
  const button = Object.assign(document.createElement("button"), { className: "copy", type: "button", title: t("journal-copy"), innerHTML: COPY_ICON });
  button.addEventListener("click", async () => {
    await navigator.clipboard.writeText(JSON.stringify(e.data, null, 2));
    button.innerHTML = DONE_ICON;
    button.classList.add("done");
    setTimeout(() => {
      button.innerHTML = COPY_ICON;
      button.classList.remove("done");
    }, 1200);
  });
  return button;
}

function row(e: Event) {
  const div = document.createElement("div");
  div.className = "row";
  const cell = (cls: string, content: string) => div.append(Object.assign(document.createElement("span"), { className: cls, textContent: content }));
  cell("time", clock(e.time));
  cell("source", short(e.source));
  cell("type", e.type);
  cell("data", details(e.data));
  div.append(copyButton(e));
  div.title = JSON.stringify(e, null, 2);
  return div;
}

const atBottom = () => log.scrollHeight - log.scrollTop - log.clientHeight < 24;

function status() {
  const shown = log.childElementCount;
  const n = t("journal-count", { shown: shown !== events.length ? `${shown} / ${events.length}` : String(shown), total: events.length });
  count.textContent = held ? `${n} · ${t("journal-held", { count: held })}` : n;
}

/** Réaffiche tout (filtre changé, reprise après la pause). */
function render() {
  log.replaceChildren(...events.filter(matches).map(row));
  log.scrollTop = log.scrollHeight;
  status();
}

function add(e: Event) {
  if (last !== null && e.seq <= last) return;
  last = e.seq;
  events.push(e);
  if (events.length > KEEP) events.shift();
  if (paused) {
    held++;
  } else if (matches(e)) {
    const stick = atBottom();
    log.append(row(e));
    while (log.childElementCount > KEEP) log.firstElementChild!.remove();
    if (stick) log.scrollTop = log.scrollHeight;
  }
  status();
}

filter.addEventListener("input", render);
pause.addEventListener("click", () => {
  paused = !paused;
  pause.textContent = paused ? t("journal-resume") : t("journal-pause");
  pause.classList.toggle("on", paused);
  if (!paused && held) {
    held = 0;
    render();
  }
});
/** Met la fenêtre au premier plan, ou l'en retire ; l'épingle ne change qu'une fois la fenêtre suivie. */
async function setPinned(on: boolean) {
  await getCurrentWindow().setAlwaysOnTop(on);
  pin.classList.toggle("on", on);
  pin.setAttribute("aria-pressed", String(on));
  pin.title = on ? t("journal-pinned") : t("journal-pin");
  try {
    localStorage.setItem(PIN_KEY, on ? "1" : "");
  } catch {
    // Choix non gardé : il vaut pour cette ouverture.
  }
}
pin.addEventListener("click", () => setPinned(!pin.classList.contains("on")));
document.getElementById("clear")!.addEventListener("click", () => {
  events.length = 0;
  held = 0;
  invoke("debug_clear");
  render();
});
// Échap vide le filtre, Ctrl+F (Cmd+F sous macOS) y revient.
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && filter.value) {
    filter.value = "";
    render();
  } else if ((e.ctrlKey || e.metaKey) && e.key === "f") {
    e.preventDefault();
    filter.focus();
    filter.select();
  }
});

async function main() {
  await initI18n();
  document.title = t("journal-title");
  // Langue changée : les textes construits ici suivent (le HTML marqué suit tout seul).
  onLocaleChange(() => {
    document.title = t("journal-title");
    pause.textContent = paused ? t("journal-resume") : t("journal-pause");
    pin.title = pin.classList.contains("on") ? t("journal-pinned") : t("journal-pin");
    render();
  });
  let pinned = false;
  try {
    pinned = localStorage.getItem(PIN_KEY) === "1";
  } catch {
    // Pas de choix gardé : fenêtre ordinaire.
  }
  if (pinned) await setPinned(true);
  await listen<Event>("event", (e) => (last === null ? waiting.push(e.payload) : add(e.payload)));
  const replay = await invoke<Event[]>("debug_replay");
  last = -1;
  [...replay, ...waiting].forEach(add);
  filter.focus();
}

main();
