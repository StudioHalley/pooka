// Placement des surfaces (bulle, carte, cartes des plugins, menu) autour de l'avatar. Celui-ci est
// centré dans une grande fenêtre transparente : chaque surface va du côté où l'écran a de la place,
// sans sortir de la zone de travail (barre des tâches exclue) ni passer sur l'avatar si possible.
import { invoke } from "@tauri-apps/api/core";

type Rect = { left: number; top: number; right: number; bottom: number };
/** Emplacement candidat d'une surface (coin haut gauche) ; `side` sert au style (queue, origine). */
type Spot = { x: number; y: number; side: string };

/** Marge avec le bord de l'écran, et écart entre l'avatar et une surface posée à côté. */
const MARGIN = 6;
const GAP = 8;

const avatarEl = document.getElementById("avatar")!;
/** Zone de travail de l'écran de l'avatar, en pixels CSS de la page (`null` : inconnue). */
let screen: Rect | null = null;

/** Relit la zone de travail (au lancement, et quand la fenêtre bouge). */
export async function refreshScreen() {
  try {
    const a = await invoke<[number, number, number, number] | null>("work_area");
    screen = a && { left: a[0], top: a[1], right: a[2], bottom: a[3] };
  } catch {
    screen = null;
  }
}

/** Partie visible de la page : la fenêtre, réduite à la zone de travail. */
function visible(): Rect {
  const s = screen ?? { left: 0, top: 0, right: innerWidth, bottom: innerHeight };
  return {
    left: Math.max(0, s.left) + MARGIN,
    top: Math.max(0, s.top) + MARGIN,
    right: Math.min(innerWidth, s.right) - MARGIN,
    bottom: Math.min(innerHeight, s.bottom) - MARGIN,
  };
}

const clamp = (v: number, min: number, max: number) => Math.max(min, Math.min(v, max));

/** Premier emplacement où la surface (w × h) tient entière ; sinon le plus visible, ramené dedans. */
function pick(w: number, h: number, spots: Spot[]): Spot {
  const v = visible();
  const shown = (s: Spot) =>
    Math.max(0, Math.min(s.x + w, v.right) - Math.max(s.x, v.left)) * Math.max(0, Math.min(s.y + h, v.bottom) - Math.max(s.y, v.top));
  const best = spots.find((s) => shown(s) >= w * h) ?? spots.reduce((a, b) => (shown(b) > shown(a) ? b : a));
  return { ...best, x: clamp(best.x, v.left, v.right - w), y: clamp(best.y, v.top, v.bottom - h) };
}

function put(el: HTMLElement, s: Spot) {
  el.style.left = `${s.x}px`;
  el.style.top = `${s.y}px`;
  el.dataset.side = s.side;
}

/** Taille de la surface sans les transformations du fondu, mesurée sans la contrainte du bord droit. */
function measure(el: HTMLElement) {
  el.style.left = el.style.top = "0px";
  return { w: el.offsetWidth, h: el.offsetHeight };
}

/** Bulle ou carte : au-dessus de la tête, à droite puis à gauche ; sinon à côté de l'avatar. */
export function placePopup(el: HTMLElement) {
  const a = avatarEl.getBoundingClientRect();
  const s = a.width;
  const { w, h } = measure(el);
  const above = a.top + s * 0.2 - h;
  const beside = a.top + s * 0.1;
  put(
    el,
    pick(w, h, [
      { x: a.left + s * 0.72, y: above, side: "above-right" },
      { x: a.right - s * 0.72 - w, y: above, side: "above-left" },
      { x: a.right + GAP, y: beside, side: "right" },
      { x: a.left - GAP - w, y: beside, side: "left" },
    ]),
  );
}

/** Menu : à côté de l'avatar, à la hauteur `y`, jamais dessus tant qu'il y a de la place. */
export function placeMenu(el: HTMLElement, y: number) {
  const a = avatarEl.getBoundingClientRect();
  const { w, h } = measure(el);
  const top = y - 20;
  put(
    el,
    pick(w, h, [
      { x: a.right + GAP, y: top, side: "right" },
      { x: a.left - GAP - w, y: top, side: "left" },
      { x: a.left + (a.width - w) / 2, y: a.top - GAP - h, side: "above" },
      { x: a.left + (a.width - w) / 2, y: a.bottom + GAP, side: "below" },
    ]),
  );
}

/** Aide du redimensionnement : sous l'avatar, sinon au-dessus, sinon à côté ; un écart double laisse
 *  voir le cadre pointillé (`#avatar.resizing`). */
export function placeHint(el: HTMLElement) {
  const a = avatarEl.getBoundingClientRect();
  const { w, h } = measure(el);
  const x = a.left + (a.width - w) / 2;
  const middle = a.top + (a.height - h) / 2;
  put(
    el,
    pick(w, h, [
      { x, y: a.bottom + 2 * GAP, side: "below" },
      { x, y: a.top - 2 * GAP - h, side: "above" },
      { x: a.right + 2 * GAP, y: middle, side: "right" },
      { x: a.left - 2 * GAP - w, y: middle, side: "left" },
    ]),
  );
}

/** Pile des cartes des plugins : à côté de l'avatar, du côté qui a de la place. Elle part du bas de
 *  l'avatar et monte, ou part du haut et descend s'il y a plus de place en dessous. */
export function placeLive(zone: HTMLElement) {
  const a = avatarEl.getBoundingClientRect();
  const v = visible();
  const w = zone.offsetWidth;
  const right = a.right + GAP + w <= v.right || v.right - a.right >= a.left - v.left;
  zone.style.left = `${right ? a.right + GAP : a.left - GAP - w}px`;
  const bottom = Math.min(a.bottom, v.bottom);
  const top = Math.max(a.top, v.top);
  const up = bottom - v.top >= v.bottom - top;
  zone.classList.toggle("down", !up);
  zone.style.top = up ? "" : `${top}px`;
  zone.style.bottom = up ? `${innerHeight - bottom}px` : "";
}
