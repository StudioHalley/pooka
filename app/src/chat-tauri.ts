// Les discussions du chat, tenues par le cœur (chat.rs) : ses commandes `chat_*`, et la réponse
// en cours par ses événements `chat_delta` et `chat_done`.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Backend, Conversation, ConnectorInfo, Message } from "./chat";

type Delta = { conversation: string; delta: string };
type Done = { conversation: string; error?: string | null };

/** Le contenu d'un fichier, en base64. */
async function base64(file: File): Promise<string> {
  const url = await new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result as string);
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(file);
  });
  return url.slice(url.indexOf(",") + 1);
}

export const tauriBackend: Backend = {
  connectors: () => invoke<ConnectorInfo[]>("chat_connectors"),
  list: () => invoke<Conversation[]>("chat_list"),
  messages: (id) => invoke<Message[]>("chat_messages", { id }),
  create: (connector) => invoke<Conversation>("chat_create", { connector }),
  remove: (id) => invoke("chat_remove", { id }),
  onConnectorsChange(f) {
    listen("chat_connectors", f);
  },
  async send(id, text, files, delta, signal) {
    const uploads = await Promise.all(files.map(async (f) => ({ name: f.name, type: f.type, data: await base64(f) })));
    // À l'écoute avant d'envoyer : les premiers morceaux peuvent arriver très vite.
    let resolve!: () => void, reject!: (e: Error) => void;
    const finished = new Promise<void>((ok, ko) => ((resolve = ok), (reject = ko)));
    const offDelta = await listen<Delta>("chat_delta", (e) => e.payload.conversation === id && delta(e.payload.delta));
    const offDone = await listen<Done>("chat_done", (e) => {
      if (e.payload.conversation !== id) return;
      if (e.payload.error) reject(new Error(e.payload.error));
      else resolve();
    });
    const stop = () => invoke("chat_stop", { id });
    signal.addEventListener("abort", stop, { once: true });
    try {
      await invoke("chat_send", { id, text, files: uploads });
      await finished;
    } catch (e) {
      throw e instanceof Error ? e : new Error(String(e));
    } finally {
      offDelta();
      offDone();
      signal.removeEventListener("abort", stop);
    }
  },
};
