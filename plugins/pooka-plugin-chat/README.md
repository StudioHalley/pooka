# pooka-plugin-chat : un connecteur de chat compatible OpenAI

Plugin de Pooka : il ajoute un onglet de chat à la fenêtre du terminal, branché sur un serveur qui parle
l'API de chat d'OpenAI (`POST /v1/chat/completions`, réponse en flux) : Ollama, vLLM, LM Studio,
llama.cpp, Hermes Agent, ou l'API d'OpenAI elle-même…

- L'onglet porte le nom du connecteur (`label`), à côté de ceux des terminaux. Le cœur de Pooka le
  dessine et garde les discussions (`chats/`, à côté de config.yaml) ;
  ce plugin ne garde rien. À chaque message, il reçoit toute la discussion et renvoie la réponse
  morceau par morceau. Le bouton ■ l'interrompt.
- **Discuter avec …**, au menu de l'avatar, ouvre l'onglet de ce connecteur sur une nouvelle discussion.
- Fichiers joints (le **+** de la saisie, collés ou déposés) : une image part dans le message (pour
  les modèles qui voient les images) ; un fichier texte (md, code, json, csv…, 512 Ko au plus) y
  est recopié ; un autre format (PDF…) est seulement nommé au modèle.
- Plusieurs serveurs : une entrée par serveur dans config.yaml, chacune avec son nom (`plugin:
  pooka-plugin-chat`) et son `label`. Chacune a son onglet, avec ses propres discussions, dans
  l'ordre de config.yaml. Un connecteur arrêté garde un onglet en italique tant qu'il a des
  discussions : elles restent lisibles.

## Activer

1. Compiler : `cargo build --release` dans `plugins/` (le workspace compile tous les plugins ;
   `-p pooka-plugin-chat` pour celui-ci seul ; toolchain MSVC sous Windows). L'installeur le livre.
2. Dans `config.yaml` de Pooka :

   ```yaml
   plugins:
     - name: pooka-plugin-chat
       label: Ollama
       url: http://localhost:11434/v1
       model: llama3.1
     - name: chat-vllm                 # un deuxième serveur
       plugin: pooka-plugin-chat
       label: vLLM
       url: http://localhost:8000/v1
       model: <modèle>
   ```

   La clé de l'API (`api_key`) se règle par **Réglages › Plugins**, en secret.

| Réglage | Rôle |
|---|---|
| `label` | Nom du connecteur, dans l'onglet Chat et le menu (`Chat` par défaut) |
| `url` | Adresse de l'API, `/v1` compris |
| `model` | Modèle demandé au serveur |
| `api_key` | Clé de l'API, si le serveur en demande une (`Authorization: Bearer`) |
| `system` | Consigne système, en tête de chaque discussion |
| `gpu_service` | Facultatif : service à détenir dans une file [gpu-fifo](#file-gpu-fifo) pendant la réponse |
| `gpu_fifo_url` | Adresse Valkey/Redis de la file ; sinon `GPU_FIFO_REDIS_URL` ou `~/.config/gpu-fifo/redis-url` |

### File gpu-fifo

Pour un GPU partagé entre plusieurs services, que d'autres programmes arrêtent ou démarrent :
avec `gpu_service`, le plugin prend le service dans une file gpu-fifo (sur Valkey ou Redis) autour
de l'appel au serveur, sous le nom `pooka.chat`, et le rend à la fin de la réponse. Le premier
message après une période creuse attend que le service démarre et charge son modèle (jusqu'à
3 min). Sans `gpu_service`, pas de file : le serveur est appelé directement.

## Le protocole avec Pooka

Voir l'en-tête de `app/src-tauri/src/chat.rs` et `PLUGINS.md`. En bref :
`notifications/pooka/chat_connector` `{ label }` au lancement ; outil `pooka_chat` `{ request,
messages: [{ role, text, files: [{ name, type, path }] }] }` ; réponse par
`notifications/pooka/chat` `{ request, delta }`, puis `{ request, done: true }` ou `{ request,
error }` ; `notifications/pooka/chat_stop` `{ request }` l'interrompt.

## Tests

`cargo test -p pooka-plugin-chat` : aucun appel réseau, jamais une vraie file gpu-fifo (sans
adresse, le plugin renonce avant tout appel).
