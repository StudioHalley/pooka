# pooka-plugin-files : que faire des fichiers déposés sur l'avatar

Plugin de Pooka (Windows, macOS, Linux). On dépose des fichiers ou des dossiers sur l'avatar : son
menu (le même que celui du clic droit, avec leur nom en titre) propose ce qu'on peut en faire. Ce
plugin y ajoute :

- **Compresser en zip** : fichiers et dossiers (avec tout ce qu'ils contiennent) en une archive, à
  côté du premier : `rapport.zip`, `photos.zip`. Un gros zip montre sa progression sur une carte.
- **Convertir en HTML** : un fichier Markdown (`.md`, `.markdown`) en page HTML complète, lisible
  seule, à côté : `notes.html`. Son titre est le premier titre du texte.
- **Convertir en PDF** : des images (PNG, JPEG, GIF, BMP, WebP) en un PDF, une page par image dans
  l'ordre du dépôt, à côté de la première. La page a la taille de l'image à 96 ppp ; la
  transparence devient du blanc.
- **Historique git** : pour un fichier ou un dossier d'un dépôt git (seulement là), son historique
  dans le terminal de Pooka : `git log --follow -p` (chaque commit et son diff, renommages suivis)
  pour un fichier, `git log --stat` pour un dossier. Il faut le plugin terminal.

Pour des vidéos (MP4, MKV, MOV, AVI, WebM…), quand Pooka trouve
[ffmpeg](https://ffmpeg.org) (celui du PATH, ou Réglages › **ffmpeg**) :

- **Couper un extrait…** : une carte demande le début et la fin (`0:10 - 0:25` ; sans début ou sans
  fin : depuis le début, jusqu'au bout) ; à côté, `film-0m10s-0m25s.mp4`.
- **Réduire la vidéo (720p)** : le petit côté à 720 pixels au plus, plus compressée ;
  `film-720p.mp4`. Si elle n'y gagne rien, l'avatar le dit et rien n'est gardé.
- **Convertir en MP4** : H.264 et AAC, lu partout ; aussi pour un GIF animé. Une vidéo déjà dans ces
  formats change seulement de conteneur : c'est immédiat et sans perte.
- **Convertir en GIF animé** : 12 images/s, 640 pixels de large au plus, 30 secondes au plus.
- **Extraire le son (MP3)**.

Une carte montre la progression, avec **Annuler** (le fichier commencé est effacé).

Rien n'est jamais écrasé : `notes-2.html`… Une carte montre le résultat, avec **Ouvrir** et
**Dossier**.

D'autres plugins ajoutent leurs actions au même menu : le plugin de capture propose **Annoter**
pour une image PNG ou JPEG. Et config.yaml peut en ajouter à soi (section `files:`, voir
`app/src-tauri/src/files.rs`) :

```yaml
files:
  - label: Ouvrir dans VS Code
    app: code
    dirs: true
```

## Activer

1. Compiler : `cargo build --release` dans `plugins/` (`-p pooka-plugin-files` pour celui-ci seul).
2. Dans `config.yaml` de Pooka :

   ```yaml
   plugins:
     - name: pooka-plugin-files
   ```

## Pour un plugin : déclarer ses actions

Notification `notifications/pooka/files` `{ items: [{ id, label, ext?, dirs?, files?, single?,
inside? }] }` ; le choix appelle l'outil `pooka_files`, `{ action, paths }`. Les filtres (`ext`,
`dirs`, `files`, `single`, `inside`) sont décrits dans `files::Filter` du cœur. Ce plugin tape
l'historique git au terminal par `notifications/pooka/run` `{ kind: "terminal", command }`.
