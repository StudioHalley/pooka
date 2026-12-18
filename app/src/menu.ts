// Menu maison de l'avatar (clic droit), ouvert à côté de lui : compact, il montre quelques éléments à la fois ; la
// molette et les flèches le parcourent ; taper filtre tout le menu, sous-menus compris
// (« dra » → « Personnage › dragon »). Sans filtre, on navigue par niveaux.
// Sa description vient de Rust (`open_menu`), qui donne aussi le focus clavier le temps du menu
// et le rend à l'appli d'avant (`close_menu`, qui exécute aussi l'élément choisi).
// L'élément qui a le focus est signalé à l'avatar, qui en montre un aperçu (personnage, expression).
// Le même menu sert aux fichiers déposés sur l'avatar (`open_drop_menu`) : leurs actions, avec leur
// nom en titre.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { t } from "./i18n";
import { placeMenu } from "./layout";

type Entry = { id?: string; label: string; checked?: boolean; children?: Entry[] };
/** Ligne affichée : l'élément, et ses parents quand on filtre. */
type Row = { entry: Entry; path: string[] };

/** Éléments visibles à la fois, et hauteur d'une ligne (voir `#menu .row` dans style.css) : en
 *  parcourant les niveaux, et en filtrant, où chaque élément a son chemin sur une deuxième
 *  ligne. La liste garde à peu près la même hauteur : le menu ne saute pas quand on tape. */
const BROWSE = { visible: 4, row: 32 };
const FILTER = { visible: 3, row: 42 };

const box = document.getElementById("menu")!;
const back = box.querySelector<HTMLElement>(".back")!;
const input = box.querySelector<HTMLInputElement>("input")!;
const list = box.querySelector<HTMLElement>(".rows")!;
const bar = box.querySelector<HTMLElement>(".bar")!;

let isOpen = false;
/** Niveaux ouverts (le premier est la racine) et leurs titres. */
let levels: Entry[][] = [];
let titles: string[] = [];
/** Titre du premier niveau (le menu des fichiers déposés : leur nom). */
let heading = "";
let rows: Row[] = [];
let active = 0;
let top = 0;
/** Taille de la liste : `FILTER` quand on tape, sinon `BROWSE`. */
let size = BROWSE;
let changed = () => {};
/** Élément qui a le focus (`undefined` : aucun, ou un sous-menu) ; `chosen` : il vient d'être choisi. */
let focused: (id: string | undefined, chosen: boolean) => void = () => {};
let lastFocus: string | undefined;

export function initMenu(onChange: () => void, onFocus: (id: string | undefined, chosen: boolean) => void) {
  changed = onChange;
  focused = onFocus;
}

/** Signale l'élément qui a le focus, s'il a changé. */
function notifyFocus() {
  const id = isOpen ? rows[active]?.entry.id : undefined;
  if (id !== lastFocus) {
    lastFocus = id;
    focused(id, false);
  }
}

export function menuOpen() {
  return isOpen;
}

/** Sans accents ni majuscules, pour le filtre. */
const fold = (s: string) => s.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase();

/** Toutes les feuilles du menu, avec leurs parents. */
function leaves(entries: Entry[], path: string[] = []): Row[] {
  return entries.flatMap((e) => (e.children?.length ? leaves(e.children, [...path, e.label]) : [{ entry: e, path }]));
}

function computeRows() {
  const words = fold(input.value).split(/\s+/).filter(Boolean);
  size = words.length ? FILTER : BROWSE;
  box.classList.toggle("filtering", words.length > 0);
  if (words.length) {
    rows = leaves(levels[0]).filter((r) => {
      const text = fold([...r.path, r.entry.label].join(" "));
      return words.every((w) => text.includes(w));
    });
  } else {
    rows = levels[levels.length - 1].map((entry) => ({ entry, path: [] }));
  }
  active = Math.min(active, Math.max(rows.length - 1, 0));
}

/** Une ligne de texte d'un élément (son nom, ou son chemin), coupée si elle est trop longue. */
function line(text: string, className: string): HTMLElement {
  const el = document.createElement("span");
  el.className = `line ${className}`;
  el.append(Object.assign(document.createElement("span"), { className: "text", textContent: text }));
  return el;
}

function render() {
  computeRows();
  top = Math.min(Math.max(top, active - size.visible + 1), active);
  top = Math.max(0, Math.min(top, rows.length - size.visible));
  const sub = titles.length > 0 && !input.value;
  back.textContent = sub ? `‹ ${titles[titles.length - 1]}` : heading && !input.value ? heading : "";
  // Le titre du premier niveau n'est pas un retour : on ne clique pas dessus.
  back.classList.toggle("heading", !sub && !!back.textContent);
  back.style.display = back.textContent ? "" : "none";
  if (!rows.length) {
    list.replaceChildren(Object.assign(document.createElement("div"), { className: "empty", textContent: t("menu-no-result") }));
  } else {
    list.replaceChildren(
      ...rows.slice(top, top + size.visible).map((r, i) => {
        const row = document.createElement("div");
        row.className = "row" + (top + i === active ? " active" : "");
        const check = Object.assign(document.createElement("span"), { className: "check", textContent: r.entry.checked ? "✓" : "" });
        const label = document.createElement("span");
        label.className = "label";
        label.append(line(r.entry.label, "name"));
        if (r.path.length) label.append(line(r.path.join(" › "), "path"));
        row.append(check, label);
        if (r.entry.children?.length) row.append(Object.assign(document.createElement("span"), { className: "chev", textContent: "›" }));
        row.onclick = () => choose(top + i);
        return row;
      }),
    );
  }
  // Le panneau s'ajuste au nombre de lignes.
  list.parentElement!.style.height = `${Math.max(1, Math.min(rows.length, size.visible)) * size.row}px`;
  // Barre de défilement : où l'on est dans la liste.
  const scrolls = rows.length > size.visible;
  bar.style.display = scrolls ? "" : "none";
  if (scrolls) {
    bar.style.height = `${(size.visible / rows.length) * 100}%`;
    bar.style.top = `${(top / rows.length) * 100}%`;
  }
  slideActive();
  notifyFocus();
}

/** La ligne active montre tout son texte : coupé, il défile jusqu'à sa fin, puis revient
 *  (`menu-slide` dans style.css). */
function slideActive() {
  for (const el of list.querySelectorAll<HTMLElement>(".line")) {
    el.classList.remove("slide");
    const over = el.closest(".row")!.classList.contains("active") ? el.scrollWidth - el.clientWidth : 0;
    if (over > 1) {
      el.style.setProperty("--shift", `${-over}px`);
      el.style.setProperty("--slide-time", `${Math.max(1.5, over / 40)}s`);
      el.classList.add("slide");
    }
  }
}

function move(delta: number) {
  if (!rows.length) return;
  active = Math.max(0, Math.min(rows.length - 1, active + delta));
  render();
}

function choose(index: number) {
  const row = rows[index];
  if (!row) return;
  if (row.entry.children?.length) {
    levels.push(row.entry.children);
    titles.push(row.entry.label);
    input.value = "";
    // Le focus part de l'élément coché (le personnage actuel) : l'aperçu ne change rien au départ.
    top = 0;
    active = Math.max(0, row.entry.children.findIndex((e) => e.checked));
    render();
  } else {
    closeMenu(row.entry.id);
  }
}

function up() {
  if (levels.length > 1) {
    levels.pop();
    titles.pop();
    active = top = 0;
    render();
  }
}

/** Ouvre le menu à côté de l'avatar, à la hauteur `y` de la page (voir `placeMenu`). `drop` : le
 *  menu des fichiers qu'on vient de déposer. */
export async function openMenu(y: number, drop = false) {
  let entries: Entry[];
  if (drop) {
    ({ heading, entries } = await invoke<{ heading: string; entries: Entry[] }>("open_drop_menu"));
  } else {
    heading = "";
    entries = await invoke<Entry[]>("open_menu");
  }
  levels = [entries];
  titles = [];
  input.value = "";
  active = top = 0;
  isOpen = true;
  render();
  placeMenu(box, y);
  box.classList.add("open");
  input.focus();
  changed();
}

export function closeMenu(id?: string) {
  if (!isOpen) return;
  isOpen = false;
  lastFocus = undefined;
  focused(id, id !== undefined);
  box.classList.remove("open");
  // Le clavier peut rester à la page (« Redimensionner ») : plus au filtre caché.
  input.blur();
  invoke("close_menu", { id: id ?? null });
  changed();
}

input.addEventListener("input", () => {
  active = top = 0;
  render();
});
back.addEventListener("click", up);
// Le survol change seulement la ligne en évidence : reconstruire les lignes sous la souris
// ferait commencer le clic sur une ligne et finir sur sa remplaçante, et il serait perdu.
// Seul un vrai déplacement compte : après un cran de molette, de nouvelles lignes passent sous la
// souris immobile, et le navigateur le signale comme un survol, qui reprendrait le focus.
let pointer = { x: NaN, y: NaN };
list.addEventListener("mousemove", (e) => {
  if (e.screenX === pointer.x && e.screenY === pointer.y) return;
  pointer = { x: e.screenX, y: e.screenY };
  const shown = [...list.querySelectorAll(".row")];
  const i = shown.indexOf((e.target as Element).closest(".row")!);
  if (i < 0 || top + i === active) return;
  active = top + i;
  shown.forEach((r, j) => r.classList.toggle("active", top + j === active));
  slideActive();
  notifyFocus();
});
// Sous Windows, Rust capte la molette partout tant que le menu est ouvert (`menu_wheel`) : la
// fenêtre laisse passer la souris hors de l'avatar. Ailleurs, seule celle sur le menu compte.
box.addEventListener("wheel", (e) => {
  e.preventDefault();
  move(e.deltaY > 0 ? 1 : -1);
});
listen<number>("menu_wheel", (e) => isOpen && move(e.payload < 0 ? 1 : -1));
input.addEventListener("keydown", (e) => {
  const keys: Record<string, () => void> = {
    ArrowDown: () => move(1),
    ArrowUp: () => move(-1),
    PageDown: () => move(size.visible),
    PageUp: () => move(-size.visible),
    Enter: () => choose(active),
    ArrowRight: () => rows[active]?.entry.children?.length && choose(active),
    ArrowLeft: () => !input.value && up(),
    Backspace: () => (input.value ? null : up()),
    Escape: () => closeMenu(),
  };
  const run = keys[e.key];
  if (!run) return;
  // Retour arrière garde son rôle d'effacement tant qu'il y a du texte.
  if (e.key === "Backspace" && input.value) return;
  if (e.key === "ArrowLeft" && input.value) return;
  e.preventDefault();
  run();
});
// Un clic ailleurs (dans une autre fenêtre) ferme le menu.
window.addEventListener("blur", () => closeMenu());
