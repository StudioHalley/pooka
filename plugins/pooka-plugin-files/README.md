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
