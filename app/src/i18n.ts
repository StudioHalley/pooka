// Textes de la page dans la langue de l'interface : les mêmes fichiers Fluent que le cœur
// (`app/locales`), envoyés par lui (`locale`) avec leurs langues de repli. Il les renvoie quand la
// langue change (événement `locale`) : la page se met à jour d'elle-même.
// Dans le HTML, `data-i18n="id"` remplace le texte d'un élément, `data-i18n-placeholder` et
// `data-i18n-title` ses attributs.
import { FluentBundle, FluentResource, FluentVariable } from "@fluent/bundle";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

type Locale = { language: string; sources: [string, string][] };

/** La langue choisie, puis celles de repli. */
let bundles: FluentBundle[] = [];
const changed: (() => void)[] = [];

async function load() {
  const locale = await invoke<Locale>("locale");
  bundles = locale.sources.map(([language, source]) => {
    // Sans marques d'isolement Unicode autour des valeurs, comme côté Rust.
    const bundle = new FluentBundle(language, { useIsolating: false });
    bundle.addResource(new FluentResource(source));
    return bundle;
  });
  document.documentElement.lang = locale.language;
  translatePage();
}

/** Charge la langue ; à rappeler avant le premier `t`. */
export async function initI18n() {
  await load();
  listen("locale", async () => {
    await load();
    changed.forEach((f) => f());
  });
}

/** `f` est appelée après chaque changement de langue (textes construits par le code). */
export function onLocaleChange(f: () => void) {
  changed.push(f);
}

/** Le message `id`, avec ses variables ; son id s'il n'existe dans aucune langue. */
export function t(id: string, args?: Record<string, FluentVariable>): string {
  for (const bundle of bundles) {
    const message = bundle.getMessage(id);
    if (message?.value) return bundle.formatPattern(message.value, args);
  }
  return id;
}

/** Le message `id` existe dans la langue choisie elle-même, pas seulement en repli. */
export function hasOwn(id: string): boolean {
  return bundles[0]?.hasMessage(id) ?? false;
}

/** Textes marqués dans le HTML de la page. */
function translatePage() {
  for (const el of document.querySelectorAll<HTMLElement>("[data-i18n]")) el.textContent = t(el.dataset.i18n!);
  for (const el of document.querySelectorAll<HTMLInputElement>("[data-i18n-placeholder]")) el.placeholder = t(el.dataset.i18nPlaceholder!);
  for (const el of document.querySelectorAll<HTMLElement>("[data-i18n-title]")) el.title = t(el.dataset.i18nTitle!);
}
