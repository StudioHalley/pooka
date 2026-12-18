// Champ des cartes de saisie (`ask --input`, cartes de saisie des plugins) : texte, nombre,
// secret, choix dans une liste, oui / non, prérempli de la valeur actuelle. La carte (`showCard`
// dans main.ts) l'entoure de ses boutons et valide par Entrée. Un secret n'est jamais prérempli :
// le cœur ne l'envoie pas, seulement le fait qu'il existe (`set`).

import { t } from "./i18n";

/** Champ décrit par le cœur (`Field` côté Rust). */
export type Field = {
  type: string;
  value?: string | number | boolean | null;
  options?: (string | { value: string; label?: string })[];
  min?: number | null;
  max?: number | null;
  step?: number | null;
  placeholder?: string | null;
  set?: boolean;
  /** Peut rester vide (un nombre rend alors `""`) : la valeur par défaut. */
  optional?: boolean;
};
export type FieldValue = string | number | boolean;

/** Champ affiché. `read` : la valeur, `undefined` si elle n'est pas valide (le champ le montre),
 *  `null` pour un secret laissé vide (l'ancien reste). */
export type FieldView = { el: HTMLElement; read(): FieldValue | null | undefined; focus(): void };

/** Lignes visibles d'une liste de choix, avant qu'elle défile (voir `#card .options`). */
const PAGE = 5;

export function buildField(f: Field, submit: () => void): FieldView {
  if (f.type === "choice") return choiceField(f, submit);
  if (f.type === "bool") return boolField(f);
  return inputField(f);
}

/** Bornes d'un nombre, en clair. */
function range(f: Field): string {
  if (f.min != null && f.max != null) return t("field-range", { min: f.min, max: f.max });
  if (f.min != null) return t("field-min", { min: f.min });
  if (f.max != null) return t("field-max", { max: f.max });
  return "";
}

/** Texte, nombre ou secret. */
function inputField(f: Field): FieldView {
  const el = document.createElement("div");
  el.className = `field ${f.type}`;
  const input = document.createElement("input");
  input.spellcheck = false;
  input.autocomplete = "off";
  input.type = f.type === "number" ? "number" : f.type === "secret" ? "password" : "text";
  if (f.type === "number") {
    // Sans pas donné, toute valeur (sinon 1,5 serait refusé).
    input.step = f.step != null ? String(f.step) : "any";
    if (f.min != null) input.min = String(f.min);
    if (f.max != null) input.max = String(f.max);
  }
  if (f.type !== "secret" && f.value != null) input.value = String(f.value);
  input.placeholder = f.type === "secret" && f.set ? t("field-unchanged") : (f.placeholder ?? "");
  el.append(input);
  if (f.type === "secret") {
    // Ce qu'on tape peut se montrer (un jeton collé, à vérifier) ; l'ancien secret, jamais.
    const eye = document.createElement("button");
    eye.type = "button";
    eye.className = "eye";
    eye.textContent = t("field-show");
    eye.onclick = () => {
      const shown = input.type === "text";
      input.type = shown ? "password" : "text";
      eye.textContent = shown ? t("field-show") : t("field-hide");
      input.focus();
    };
    el.append(eye);
  }
  const hint = document.createElement("div");
  hint.className = "hint";
  hint.textContent = f.type === "number" ? range(f) : "";
  el.append(hint);
  input.addEventListener("input", () => el.classList.remove("invalid"));
  return {
    el,
    focus: () => {
      input.focus();
      input.select();
    },
    read: () => {
      if (f.type === "secret" && f.set && !input.value) return null;
      if (f.type !== "number") return input.value;
      // Un nombre illisible donne aussi une valeur vide : `badInput` le distingue.
      if (f.optional && input.value === "" && !input.validity.badInput) return "";
      if (input.value.trim() !== "" && input.checkValidity()) return input.valueAsNumber;
      hint.textContent ||= t("field-number");
      el.classList.add("invalid");
      return undefined;
    },
  };
}

/** Une valeur parmi `options`, dans une liste : flèches, clic, double-clic pour valider. */
function choiceField(f: Field, submit: () => void): FieldView {
  const el = document.createElement("div");
  el.className = "field options";
  el.tabIndex = 0;
  const options = (f.options ?? []).map((o) => (typeof o === "string" ? { value: o, label: o } : { value: o.value, label: o.label ?? o.value }));
  const rows = options.map((o, i) => {
    const row = document.createElement("div");
    row.className = "option";
    row.textContent = o.label;
    row.onclick = () => select(i);
    row.ondblclick = () => {
      select(i);
      submit();
    };
    return row;
  });
  el.append(...rows);
  let selected = -1;

  function select(i: number) {
    selected = i;
    rows.forEach((r, j) => r.classList.toggle("selected", j === i));
    el.classList.remove("invalid");
    // La ligne choisie reste visible, sans faire défiler la page (scrollIntoView le ferait).
    const row = rows[i];
    if (row.offsetTop < el.scrollTop) el.scrollTop = row.offsetTop;
    else if (row.offsetTop + row.offsetHeight > el.scrollTop + el.clientHeight) el.scrollTop = row.offsetTop + row.offsetHeight - el.clientHeight;
  }

  const current = options.findIndex((o) => o.value === String(f.value ?? ""));
  if (current >= 0) {
    select(current);
    // Une fois la carte affichée, la valeur actuelle défile jusqu'à être visible.
    requestAnimationFrame(() => selected === current && select(current));
  }
  el.addEventListener("keydown", (e) => {
    const moves: Record<string, number> = { ArrowDown: 1, ArrowUp: -1, PageDown: PAGE, PageUp: -PAGE, Home: -rows.length, End: rows.length };
    const delta = moves[e.key];
    if (delta === undefined || !rows.length) return;
    e.preventDefault();
    const from = selected >= 0 ? selected : delta > 0 ? -1 : rows.length;
    select(Math.max(0, Math.min(rows.length - 1, from + delta)));
  });
  return {
    el,
    focus: () => el.focus(),
    read: () => {
      if (selected >= 0) return options[selected].value;
      el.classList.add("invalid");
      return undefined;
    },
  };
}

/** Oui ou non : un interrupteur (Espace le bascule). */
function boolField(f: Field): FieldView {
  const el = document.createElement("label");
  el.className = "field switch";
  const box = document.createElement("input");
  box.type = "checkbox";
  box.checked = ["true", "1", "yes"].includes(String(f.value).toLowerCase());
  const track = document.createElement("span");
  track.className = "track";
  const text = document.createElement("span");
  const show = () => (text.textContent = box.checked ? t("yes") : t("no"));
  box.addEventListener("change", show);
  show();
  el.append(box, track, text);
  return { el, focus: () => box.focus(), read: () => box.checked };
}
