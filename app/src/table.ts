// Fenêtre en grille d'un réglage `table` (voir `table` dans settings.rs) : une ligne par élément
// (une appli web, un raccourci…), une colonne par champ déclaré par le plugin. On modifie les
// cellules sur place, « Ajouter » fait une ligne de plus, et chaque ligne a ses boutons : monter,
// descendre, retirer. Enregistrer renvoie toutes les lignes au cœur, qui récrit la table d'un coup
// dans config.yaml ; Annuler, ou Échap, ferme sans rien changer. Une colonne exigée laissée vide
// est signalée et retient l'enregistrement ; une ligne toute vide est simplement laissée.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { initI18n, onLocaleChange, t } from "./i18n";

type Cell = string | number | boolean | null;
type Row = Record<string, Cell>;
type Column = {
  key: string;
  label: string;
  /** `text` (par défaut), `number`, `bool` ou `choice`. */
  type: string;
  options: { value: string; label: string }[];
  required: boolean;
  default?: Cell;
  min?: number | null;
  max?: number | null;
  step?: number | null;
  placeholder?: string | null;
  /** Part de la largeur d'une colonne de texte (1 par défaut ; 2 : deux fois plus large). */
  grow?: number | null;
};
type Data = { title: string; help: string; columns: Column[]; rows: Row[] } | null;

const help = document.getElementById("help")!;
const grid = document.getElementById("grid")!;
const empty = document.getElementById("empty")!;
const problem = document.getElementById("problem")!;
const add = document.getElementById("add") as HTMLButtonElement;
const save = document.getElementById("save") as HTMLButtonElement;
const cancel = document.getElementById("cancel") as HTMLButtonElement;

let columns: Column[] = [];
let rows: Row[] = [];

/** Largeur d'une colonne de la grille, selon son type. */
function track(c: Column) {
  if (c.type === "bool") return "max-content";
  if (c.type === "number") return "84px";
  if (c.type === "choice") return "minmax(110px, max-content)";
  return `minmax(120px, ${c.grow ?? 1}fr)`;
}

async function load() {
  const data = await invoke<Data>("table_data");
  document.title = data?.title ?? "pooka";
  help.textContent = data?.help ?? "";
  help.style.display = data?.help ? "" : "none";
  columns = data?.columns ?? [];
  rows = (data?.rows ?? []).map((r) => ({ ...r }));
  grid.style.gridTemplateColumns = [...columns.map(track), "max-content"].join(" ");
  render();
}

/** Une ligne est vide tant qu'on n'y a rien mis : ses cellules de texte, de nombre ou de choix
 *  sont vides, ou encore à la valeur qu'« Ajouter » leur a donnée. */
function blank(row: Row) {
  return columns.every((c) => c.type === "bool" || row[c.key] == null || row[c.key] === "" || row[c.key] === c.default);
}

/** Cellule exigée mais vide, ou nombre hors bornes, dans une ligne qui sera enregistrée. */
function wrong(row: Row, c: Column) {
  if (blank(row)) return false;
  const v = row[c.key];
  if (v == null || v === "") return c.required;
  if (c.type !== "number") return false;
  const n = Number(v);
  return Number.isNaN(n) || (c.min != null && n < c.min) || (c.max != null && n > c.max);
}

/** Ce qui retient l'enregistrement, dit en bas ; les cellules en cause sont cerclées. */
function check() {
  const bad = rows.flatMap((row) => columns.filter((c) => wrong(row, c)));
  problem.textContent = bad.length ? t("table-bad-cell", { column: bad[0].label }) : "";
  save.disabled = bad.length > 0;
  grid.querySelectorAll<HTMLElement>("[data-row]").forEach((el) => {
    const row = rows[Number(el.dataset.row)];
    const column = columns.find((c) => c.key === el.dataset.column);
    el.classList.toggle("wrong", !!row && !!column && wrong(row, column));
  });
}

function editor(row: Row, c: Column, i: number): HTMLElement {
  const value = row[c.key];
  let el: HTMLInputElement | HTMLSelectElement;
  if (c.type === "choice") {
    el = document.createElement("select");
    // Sans valeur : celle par défaut est montrée, sans être écrite tant qu'on n'y touche pas.
    const shown = String(value ?? c.default ?? "");
    const known = c.options.some((o) => o.value === shown);
    // Une valeur que le plugin ne propose pas (ou plus) reste, à remplacer.
    const options = known ? c.options : [{ value: shown, label: shown || "—" }, ...c.options];
    for (const o of options) el.append(new Option(o.label, o.value));
    el.value = shown;
    el.onchange = () => {
      row[c.key] = el.value;
      check();
    };
  } else {
    const input = document.createElement("input");
    el = input;
    if (c.type === "bool") {
      input.type = "checkbox";
      input.checked = value === true || value === "true";
      input.onchange = () => {
        row[c.key] = input.checked;
        check();
      };
    } else {
      input.type = c.type === "number" ? "number" : "text";
      input.spellcheck = false;
      input.value = value == null ? "" : String(value);
      input.placeholder = c.placeholder ?? "";
      if (c.type === "number") {
        if (c.min != null) input.min = String(c.min);
        if (c.max != null) input.max = String(c.max);
        if (c.step != null) input.step = String(c.step);
      }
      input.oninput = () => {
        row[c.key] = c.type === "number" && input.value !== "" ? input.valueAsNumber : input.value;
        check();
      };
    }
  }
  el.dataset.row = String(i);
  el.dataset.column = c.key;
  el.setAttribute("aria-label", c.label);
  return el;
}

function tool(label: string, text: string, enabled: boolean, run: () => void) {
  const b = Object.assign(document.createElement("button"), { type: "button", textContent: text, title: label, disabled: !enabled });
  b.setAttribute("aria-label", label);
  b.onclick = run;
  return b;
}

/** Échange deux lignes, et garde le focus sur le bouton de celle qu'on déplace. */
function move(i: number, to: number) {
  [rows[i], rows[to]] = [rows[to], rows[i]];
  render();
}

function render() {
  const head = columns.map((c) => {
    const h = Object.assign(document.createElement("div"), { className: "head", textContent: c.label });
    h.classList.toggle("required", c.required);
    return h;
  });
  const cells = rows.flatMap((row, i) => {
    const tools = Object.assign(document.createElement("div"), { className: "tools" });
    tools.append(
      tool(t("table-up"), "↑", i > 0, () => move(i, i - 1)),
      tool(t("table-down"), "↓", i < rows.length - 1, () => move(i, i + 1)),
      tool(t("table-remove"), "×", true, () => {
        rows.splice(i, 1);
        render();
      }),
    );
    return [...columns.map((c) => editor(row, c, i)), tools];
  });
  grid.replaceChildren(...head, document.createElement("div"), ...cells);
  grid.style.display = rows.length ? "" : "none";
  empty.style.display = rows.length ? "none" : "";
  check();
}

add.onclick = () => {
  const row: Row = {};
  for (const c of columns) if (c.default != null) row[c.key] = c.default;
  rows.push(row);
  render();
  // La première cellule de la nouvelle ligne attend la saisie.
  grid.querySelector<HTMLElement>(`[data-row="${rows.length - 1}"]`)?.focus();
};
save.onclick = () => invoke("table_answer", { rows: rows.filter((r) => !blank(r)) });
cancel.onclick = () => invoke("table_answer", { rows: null });
window.addEventListener("keydown", (e) => {
  if (e.key === "Escape") cancel.click();
});

async function main() {
  await initI18n();
  // Langue changée : les textes construits ici suivent (le HTML marqué suit tout seul).
  onLocaleChange(render);
  // Rouverte pour un autre réglage, ou le même : tout est relu.
  await listen("table_reload", load);
  await load();
}

main();
