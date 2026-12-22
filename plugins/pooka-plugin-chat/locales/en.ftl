# pooka-plugin-chat, in English (Fluent format; see LOCALES.md in the Pooka repository).

## Avatar menu

menu-open = Chat with { $name }

## Settings

settings-label = Chat (OpenAI-compatible)
setting-label = Name
setting-label-help = Name of the connector, in the Chat tab and the avatar menu.
setting-url = API address
setting-url-help = With /v1: http://host:11434/v1 for Ollama, or the address of vLLM, LM Studio, Hermes Agent…
setting-model = Model
setting-model-help = Name of the model asked of the server (llama3.1:8b, gpt-4o-mini…).
setting-api-key = API key
setting-api-key-help = If the server asks for one; sent as Authorization: Bearer.
setting-system = System prompt
setting-system-help = Text placed at the start of every chat (optional).
setting-gpu-service = gpu-fifo service
setting-gpu-service-help = Service of the gpu-fifo queue to hold during the answer (ollama); empty: no queue.
setting-gpu-url = gpu-fifo queue address
setting-gpu-url-help = Valkey address of the queue; empty: GPU_FIFO_REDIS_URL or ~/.config/gpu-fifo/redis-url.

## Errors, shown in the chat

missing-url = The connector has no address: set it in Settings › Plugins.
missing-model = The connector has no model: set it in Settings › Plugins.
no-gpu-url = gpu-fifo queue asked for, but without an address: set it, or empty the gpu-fifo service.
gpu-unavailable = GPU not obtained ({ $reason }): try again later.
unreachable = Server unreachable ({ $url }): { $error }
http-status = The server refused the request (HTTP { $status }).
http-error = The server refused the request (HTTP { $status }): { $detail }
bad-answer = Unreadable answer from the server.
cut = Answer cut off: { $error }

## Attached files, as the model sees them

file-attached = Attached file "{ $name }":
file-unreadable = [Attached file "{ $name }": unreadable.]
file-unsupported = [Attached file "{ $name }": a format this connector cannot pass on.]
