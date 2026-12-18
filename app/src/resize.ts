// Redimensionnement de l'avatar (menu « Redimensionner ») : la molette ou les touches + et −
// changent sa taille, un clic ou Entrée la garde, Échap remet l'ancienne. Le cœur ajuste la
// fenêtre autour de l'avatar (`set_avatar_size`) et retient la taille de chaque personnage
// (`resize_end`). Le temps du redimensionnement, la fenêtre entière prend la souris (voir
// `updateClickThrough` dans main.ts) et le clavier ; sous Windows, la molette est captée partout.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { placeHint } from "./layout";

/** Facteur d'un cran de molette ou d'une touche. */
const STEP = 1.1;
/** `deltaY` d'un cran de molette dans la page (un pavé tactile en envoie de plus petits), et delta
 *  d'un cran pour le crochet de Windows (`resize_wheel`). */
const NOTCH = 100;
const HOOK_NOTCH = 120;

const avatarEl = document.getElementById("avatar")!;
const hint = document.getElementById("resize-hint")!;
const hintSize = hint.querySelector("b")!;

let active = false;
/** Taille d'avant (Échap), taille affichée, et taille visée sans arrondi (petits pas d'un pavé tactile). */
let from = 0;
let size = 0;
let wanted = 0;
let limits: [number, number] = [0, 0];
let apply: (size: number) => void = () => {};
let changed = () => {};

export function initResize(onSize: (size: number) => void, onChange: () => void) {
  apply = onSize;
  changed = onChange;
}

export function resizing() {
  return active;
}

/** Commence le redimensionnement d'un avatar de `current` pixels. */
export async function startResize(current: number) {
  if (active) return;
  limits = await invoke<[number, number]>("resize_start");
  active = true;
  from = size = wanted = current;
  avatarEl.classList.add("resizing");
  showHint();
  hint.classList.add("visible");
  changed();
}

function zoom(steps: number) {
  wanted = Math.max(limits[0], Math.min(wanted * STEP ** steps, limits[1]));
  resizeTo(Math.round(wanted));
}

function resizeTo(next: number) {
  if (next === size) return;
  size = next;
  apply(size);
  invoke("set_avatar_size", { size });
  showHint();
}

function showHint() {
  hintSize.textContent = `${size} px`;
  placeHint(hint);
}

/** L'aide suit l'avatar quand la fenêtre bouge ou change de taille. */
export function repositionResize() {
  if (active) placeHint(hint);
}

/** Fin : `keep` garde la taille, sinon l'ancienne revient ; `null` (autre personnage arrivé
 *  entre-temps, par le systray) : rien à garder ni à remettre. */
function end(keep: boolean | null) {
  if (!active) return;
  if (keep === false) resizeTo(from);
  active = false;
  avatarEl.classList.remove("resizing");
  hint.classList.remove("visible");
  invoke("resize_end", { size: keep ? size : null });
  changed();
}

export function stopResize() {
  end(null);
}

window.addEventListener(
  "wheel",
  (e) => {
    if (!active) return;
    e.preventDefault();
    zoom(-e.deltaY / NOTCH);
  },
  { passive: false },
);
listen<number>("resize_wheel", (e) => active && zoom(e.payload / HOOK_NOTCH));
window.addEventListener("keydown", (e) => {
  if (!active) return;
  const keys: Record<string, () => void> = {
    "+": () => zoom(1),
    "=": () => zoom(1),
    ArrowUp: () => zoom(1),
    "-": () => zoom(-1),
    ArrowDown: () => zoom(-1),
    Enter: () => end(true),
    Escape: () => end(false),
  };
  const run = keys[e.key];
  if (!run) return;
  e.preventDefault();
  run();
});
// Un clic garde la taille, sans commencer de glisser l'avatar.
window.addEventListener(
  "mousedown",
  (e) => {
    if (!active || e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    end(true);
  },
  true,
);
// Un clic dans une autre fenêtre aussi.
window.addEventListener("blur", () => end(true));
