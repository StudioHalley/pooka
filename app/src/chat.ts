// Onglets de chat de la fenêtre du terminal, un par connecteur (un plugin qui répond morceau par
// morceau : serveur compatible OpenAI, agent…), nommé par son `label`. Chacun montre la liste de
// ses discussions à gauche (étroite, repliable), la discussion ouverte à droite, et la saisie en
// bas, avec « + » pour joindre des fichiers (ou les déposer, ou les coller).
// La vue ne sait pas à qui elle parle : le `Backend` tient les discussions (le cœur, voir chat.rs ;
// dans l'aperçu d'un navigateur, une démonstration en mémoire). Les onglets sont une seule vue, dont
// on change le connecteur (`setScope`) ; terminal.ts dessine leurs boutons (`chatTabs`).
import "./chat.css";
import { onLocaleChange, t } from "./i18n";
import { escapeHtml, renderMarkdown } from "./markdown";

export type Conversation = { id: string; title: string; connector: string; updated: number };
export type ConnectorInfo = { id: string; label: string };
export type Attachment = { name: string; size: number; type: string };
export type Message = { id: string; role: "user" | "assistant" | "error"; text: string; attachments?: Attachment[]; time: number };
/** Onglet de chat : un connecteur, qui tourne ou dont il reste des discussions. */
export type ChatTab = { id: string; label: string; running: boolean };

export interface Backend {
  /** Les connecteurs qui tournent. */
  connectors(): Promise<ConnectorInfo[]>;
  /** Les discussions, la plus récente d'abord. */
  list(): Promise<Conversation[]>;
  messages(conversation: string): Promise<Message[]>;
  create(connector: string): Promise<Conversation>;
  remove(conversation: string): Promise<void>;
  /** Envoie un message ; la réponse arrive par morceaux dans `delta`. `signal` l'interrompt. */
  send(conversation: string, text: string, files: File[], delta: (text: string) => void, signal: AbortSignal): Promise<void>;
  /** `f` est appelée quand la liste des connecteurs change. */
  onConnectorsChange(f: () => void): void;
}

/** Noms des connecteurs déjà vus : celui de l'onglet d'un connecteur arrêté qui a des discussions. */
const LABELS_KEY = "pooka-chat-labels";

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const root = $<HTMLElement>("chat");
const list = $<HTMLUListElement>("chat-list");
const search = $<HTMLInputElement>("chat-search");
const messagesEl = $<HTMLDivElement>("chat-messages");
const titleEl = $<HTMLSpanElement>("chat-title");
const composer = $<HTMLFormElement>("chat-composer");
const input = $<HTMLTextAreaElement>("chat-input");
const filesEl = $<HTMLUListElement>("chat-files");
const fileInput = $<HTMLInputElement>("chat-file-input");
const sendButton = $<HTMLButtonElement>("chat-send");

/** Hauteur maximale de la zone de saisie, en pixels : au-delà, elle défile. */
const INPUT_MAX = 160;

let backend: Backend | null = null;
let connectors: ConnectorInfo[] = [];
const labels: Record<string, string> = (() => {
  try {
    return JSON.parse(localStorage.getItem(LABELS_KEY) ?? "{}");
  } catch {
    return {};
  }
})();
/** Connecteur de l'onglet ouvert ("" : l'onglet seul, quand il n'y a aucun connecteur). */
let scope = "";
/** Discussion ouverte dans chaque onglet (`null` : une nouvelle), pour la retrouver en y revenant. */
const opened = new Map<string, string | null>();
let conversations: Conversation[] = [];
let current: string | null = null;
let messages: Message[] = [];
let files: File[] = [];
/** Réponse en cours : de quoi l'interrompre, et la discussion à qui elle revient. */
let busy: { abort: AbortController; conversation: string } | null = null;
/** Discussion dont on demande de confirmer la suppression. */
let confirming: string | null = null;

const icon = (path: string) => `<svg viewBox="0 0 16 16">${path}</svg>`;
const ICON_CLOSE = icon('<path d="M4.5 4.5l7 7M11.5 4.5l-7 7" />');
const ICON_FILE = icon('<path d="M4 2h5l3 3v9H4z M9 2v3h3" />');
const ICON_COPY = icon('<rect x="5" y="5" width="8" height="9" rx="1" /><path d="M3 11V3a1 1 0 0 1 1-1h6" />');

// --- Mise en forme -------------------------------------------------------------------------

function size(bytes: number): string {
  const lang = document.documentElement.lang;
  const units = ["byte", "kilobyte", "megabyte", "gigabyte"];
  let i = 0;
  while (bytes >= 1024 && i < units.length - 1) (bytes /= 1024), i++;
  return new Intl.NumberFormat(lang, { style: "unit", unit: units[i], unitDisplay: "short", maximumFractionDigits: i ? 1 : 0 }).format(bytes);
}

/** « à l'instant », « il y a 5 min », « hier »… puis la date. */
function when(time: number): string {
  const lang = document.documentElement.lang;
  const seconds = (Date.now() - time) / 1000;
  if (seconds < 60) return t("chat-just-now");
  const rtf = new Intl.RelativeTimeFormat(lang, { numeric: "auto", style: "short" });
  if (seconds < 3600) return rtf.format(-Math.round(seconds / 60), "minute");
  if (seconds < 86400) return rtf.format(-Math.round(seconds / 3600), "hour");
  if (seconds < 7 * 86400) return rtf.format(-Math.round(seconds / 86400), "day");
  return new Date(time).toLocaleDateString(lang, { day: "numeric", month: "short" });
}

function attachmentChip(a: Attachment, removable?: number): string {
  const remove = removable === undefined ? "" : `<button type="button" class="remove" data-index="${removable}" title="${escapeHtml(t("chat-remove-file"))}">${ICON_CLOSE}</button>`;
  return `<li class="file">${ICON_FILE}<span class="name">${escapeHtml(a.name)}</span><span class="size">${size(a.size)}</span>${remove}</li>`;
}

// --- Liste des discussions -----------------------------------------------------------------

/** Les discussions de l'onglet ouvert. */
const inScope = () => conversations.filter((c) => c.connector === scope);

function renderList() {
  const filter = search.value.trim().toLocaleLowerCase();
  const shown = inScope().filter((c) => !filter || c.title.toLocaleLowerCase().includes(filter));
  list.innerHTML = shown.length
    ? shown
        .map((c) => {
          const title = escapeHtml(c.title || t("chat-untitled"));
          const action = confirming === c.id ? `<button type="button" class="delete confirm">${escapeHtml(t("chat-delete-confirm"))}</button>` : `<button type="button" class="delete" title="${escapeHtml(t("chat-delete"))}">${ICON_CLOSE}</button>`;
          return `<li data-id="${escapeHtml(c.id)}" class="${c.id === current ? "active" : ""}" title="${title}"><span class="title">${title}</span><span class="when">${when(c.updated)}</span>${action}</li>`;
        })
        .join("")
    : `<li class="none">${escapeHtml(t(filter ? "chat-no-match" : "chat-no-conversations"))}</li>`;
}

list.addEventListener("click", async (e) => {
  const target = e.target as HTMLElement;
  const item = target.closest<HTMLLIElement>("li[data-id]");
  if (!item) return;
  const id = item.dataset.id!;
  if (target.closest(".delete")) {
    if (confirming !== id) {
      confirming = id;
      return renderList();
    }
    confirming = null;
    await backend?.remove(id);
    conversations = conversations.filter((c) => c.id !== id);
    if (current === id) await open(inScope()[0]?.id ?? null);
    renderList();
    // La dernière discussion d'un connecteur arrêté emporte son onglet.
    return tabsChanged();
  }
  confirming = null;
  closeOverlay();
  await open(id);
});

// Un clic ailleurs annule la demande de confirmation.
document.addEventListener("click", (e) => {
  if (confirming && !(e.target as HTMLElement).closest(".delete")) {
    confirming = null;
    renderList();
  }
});

search.addEventListener("input", renderList);

// --- Discussion ouverte --------------------------------------------------------------------

function messageHtml(m: Message, streaming = false): string {
  const files = m.attachments?.length ? `<ul class="files">${m.attachments.map((a) => attachmentChip(a)).join("")}</ul>` : "";
  if (m.role === "user") {
    const text = m.text ? `<div class="bubble">${escapeHtml(m.text)}</div>` : "";
    return `<div class="msg user" data-id="${escapeHtml(m.id)}">${files}${text}</div>`;
  }
  if (m.role === "error") return `<div class="msg error" data-id="${escapeHtml(m.id)}">${escapeHtml(m.text)}</div>`;
  const copy = streaming ? "" : `<div class="tools"><button type="button" class="copy" title="${escapeHtml(t("chat-copy"))}">${ICON_COPY}</button></div>`;
  return `<div class="msg assistant${streaming ? " streaming" : ""}" data-id="${escapeHtml(m.id)}"><div class="body">${renderMarkdown(m.text)}</div>${copy}</div>`;
}

/** Le connecteur de l'onglet, s'il tourne. */
function activeConnector(): ConnectorInfo | undefined {
  return connectors.find((c) => c.id === scope);
}

/** Nom du connecteur de l'onglet, même arrêté. */
const scopeLabel = () => activeConnector()?.label ?? labels[scope] ?? scope;

function empty(): string {
  const [title, text] = activeConnector()
    ? [t("chat-empty-title"), t("chat-empty")]
    : scope
      ? [t("chat-connector-off-title", { name: scopeLabel() }), t("chat-connector-off")]
      : [t("chat-no-connector-title"), t("chat-no-connector")];
  return `<div class="empty"><div class="empty-title">${escapeHtml(title)}</div><div>${escapeHtml(text)}</div></div>`;
}

function renderMessages() {
  const streaming = busy && busy.conversation === current ? messages[messages.length - 1]?.id : null;
  messagesEl.innerHTML = messages.length ? messages.map((m) => messageHtml(m, m.id === streaming)).join("") : empty();
  messagesEl.scrollTop = messagesEl.scrollHeight;
}

function renderHead() {
  const conversation = conversations.find((c) => c.id === current);
  titleEl.textContent = conversation?.title || t("chat-new-title");
}

async function open(id: string | null) {
  current = id;
  opened.set(scope, id);
  messages = id && backend ? await backend.messages(id) : [];
  renderList();
  renderHead();
  renderMessages();
  updateSend();
  input.focus();
}

messagesEl.addEventListener("click", (e) => {
  const copy = (e.target as HTMLElement).closest(".copy");
  if (!copy) return;
  const id = copy.closest<HTMLElement>(".msg")?.dataset.id;
  const m = messages.find((m) => m.id === id);
  if (!m) return;
  navigator.clipboard.writeText(m.text);
  copy.classList.add("done");
  setTimeout(() => copy.classList.remove("done"), 1200);
});

// --- Saisie --------------------------------------------------------------------------------

function autosize() {
  input.style.height = "auto";
  input.style.height = `${Math.min(input.scrollHeight, INPUT_MAX)}px`;
  input.style.overflowY = input.scrollHeight > INPUT_MAX ? "auto" : "hidden";
}

function updateSend() {
  const usable = !!activeConnector();
  const ready = usable && (!!input.value.trim() || files.length > 0);
  const stopping = !!busy && busy.conversation === current;
  composer.classList.toggle("busy", stopping);
  sendButton.disabled = !stopping && (!ready || !!busy);
  sendButton.title = t(stopping ? "chat-stop" : "chat-send");
  input.disabled = !usable;
  input.placeholder = usable ? t("chat-placeholder") : scope ? t("chat-connector-off-title", { name: scopeLabel() }) : "";
}

function renderFiles() {
  filesEl.innerHTML = files.map((f, i) => attachmentChip(f, i)).join("");
  filesEl.hidden = !files.length;
  updateSend();
}

function addFiles(added: Iterable<File>) {
  for (const f of added) if (!files.some((g) => g.name === f.name && g.size === f.size)) files.push(f);
  renderFiles();
  input.focus();
}

filesEl.addEventListener("click", (e) => {
  const remove = (e.target as HTMLElement).closest<HTMLElement>(".remove");
  if (!remove) return;
  files.splice(Number(remove.dataset.index), 1);
  renderFiles();
  input.focus();
});

$("chat-attach").onclick = () => fileInput.click();
fileInput.onchange = () => {
  addFiles(fileInput.files ?? []);
  fileInput.value = "";
};

input.addEventListener("input", () => {
  autosize();
  updateSend();
});
// Entrée envoie, Maj+Entrée va à la ligne (pas pendant une composition de caractères).
input.addEventListener("keydown", (e) => {
  if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
    e.preventDefault();
    composer.requestSubmit();
  }
});
input.addEventListener("paste", (e) => {
  const pasted = [...(e.clipboardData?.files ?? [])];
  if (pasted.length) {
    e.preventDefault();
    addFiles(pasted);
  }
});

// Fichiers déposés n'importe où sur la discussion.
const main = $("chat-main");
main.addEventListener("dragover", (e) => {
  if (!e.dataTransfer?.types.includes("Files") || input.disabled) return;
  e.preventDefault();
  main.classList.add("dropping");
});
main.addEventListener("dragleave", (e) => {
  if (!main.contains(e.relatedTarget as Node)) main.classList.remove("dropping");
});
main.addEventListener("drop", (e) => {
  e.preventDefault();
  main.classList.remove("dropping");
  addFiles(e.dataTransfer?.files ?? []);
});

composer.addEventListener("submit", async (e) => {
  e.preventDefault();
  if (busy) {
    if (busy.conversation === current) busy.abort.abort();
    return;
  }
  const text = input.value.trim();
  const connector = activeConnector();
  if (!backend || !connector || (!text && !files.length)) return;
  if (!current) {
    const created = await backend.create(connector.id);
    conversations.unshift(created);
    current = created.id;
    opened.set(scope, current);
  }
  const conversation = current;
  const sent = files;
  const now = Date.now();
  messages.push({ id: `local-${now}`, role: "user", text, attachments: sent.map((f) => ({ name: f.name, size: f.size, type: f.type })), time: now });
  const answer: Message = { id: `local-${now}-answer`, role: "assistant", text: "", time: now };
  messages.push(answer);
  input.value = "";
  files = [];
  autosize();
  renderFiles();
  busy = { abort: new AbortController(), conversation };
  renderList();
  renderHead();
  renderMessages();
  updateSend();

  const body = () => messagesEl.querySelector<HTMLElement>(`.msg[data-id="${answer.id}"] .body`);
  let failed: Message | null = null;
  try {
    await backend.send(conversation, text, sent, (delta) => {
      answer.text += delta;
      if (current !== conversation) return;
      const el = body();
      if (!el) return;
      // On suit la réponse seulement si on était en bas : on peut remonter la lire.
      const atBottom = messagesEl.scrollHeight - messagesEl.scrollTop - messagesEl.clientHeight < 40;
      el.innerHTML = renderMarkdown(answer.text);
      if (atBottom) messagesEl.scrollTop = messagesEl.scrollHeight;
    }, busy.abort.signal);
  } catch (err) {
    const error = err instanceof Error ? err.message : String(err);
    if (!busy?.abort.signal.aborted) failed = { id: `local-${now}-error`, role: "error", text: t("chat-error", { error }), time: Date.now() };
  }
  busy = null;
  conversations = await backend.list();
  if (current === conversation) {
    // Ce que le cœur a gardé fait foi ; une erreur qu'il n'a pas gardée (message refusé avant
    // d'être enregistré) reste affichée sous ce qu'on a envoyé.
    const stored = await backend.messages(conversation);
    messages = stored.length >= messages.length - 1 ? stored : messages.filter((m) => m !== answer || m.text);
    if (failed && messages[messages.length - 1]?.role !== "error") messages.push(failed);
    renderHead();
    renderMessages();
  }
  renderList();
  updateSend();
});

// --- Liste repliable -----------------------------------------------------------------------

/** La liste est montrée ou cachée par mode : cachée d'office dans la petite fenêtre (mini). */
const sideOpen: Record<string, boolean> = { normal: true, dock: true, mini: false };
let mode = "normal";

function applySide() {
  root.classList.toggle("side-hidden", !sideOpen[mode]);
}

/** Dans la fenêtre mini, la liste ouverte par-dessus la discussion se referme après usage. */
function closeOverlay() {
  if (mode !== "mini" || !sideOpen.mini) return;
  sideOpen.mini = false;
  applySide();
}

$("chat-side-toggle").onclick = () => {
  sideOpen[mode] = !sideOpen[mode];
  applySide();
};

$("chat-new").onclick = () => {
  closeOverlay();
  open(null);
};

// Un clic sur la discussion, à côté de la liste ouverte par-dessus, la referme.
$("chat-main").addEventListener("mousedown", (e) => {
  if (!(e.target as HTMLElement).closest("#chat-side-toggle")) closeOverlay();
});

/** La fenêtre change de mode (normal, mini, dock). */
export function setChatMode(m: string) {
  mode = m;
  applySide();
}

export function focusChat() {
  input.focus();
}

/** Les onglets : les connecteurs qui tournent (dans l'ordre de config.yaml), puis ceux qui ne
 *  tournent plus mais ont des discussions ; un onglet « Chat » seul s'il n'y en a aucun. */
export function chatTabs(): ChatTab[] {
  const tabs: ChatTab[] = connectors.map((c) => ({ id: c.id, label: c.label, running: true }));
  for (const c of conversations) {
    if (!tabs.some((tab) => tab.id === c.connector)) tabs.push({ id: c.connector, label: labels[c.connector] ?? c.connector, running: false });
  }
  if (!tabs.length) tabs.push({ id: "", label: t("tab-chat"), running: false });
  return tabs;
}

let tabsChanged = () => {};

/** `f` est appelée quand les onglets changent (un connecteur part ou arrive, une discussion de
 *  connecteur arrêté est supprimée). */
export function onChatTabsChange(f: () => void) {
  tabsChanged = f;
}

/** Montre l'onglet de ce connecteur : la discussion qu'on y avait laissée, sinon sa plus récente ;
 *  `fresh` : une nouvelle discussion (l'élément de menu du connecteur). */
export async function setScope(id: string, fresh = false) {
  const changed = id !== scope;
  scope = id;
  confirming = null;
  if (changed) search.value = "";
  const left = opened.get(id);
  const kept = left === null || inScope().some((c) => c.id === left);
  await open(fresh ? null : opened.has(id) && kept ? left! : (inScope()[0]?.id ?? null));
}

async function refreshConnectors() {
  connectors = backend ? await backend.connectors() : [];
  for (const c of connectors) labels[c.id] = c.label;
  localStorage.setItem(LABELS_KEY, JSON.stringify(labels));
  tabsChanged();
  renderHead();
  if (!messages.length) renderMessages();
  updateSend();
}

export async function initChat(b: Backend) {
  backend = b;
  conversations = await b.list();
  await refreshConnectors();
  b.onConnectorsChange(refreshConnectors);
  onLocaleChange(() => {
    renderList();
    renderHead();
    renderMessages();
    renderFiles();
  });
  // Les « il y a 5 min » vieillissent.
  setInterval(renderList, 60_000);
  renderFiles();
}
