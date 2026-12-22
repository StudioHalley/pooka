# pooka-plugin-context

Sources de contexte pour Pooka : la fenêtre active, et l'activité (présence au PC). Le plugin
publie des événements génériques ; le cœur les date, y met la source et les fait circuler : vers
la fenêtre **Journal (debug)** du menu de l'avatar, qui montre tout en direct, et vers les plugins
abonnés (par exemple `pooka-plugin-ha`, qui en fait les capteurs « Presence » et « Active app »
dans Home Assistant).

Fenêtre active : multiplateforme par le crate `active-win-pos-rs` : Windows, macOS (titres :
autorisation « Enregistrement de l'écran »), Linux X11. Activité : Windows ; macOS sans le
verrouillage (non essayé) ; pas encore Linux.

## Événements

| Type | Quand | Données |
|---|---|---|
| `window.focus` | une autre fenêtre passe au premier plan | `app`, `pid`, `path`, `window`, `x`, `y`, `width`, `height`, `title` (si `titles`), `private` (navigation privée : jamais de titre) |
| `window.title` | le titre de la fenêtre active change (onglet…) | `app`, `window`, `title` (seulement si `titles`) |
| `window.none` | plus de fenêtre active lisible (écran verrouillé…), ou une appli exclue | aucune |
| `window.ocr` | après un `window.focus`, si `ocr` est réglé | `app`, `window`, `width`, `height`, `ms`, `text`, `result` (réponse brute), ou `error` |
| `activity.present` | présent : au lancement, ou retour au clavier ou à la souris | `present` (vrai), `idle_s`, `locked`, `away_s` (durée de l'absence, au retour) |
| `activity.away` | absent : rien au clavier ni à la souris depuis `idle` secondes, ou session verrouillée | `present` (faux), `reason` (`idle` ou `locked`), `idle_s`, `locked` |
| `activity.ping` | signe de vie toutes les `ping` secondes | `present`, `idle_s`, `locked` |
| `meeting.start` | une appli se sert du micro ou de la caméra depuis 3 s (visio, appel), si `meeting` | `mic`, `camera` (vrai ou faux), `apps` (exécutables ou applis du Store) |
| `meeting.change` | en réunion, la caméra s'allume ou s'éteint, ou les applis changent | mêmes données |
| `meeting.end` | micro et caméra libres depuis 5 s | `seconds` (durée de la réunion) |

Seulement les changements : rien n'est publié tant que la même fenêtre reste active. L'activité
ajoute un signe de vie régulier, pour qu'une destination sache que le PC est toujours là. Rien
n'est enregistré des touches ni des mouvements : seul compte le temps depuis la dernière entrée,
que le système donne (Windows : `GetLastInputInfo` ; le verrouillage vient de l'état de la
session, qui ne confond pas une invite UAC avec un écran verrouillé).

Réunions (Windows) : le plugin lit, toutes les 2 secondes, le registre où Windows note qui se sert
du micro et de la caméra (celui de l'icône du micro dans la barre des tâches). Rien n'est écouté ni
filmé. Les plugins de Pooka (la dictée de voice-record) ne comptent pas, et une appli exclue compte
sans être nommée.

OCR : la fenêtre activée seule est capturée (crate `xcap`) et envoyée au service OCR, comme
`curl -F "images=@page.png" <ocr>`. `text` reprend les blocs dans l'ordre de lecture, sans leur
HTML. L'OCR est lent (25 à 30 s pour une fenêtre plein écran) : il tourne à part, et seule la
dernière fenêtre activée pendant ce temps est traitée. Les fenêtres de Pooka sont ignorées.

## Activer

Dans `config.yaml` :

```yaml
plugins:
  - name: pooka-plugin-context
    titles: true     # facultatif ; false par défaut (un titre peut contenir un nom de fichier,
                     # un courriel, une page visitée…)
    interval: 500    # facultatif ; lecture de la fenêtre active, en millisecondes
    ocr: http://localhost:8501/ocr   # facultatif ; sans lui, aucune capture
    ocr_enabled: false               # facultatif ; true par défaut quand ocr est réglé
    activity: true   # facultatif ; false par défaut : chaque source s'active explicitement
    idle: 300        # facultatif ; secondes sans clavier ni souris avant « absent »
    ping: 60         # facultatif ; secondes entre deux signes de vie
    meeting: true    # facultatif ; false par défaut : réunions (micro ou caméra pris), Windows
    exclude:         # facultatif ; applis dont rien ne sort (nom de l'appli ou de son exécutable)
      - KeePassXC
```

Vie privée :

- **Applis exclues** (`exclude`, ou **Réglages › Contexte › Applis exclues**) : quand l'une d'elles
  est au premier plan, le plugin publie `window.none`, comme s'il n'y avait aucune fenêtre. Rien
  d'elle ne sort : ni son nom, ni son titre, ni son OCR. Le nom est celui de l'appli (`app`) ou de
  son exécutable, avec ou sans `.exe`, sans tenir compte des majuscules.
- **Navigation privée**, reconnue à son titre : Edge (« [InPrivate] »), Firefox (« Navigation
  privée », « Private Browsing »). La fenêtre est publiée avec `private: true`, sans titre même
  avec `titles: true`, et sans OCR. Chrome ne le dit pas dans le titre : son mode navigation
  privée n'est pas reconnu (le bouton « Navigation privée » de sa barre d'outils se lit par
  l'accessibilité de Windows, mais l'interroger coûte 150 à 200 ms et peut ralentir Chrome). Pour
  Chrome, l'exclure en entier si besoin.

La case **Réglages › Contexte › OCR des fenêtres** du menu de l'avatar met l'OCR en marche ou
l'arrête, quand `ocr` est réglé. Pooka enregistre le choix dans `ocr_enabled` (l'adresse reste).

Compiler : `cargo build --release` dans `plugins/` (le workspace compile tous les plugins ;
`-p pooka-plugin-context` pour celui-ci seul) ; Pooka trouve l'exe dans `plugins/target/release/`.
