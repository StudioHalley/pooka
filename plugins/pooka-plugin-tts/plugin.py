"""pooka-plugin-tts : l'avatar lit ses bulles à voix haute, avec piper-tts (synthèse locale).

Le cœur publie chaque bulle `say` comme événement `avatar.say` ; ce plugin s'y abonne et envoie le
texte à `POST {url}/api/synthesize` (piper-tts), puis joue le WAV reçu. Pas de GPU.
Réglages (Réglages › Synthèse vocale) : activé, adresse, voix.

Stdlib seulement. Windows d'abord (winsound) ; macOS par afplay. Les erreurs vont sur stderr
(logs/pooka-plugin-tts.log), jamais sur une bulle : une bulle d'erreur serait lue à son tour.
"""
import json
import os
import queue
import shutil
import subprocess
import sys
import tempfile
import threading
import urllib.error
import urllib.request

LANG = os.environ.get("POOKA_LANG", "fr")
TEXTS = {
    "fr": {"label": "Synthèse vocale", "enabled": "Lire les bulles à voix haute", "url": "Adresse de piper-tts",
           "voice": "Voix", "help_url": "Serveur piper-tts (`/api/synthesize`), sans GPU.",
           "help_voice": "Nom de la voix chargée dans piper-tts (sans .onnx)."},
    "en": {"label": "Text to speech", "enabled": "Read speech bubbles aloud", "url": "piper-tts address",
           "voice": "Voice", "help_url": "piper-tts server (`/api/synthesize`), no GPU.",
           "help_voice": "Name of the voice loaded in piper-tts (without .onnx)."},
}
T = TEXTS.get(LANG, TEXTS["en"])
SETTINGS = json.loads(os.environ.get("POOKA_PLUGIN_SETTINGS") or "{}")

MAX_CHARS = 600          # une bulle longue est coupée : on n'écoute pas une page entière
QUEUE_MAX = 5            # plus de bulles en attente : les plus anciennes ne sont pas lues
TIMEOUT = 60             # secondes, pour la synthèse

_queue = queue.Queue(maxsize=QUEUE_MAX)
_out_lock = threading.Lock()


def send(message):
    with _out_lock:
        sys.stdout.write(json.dumps(message) + "\n")
        sys.stdout.flush()


def notify(method, params):
    send({"jsonrpc": "2.0", "method": method, "params": params})


def log(text):
    sys.stderr.write(text + "\n")
    sys.stderr.flush()


def enabled():
    # « enabled » est réservé par Pooka (plugin coupé) : le réglage s'appelle « speak ».
    return bool(SETTINGS.get("speak", False))


def synthesize(text):
    base = (SETTINGS.get("url") or "http://127.0.0.1:8091").rstrip("/")
    body = {"text": text}
    voice = (SETTINGS.get("voice") or "").strip()
    if voice:
        body["voice"] = voice
    request = urllib.request.Request(f"{base}/api/synthesize", data=json.dumps(body).encode("utf-8"),
                                     headers={"Content-Type": "application/json"}, method="POST")
    with urllib.request.urlopen(request, timeout=TIMEOUT) as response:
        return response.read()


def play(wav):
    if sys.platform == "win32":
        import winsound
        winsound.PlaySound(wav, winsound.SND_MEMORY)  # bloquant : on joue dans le thread de lecture
        return
    if sys.platform == "darwin" and shutil.which("afplay"):
        fd, path = tempfile.mkstemp(suffix=".wav")
        with os.fdopen(fd, "wb") as f:
            f.write(wav)
        try:
            subprocess.run(["afplay", path], check=False)
        finally:
            os.remove(path)
        return
    raise RuntimeError("lecture audio non prise en charge sur ce système")


def worker():
    while True:
        text = _queue.get()
        try:
            play(synthesize(text))
        except (urllib.error.URLError, OSError, RuntimeError, ValueError) as e:
            log(f"synthèse ou lecture en échec : {e}")
        finally:
            _queue.task_done()


def on_say(data):
    if not enabled():
        return
    text = " ".join(str((data or {}).get("text") or "").split())
    if not text:
        return
    if len(text) > MAX_CHARS:
        text = text[:MAX_CHARS]
    try:
        _queue.put_nowait(text)
    except queue.Full:
        log("file de lecture pleine : bulle non lue")


def send_settings():
    notify("notifications/pooka/settings", {"label": T["label"], "items": [
        {"key": "speak", "label": T["enabled"], "type": "bool", "default": False},
        {"key": "url", "label": T["url"], "type": "text", "default": "http://127.0.0.1:8091",
         "placeholder": "http://127.0.0.1:8091", "help": T["help_url"]},
        {"key": "voice", "label": T["voice"], "type": "text", "default": "fr_FR-matt-medium",
         "placeholder": "fr_FR-matt-medium", "help": T["help_voice"]},
    ]})


def main():
    threading.Thread(target=worker, daemon=True).start()
    send_settings()
    notify("notifications/pooka/subscribe", {"types": ["avatar.say"]})

    for line in sys.stdin:  # se termine quand pooka ferme l'entrée
        try:
            message = json.loads(line)
        except ValueError:
            continue
        method, params = message.get("method"), message.get("params", {})
        if method == "notifications/pooka/event":
            if params.get("type") == "avatar.say":
                on_say(params.get("data"))
            continue
        if "id" not in message:
            continue
        if method == "initialize":
            result = {"protocolVersion": params.get("protocolVersion", "2025-06-18"), "capabilities": {"tools": {}},
                      "serverInfo": {"name": "pooka-plugin-tts", "version": "0.1.0"}}
        elif method == "tools/list":
            result = {"tools": []}
        elif method == "ping":
            result = {}
        else:
            send({"jsonrpc": "2.0", "id": message["id"], "error": {"code": -32601, "message": f"inconnue : {method}"}})
            continue
        send({"jsonrpc": "2.0", "id": message["id"], "result": result})


if __name__ == "__main__":
    main()
