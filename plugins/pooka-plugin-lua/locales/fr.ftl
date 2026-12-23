# pooka-plugin-lua, en français (format Fluent ; voir LOCALES.md à la racine du dépôt).

## Menu de l'avatar

menu-title = Scripts
menu-reload = Recharger les scripts
menu-open = Ouvrir le dossier des scripts

## Cartes

# Le × d'une carte dont le script veut savoir qu'on la ferme.
card-close = Fermer

## Réglages

settings-label = Scripts Lua
setting-dir = Dossier des scripts
setting-dir-placeholder = scripts/, à côté de config.yaml
setting-dir-help = Les fichiers .lua de ce dossier sont lancés, et relus dès qu'ils changent. Vide : le dossier scripts/ à côté de config.yaml.

## Bulles de l'avatar

# Après un rechargement : le nombre de scripts chargés sans erreur.
reloaded = { $count ->
    [0] Aucun script chargé.
    [one] Un script chargé.
   *[other] { $count } scripts chargés.
}
# L'erreur dit le fichier et la ligne, par exemple « bureau.lua:3: attempt to call a nil value ».
script-error = Erreur de script : { $error }
open-failed = Impossible d'ouvrir le dossier des scripts : { $error }

## Erreurs

error-api = l'API des scripts n'a pas pu être préparée : { $error }
error-read = { $file } illisible : { $error }
error-too-long = script arrêté après { $seconds } s de calcul (une boucle sans fin ?)
error-delay = délai invalide : { $seconds }
# Le format attendu reste en anglais : c'est ce qu'on tape dans le script.
error-at = timer.at : heure illisible « { $when } » (exemples : "17:30", "mon-fri 08:15", "sat,sun 10:00")
error-mood-arg = avatar.mood : un nom ou une table, pas { $kind }
error-hotkey-taken = hotkey.bind : « { $keys } » est déjà prise par un script
error-size = avatar.resize : taille illisible « { $size } » (exemples : 150, "120%")
error-menu = menu.choose : « { $item } » n'est pas dans le menu (voir menu.list)
error-no-answer = Pooka n'a pas répondu
error-key = { $function } : champ inconnu « { $key } »
error-card-item = { $field } : chaque élément est un libellé, ou une table avec son libellé et sa fonction
error-ask-arg = avatar.ask : une question (texte ou table), puis une fonction
error-ask-type = avatar.ask : type inconnu « { $kind } » (text, number, secret, choice, bool, range)
error-ha-off = ha : le plugin Home Assistant n'est pas actif ou pas réglé (Réglages › Home Assistant)
error-json = json.decode : { $error }
