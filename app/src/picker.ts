// Fenêtre de sélection d'un réglage en liste (voir `select` dans settings.rs) : les valeurs que le
// plugin propose, cochées pour celles de config.yaml. Filtres : un groupe (« light »,
// « sensor »…) ou les cochées, et du texte cherché dans le nom et la valeur, sans accents ni
// majuscules. Enregistrer renvoie les cochées au cœur, qui les écrit d'un coup ; Annuler, ou Échap
// quand le filtre est vide, ferme sans rien changer.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { initI18n, onLocaleChange, t } from "./i18n";

type Choice = { value: string; label: string; group: string };
type Data = { title: string; options: Choice[]; selected: string[] } | null;

const filter = document.getElementById("filter") as HTMLInputElement;
const groups = document.getElementById("groups")!;
const list = document.getElementById("list")!;
const count = document.getElementById("count")!;
const save = document.getElementById("save") as HTMLButtonElement;
const cancel = document.getElementById("cancel") as HTMLButtonElement;

/** Filtre de groupe : `ALL`, `CHECKED` (les cochées), ou un groupe du plugin. */
const ALL = "";
const CHECKED = "\0checked";

let choices: Choice[] = [];
const checked = new Set<string>();
let group = ALL;

/** Sans accents ni majuscules, pour le filtre. */
const fold = (s: string) => s.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase();

async function load() {
  const data = await invoke<Data>("picker_data");
  document.title = data?.title ?? "pooka";
  const selected = data?.selected ?? [];
  // Une valeur cochée que le plugin ne propose plus reste là, pour qu'on puisse la décocher.
  const known = new Set((data?.options ?? []).map((c) => c.value));
  choices = [...(data?.options ?? []), ...selected.filter((v) => !known.has(v)).map((v) => ({ value: v, label: v, group: "" }))];
  choices.sort((a, b) => a.label.localeCompare(b.label) || a.value.localeCompare(b.value));
  checked.clear();
  selected.forEach((v) => checked.add(v));
  group = ALL;
  filter.value = "";
  renderGroups();
  render();
  filter.focus();
}

/** Les filtres de groupe : Tout, Cochés, puis les groupes du plugin, chacun avec son nombre. */
function renderGroups() {
  const counts = new Map<string, number>();
  for (const c of choices) if (c.group) counts.set(c.group, (counts.get(c.group) ?? 0) + 1);
  const chip = (id: string, label: string, n: number) => {
    const b = document.createElement("button");
    b.type = "button";
    b.classList.toggle("on", id === group);
    const number = Object.assign(document.createElement("span"), { className: "n", textContent: String(n) });
    b.append(label, number);
    b.onclick = () => {
      group = id;
      renderGroups();
      render();
    };
    return b;
  };
  const own = [...counts].sort(([a], [b]) => a.localeCompare(b)).map(([g, n]) => chip(g, g, n));
  groups.replaceChildren(chip(ALL, t("picker-all"), choices.length), chip(CHECKED, t("picker-checked"), checked.size), ...own);
  count.textContent = t("picker-count", { count: checked.size });
}

function row(c: Choice) {
  const line = Object.assign(document.createElement("label"), { className: "row" });
  const box = Object.assign(document.createElement("input"), { type: "checkbox", checked: checked.has(c.value) });
  // La liste ne se redessine pas : décochée sous « Cochés », la ligne reste jusqu'au prochain filtre.
  box.onchange = () => {
    if (box.checked) checked.add(c.value);
    else checked.delete(c.value);
    renderGroups();
  };
  const name = Object.assign(document.createElement("span"), { className: "name", textContent: c.label });
  line.append(box, name);
  if (c.label !== c.value) line.append(Object.assign(document.createElement("span"), { className: "value", textContent: c.value }));
  return line;
}

function render() {
  const words = fold(filter.value).split(/\s+/).filter(Boolean);
  const inGroup = (c: Choice) => group === ALL || (group === CHECKED ? checked.has(c.value) : c.group === group);
  const shown = choices.filter((c) => inGroup(c) && words.every((w) => fold(`${c.label} ${c.value}`).includes(w)));
  list.replaceChildren(...shown.map(row));
  if (!shown.length) list.append(Object.assign(document.createElement("div"), { className: "empty", textContent: t("picker-empty") }));
  list.scrollTop = 0;
}

filter.addEventListener("input", render);
save.onclick = () => invoke("picker_answer", { chosen: choices.filter((c) => checked.has(c.value)).map((c) => c.value) });
cancel.onclick = () => invoke("picker_answer", { chosen: null });
window.addEventListener("keydown", (e) => {
  if (e.key !== "Escape") return;
  if (filter.value) {
    filter.value = "";
    render();
  } else {
    cancel.click();
  }
});

async function main() {
  await initI18n();
  // Langue changée : les textes construits ici suivent (le HTML marqué suit tout seul).
  onLocaleChange(() => {
    renderGroups();
    render();
  });
  // Rouverte pour un autre réglage, ou le même : tout est relu.
  await listen("picker_reload", load);
  await load();
}

main();
