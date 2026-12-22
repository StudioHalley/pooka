# pooka-plugin-screenshot, en français (format Fluent ; voir LOCALES.md à la racine du dépôt).

menu-capture = Capture d'écran
menu-window = Capture d'écran - fenêtre
menu-region = Capture d'écran - sélection
menu-record = Enregistrer l'écran
menu-record-region = Enregistrer l'écran - sélection
menu-record-stop = Arrêter l'enregistrement
# Pendant l'enregistrement ; { $time } : la durée, 0:12.
record-card-title = Enregistrement… { $time }
action-stop = Arrêter
record-done-title = Écran enregistré
record-done-body = { $time } · { $size }
size-kb = { $size } ko
size-mb = { $size } Mo
record-failed = Enregistrement raté : { $error }
record-no-ffmpeg = ffmpeg est introuvable (Réglages › ffmpeg)
record-copied = Vidéo copiée.
settings-label = Captures d'écran
setting-dir = Dossier
setting-dir-default = captures, à côté de config.yaml
setting-dir-help = Dossier des captures, créé au besoin. Un chemin relatif part du dossier de config.yaml.
card-title = Capture d'écran
# La première capture, et le nombre d'écrans en plus.
card-more-screens = { $count ->
    [one] { $name } (+{ $count } écran)
   *[other] { $name } (+{ $count } écrans)
}
action-annotate = Annoter
action-open = Ouvrir
action-folder = Dossier
action-copy = Copier
capture-failed = Capture ratée : { $error }
copy-failed = Copie ratée : { $error }
copied = Capture copiée.
no-screens = écrans introuvables : { $error }
cannot-capture = capture impossible : { $error }
clipboard-error = presse-papiers : { $error }
error-in = { $what } : { $error }
region-title = Pooka : sélection d'une zone
annotate-failed = Ouverture de l'éditeur impossible : { $error }
setting-print-screen = Touche Impr. écran
setting-print-screen-help = Ce que fait la touche Impr. écran, depuis n'importe quelle appli. Sous Windows 11, l'outil Capture de Windows la garde : Pooka propose de la lui retirer, et la lui rend avec « Rien ».
print-screen-off = Rien
print-screen-card-title = Touche Impr. écran
print-screen-card-body = L'outil Capture de Windows garde la touche Impr. écran. La lui retirer ? Ça change le réglage de Windows « Utiliser la touche Impr. écran pour ouvrir la capture d'écran » ; il revient avec « Rien » dans Réglages › Captures d'écran.
print-screen-take = La donner à Pooka
print-screen-keep = La laisser à Windows
print-screen-taken = La touche Impr. écran est à moi maintenant !
print-screen-failed = Réglage de Windows non changé : { $error }
no-window = aucune fenêtre à capturer
