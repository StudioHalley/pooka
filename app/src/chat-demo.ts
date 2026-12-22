// Connecteur de démonstration, pour l'aperçu de l'onglet Chat dans un navigateur (`npm run dev`,
// sans le cœur) : quelques discussions en mémoire, et une réponse qui s'écrit mot à mot. Jamais
// chargé dans Pooka lui-même.
import type { Backend, Conversation, Message } from "./chat";

const minute = 60_000;
const now = Date.now();

const store = new Map<string, { conversation: Conversation; messages: Message[] }>();

function add(title: string, ago: number, exchange: [string, string][]) {
  const id = `demo-${store.size + 1}`;
  const time = now - ago;
  const messages: Message[] = exchange.flatMap(([q, a], i) => [
    { id: `${id}-q${i}`, role: "user" as const, text: q, time },
    { id: `${id}-a${i}`, role: "assistant" as const, text: a, time },
  ]);
  store.set(id, { conversation: { id, title, connector: "demo", updated: time }, messages });
}

add("Plan d'un connecteur de chat", 4 * minute, [
  [
    "Comment on branche le chat sur un serveur ?",
    "En trois temps :\n\n1. Un plugin annonce le connecteur au cœur.\n2. Chaque message part vers `POST /v1/chat/completions` avec l'historique.\n3. La réponse revient **en flux**, morceau par morceau.\n\nPar exemple :\n\n```json\n{ \"model\": \"llama3.1\", \"stream\": true, \"messages\": [{ \"role\": \"user\", \"content\": \"Bonjour\" }] }\n```\n\nLes fichiers joints partent avec le message.",
  ],
]);
add("Traduire un EPUB", 3 * 3600_000, [["Quel modèle pour traduire un roman ?", "Un modèle local suffit pour un premier jet ; garde un *glossaire* des noms propres pour rester cohérent d'un chapitre à l'autre."]]);
add("Idées de cartes pour l'avatar", 26 * 3600_000, [["Des idées de cartes vivantes ?", "- La météo du jour\n- Le prochain rendez-vous\n- L'état des sauvegardes"]]);
add("Réglages de Valkey sur jupiter", 9 * 86400_000, [["Où est le mot de passe du bus ?", "Dans les réglages du plugin, en type `secret` : il ne s'affiche jamais."]]);

const sleep = (ms: number, signal: AbortSignal) =>
  new Promise<void>((resolve, reject) => {
    const timer = setTimeout(resolve, ms);
    signal.addEventListener("abort", () => (clearTimeout(timer), reject(new DOMException("aborted", "AbortError"))), { once: true });
  });

export const demo: Backend = {
  async connectors() {
    return [
      { id: "demo", label: "Démo" },
      { id: "demo-2", label: "Démo bis" },
    ];
  },
  onConnectorsChange() {},
  async list() {
    return [...store.values()].map((s) => s.conversation).sort((a, b) => b.updated - a.updated);
  },
  async messages(id) {
    return structuredClone(store.get(id)?.messages ?? []);
  },
  async create(connector) {
    const id = `demo-${Date.now()}`;
    const conversation = { id, title: "", connector, updated: Date.now() };
    store.set(id, { conversation, messages: [] });
    return { ...conversation };
  },
  async remove(id) {
    store.delete(id);
  },
  async send(id, text, files, delta, signal) {
    const entry = store.get(id)!;
    const time = Date.now();
    entry.messages.push({ id: `${id}-${time}`, role: "user", text, attachments: files.map((f) => ({ name: f.name, size: f.size, type: f.type })), time });
    if (!entry.conversation.title) entry.conversation.title = (text || files[0]?.name || "").slice(0, 60);
    const joined = files.length ? ` et ${files.length} fichier${files.length > 1 ? "s" : ""} (${files.map((f) => `\`${f.name}\``).join(", ")})` : "";
    const reply = `Réponse de démonstration : aucun connecteur n'est branché. J'ai bien reçu ton message${joined}.\n\nAvec un connecteur, c'est son serveur qui répondra ici, **en flux**, comme ce texte.`;
    const answer: Message = { id: `${id}-${time}-a`, role: "assistant", text: "", time };
    entry.messages.push(answer);
    try {
      await sleep(400, signal);
      for (const word of reply.split(/(?<=\s)/)) {
        await sleep(25, signal);
        answer.text += word;
        delta(word);
      }
    } finally {
      entry.conversation.updated = Date.now();
    }
  },
};
