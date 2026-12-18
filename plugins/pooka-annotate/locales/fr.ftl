# pooka-annotate, l'éditeur des captures, en français (format Fluent ; voir LOCALES.md à la
# racine du dépôt).

title = Pooka – annoter { $name }

## Outils, et leur aide (bulle de l'outil, barre du bas)

tool-select = Choisir
tool-crop = Recadrer
tool-arrow = Flèche
tool-rect = Cadre
tool-highlight = Surligneur
tool-text = Texte
tool-blur = Flou
tool-marker = Pastille
hint-select = Clic : choisir une annotation · glisser : la déplacer · Suppr : l'effacer · double-clic sur un texte : le modifier
hint-crop = Glisser : la partie à garder · clic : garder toute l'image
hint-arrow = Glisser : de la queue de la flèche à sa pointe
hint-rect = Glisser : le cadre
hint-highlight = Glisser : la zone à surligner
hint-text = Clic : écrire, Entrée pour finir · clic sur un texte : le modifier
hint-blur = Glisser : la zone à cacher
hint-marker = Clic : la pastille suivante (1, 2, 3…)

## Épaisseur, historique, enregistrement (infobulles des icônes de la barre)

size-thin = Trait fin
size-medium = Trait moyen
size-thick = Trait épais
undo = Annuler
redo = Rétablir
copy = Copier
save-as = Enregistrer sous…
png-filter = Image PNG
# Nom proposé pour l'image annotée ; `stem` : le nom de la capture, sans « .png ».
default-name = { $stem }_annotee
copied = Image copiée dans le presse-papiers.
saved = Enregistrée : { $name }
failed = Échec : { $error }
unsaved-title = Annotations non enregistrées
unsaved-body = Elles n'ont été ni enregistrées ni copiées.
close-anyway = Fermer sans enregistrer
keep-editing = Continuer
usage = pooka-annotate : une image à annoter est attendue.
cannot-open = Image illisible : { $path } ({ $error })
