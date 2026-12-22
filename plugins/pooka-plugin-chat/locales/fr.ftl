# pooka-plugin-chat, en français (format Fluent ; voir LOCALES.md dans le dépôt de Pooka).

## Menu de l'avatar

menu-open = Discuter avec { $name }

## Réglages

settings-label = Chat (compatible OpenAI)
setting-label = Nom
setting-label-help = Nom du connecteur, dans l'onglet Chat et le menu de l'avatar.
setting-url = Adresse de l'API
setting-url-help = Avec /v1 : http://hôte:11434/v1 pour Ollama, ou l'adresse de vLLM, de LM Studio, de Hermes Agent…
setting-model = Modèle
setting-model-help = Nom du modèle demandé au serveur (llama3.1:8b, gpt-4o-mini…).
setting-api-key = Clé de l'API
setting-api-key-help = Si le serveur en demande une ; envoyée en Authorization: Bearer.
setting-system = Consigne système
setting-system-help = Texte placé en tête de chaque discussion (facultatif).
setting-gpu-service = Service gpu-fifo
setting-gpu-service-help = Service de la file gpu-fifo à détenir pendant la réponse (ollama) ; vide : pas de file.
setting-gpu-url = Adresse de la file gpu-fifo
setting-gpu-url-help = Adresse Valkey de la file ; vide : GPU_FIFO_REDIS_URL ou ~/.config/gpu-fifo/redis-url.

## Erreurs, montrées dans la discussion

missing-url = Le connecteur n'a pas d'adresse : règle-la dans Réglages › Plugins.
missing-model = Le connecteur n'a pas de modèle : règle-le dans Réglages › Plugins.
no-gpu-url = File gpu-fifo demandée, mais sans adresse : règle-la, ou vide le service gpu-fifo.
gpu-unavailable = GPU non obtenu ({ $reason }) : réessaie plus tard.
unreachable = Serveur injoignable ({ $url }) : { $error }
http-status = Le serveur a refusé la demande (HTTP { $status }).
http-error = Le serveur a refusé la demande (HTTP { $status }) : { $detail }
bad-answer = Réponse illisible du serveur.
cut = Réponse coupée : { $error }

## Fichiers joints, tels que le modèle les voit

file-attached = Fichier joint « { $name } » :
file-unreadable = [Fichier joint « { $name } » : illisible.]
file-unsupported = [Fichier joint « { $name } » : format que ce connecteur ne sait pas transmettre.]
