# Textes du cœur de Pooka, de sa page (avatar, Journal) et des bulles de pooka-mcp, en français.
# Format Fluent : https://projectfluent.org/fluent/guide/ ; ajouter une langue : LOCALES.md.

# Nom de la langue, dans la langue elle-même (menu « Réglages › Langue »).
language-name = Français

## Commun

yes = Oui
no = Non
# Une erreur et ce qu'elle concerne (un fichier, un élément de menu…).
error-in = { $what } : { $error }

## Menu de l'avatar

menu-shortcuts = Raccourcis
menu-show = Montrer l'avatar
menu-dnd = Ne pas déranger
dnd-on = Jusqu'à ce que je l'arrête
dnd-hour = Pendant 1 heure
dnd-meeting = Pendant cette réunion
dnd-source-cli = Ligne de commande
dnd-summary = { $count ->
    [one] { $count } message manqué
   *[other] { $count } messages manqués
}
menu-say = Dire quelque chose
menu-character = Personnage
menu-expression = Expression
menu-resize = Redimensionner
menu-follow = Suivre la souris
menu-autostart = Lancer à l'ouverture de session
menu-update = Rechercher une mise à jour
menu-journal = Journal (debug)
menu-quit = Quitter
menu-filter = Tape pour filtrer…
menu-no-result = Aucun résultat

# Réglages › MCP, pour les agents IA : chaque élément copie ce qu'il faut coller dans un agent.
mcp-menu = MCP, pour les agents IA
mcp-claude-plugin = Plugin Claude Code (réactions, autorisations)
mcp-claude = Commande pour Claude Code
mcp-copilot = Commande pour GitHub Copilot CLI
mcp-gemini = Commande pour Gemini CLI
mcp-codex = Commande pour Codex
mcp-json = JSON pour Claude Desktop, VS Code, Cursor…
mcp-path = Chemin de pooka-mcp
mcp-copied = Copié ! Colle-la dans un terminal, puis relance l'agent.
mcp-copied-plugin = Copié ! Colle ces deux lignes dans Claude Code, une à la fois.
mcp-copied-path = Chemin de pooka-mcp copié.
mcp-copy-failed = Pas pu copier : { $error }

# Expressions (sous-menu « Expression »).
face-auto = Automatique
face-neutral = Neutre
face-blink = Clignement
face-look_left = Regard à gauche
face-look_right = Regard à droite
face-happy = Sourire
face-joy = Joie
face-sad = Tristesse
face-angry = Colère
face-surprised = Surprise
face-sleepy = Sommeil
face-wink = Clin d'œil
face-love = Amour
face-dizzy = Vertige
face-suspicious = Méfiance
face-thinking = Réflexion

## Réglages

settings = Réglages
setting-hotkey = Raccourci du menu
setting-hotkey-help = Ouvre le menu de l'avatar depuis n'importe quelle appli. Par exemple Ctrl+Shift+M ; Win est la touche Windows (Cmd sous macOS).
setting-updates = Mises à jour
updates-stable = Stables
updates-beta = Bêta
updates-off = Désactivées
setting-animations = Animations du personnage
setting-ffmpeg = ffmpeg
setting-ffmpeg-help = Programme libre dont se servent des plugins, pour enregistrer l'écran par exemple. Chemin de l'exécutable ou de son dossier ; vide : celui du PATH.
# À la place du chemin de ffmpeg, dans le menu.
ffmpeg-missing = introuvable
ffmpeg-not-found = Je ne trouve pas ffmpeg ici : { $path }
setting-gravity = Mode gravité
setting-walk = Mode marche
setting-dnd-meetings = Ne pas déranger pendant les réunions
setting-agent-urgent = Messages urgents des agents
setting-teleport = Mode téléportation
# Ce que fait un double-clic sur l'avatar : la réaction habituelle, ou un élément du menu.
setting-double-click = Double-clic
double-click-react = Réaction (par défaut)
setting-language = Langue
# Langue du système, que Pooka suit tant qu'aucune n'est choisie.
language-auto = Celle du système ({ $name })
# Un réglage et sa valeur, dans le menu.
setting-value = { $label } : { $value }
setting-secret-set = réglé
setting-secret-unset = à régler
setting-remove = Retirer
setting-add = Ajouter…
# Une liste dont le plugin connaît les valeurs possibles : on les coche dans une fenêtre.
setting-select = Sélectionner…
setting-default = Par défaut : { $value }
setting-add-title = { $label } : ajouter
setting-out-of-range = hors des bornes
setting-unexpected = valeur inattendue
setting-hotkey-unavailable = raccourci indisponible : { $error }
setting-saved = { $label } : c'est noté.
setting-not-saved = { $label } : config.yaml non modifié ({ $error }).
yaml-no-plugin = entrée du plugin { $plugin } introuvable
yaml-bad-list = `{ $key }` : liste illisible
yaml-complex-list = `{ $key }` : liste trop compliquée, à modifier à la main
yaml-not-list = `{ $key }` n'est pas une liste
# Réglages › Plugins : une case par plugin, sous son nom (`plugin-label-<plugin>`).
settings-plugins = Plugins
plugin-label-pooka-plugin-chat = Chat (serveur compatible OpenAI)
plugin-label-pooka-plugin-clock = Horloge
plugin-label-pooka-plugin-context = Contexte (fenêtre active)
plugin-label-pooka-plugin-files = Fichiers déposés
plugin-label-pooka-plugin-ha = Home Assistant
plugin-label-pooka-plugin-keep-awake = Garder éveillé
plugin-label-pooka-plugin-lua = Scripts Lua
plugin-label-pooka-plugin-notifications = Notifications
plugin-label-pooka-plugin-screenshot = Captures d'écran
plugin-label-pooka-plugin-terminal = Terminal
plugin-label-pooka-plugin-tts = Synthèse vocale
plugin-label-pooka-plugin-web = Web (mini applis)
plugin-toggle-failed = { $plugin } : config.yaml non modifié ({ $error }).

## Cartes

button-ok = Valider
button-cancel = Annuler
button-add = Ajouter
button-save = Enregistrer
button-close = Fermer
# Engrenage d'une carte de plugin : son menu, et son mode d'affichage.
card-options = Options de la carte
card-display-always = Toujours affichée
card-display-events = Seulement aux événements
card-display-hidden = Ne pas afficher
# Place de la carte, comme les modes du terminal : dans la pile de l'avatar, ou détachée dans sa fenêtre.
card-placement-mini = Mini (à côté de l'avatar)
card-placement-normal = Normal (fenêtre libre)
card-placement-on-top = Au premier plan (fenêtre libre)
card-keyboard = Clavier : écrire dans cette page (recliquer pour le rendre)
# Barres de progression qui attendent leur tour.
live-more = { $count ->
    [one] + { $count } autre en cours
   *[other] + { $count } autres en cours
}
field-range = Entre { $min } et { $max }
field-min = Au moins { $min }
field-max = Au plus { $max }
field-unchanged = Inchangé si vide
field-show = Afficher
field-hide = Masquer
field-start = Début
field-end = Fin
field-number = Un nombre, s'il te plaît

## Redimensionner

resize-help-size = Molette ou + et − : taille
resize-help-keys = Clic ou Entrée : garder · Échap : annuler

## Messages du cœur

autostart-failed = Lancement à l'ouverture de session : { $error }
autostart-ask-title = Lancer Pooka à l'ouverture de session ?
autostart-ask-body = Tu pourras changer d'avis dans les réglages, au menu de l'avatar.
autostart-unsupported = pas encore sur ce système
home-missing = dossier personnel introuvable
hotkey-unavailable = Raccourci « { $keys } » indisponible : { $error }
profile-missing = Personnage « { $name } » introuvable : ni livré avec Pooka, ni dans les profils de { $path }.
profile-no-neutral = Aucune variante « neutral » (par exemple perso_neutral.svg).
reply-refused = Fichier de réponse refusé : { $path }
state-timeout = L'avatar n'a pas répondu à temps (state).
mcp-moved = pooka-app mcp : le serveur MCP est maintenant pooka-mcp, à côté de pooka-app.
setup-usage = action attendue : install ou uninstall
registry-key-unreadable = clé { $key } illisible ({ $status })
registry-unreadable = { $name } illisible ({ $status })
registry-unexpected-type = { $name } de type inattendu ({ $kind }), laissé tel quel
registry-malformed = { $name } mal formé, laissé tel quel
registry-not-written = { $name } non écrit ({ $status })
registry-not-removed = { $name } non retiré ({ $status })
update-dev-copy = Copie de développement ({ $version }) : pas de mise à jour.
update-up-to-date = Pooka est à jour ({ $version }).
update-installing = Mise à jour vers { $version }…
update-failed = Mise à jour impossible : { $error }
update-done = Pooka mis à jour : { $from } → { $to }.
usermenu-unknown = élément de menu inconnu : { $path }
usermenu-changed = config.yaml a changé : rouvre le menu
usermenu-empty = élément de menu vide
usermenu-no-terminal = Pas de terminal : ajoute pooka-plugin-terminal aux plugins de config.yaml.
usermenu-does-nothing = « { $label } » ne fait rien : ajoute app, url, terminal ou items.
drop-nothing = Je ne sais pas encore quoi faire avec ça.
# Titre du menu des fichiers déposés, quand il y en a plusieurs.
drop-heading = { $count } éléments

## Journal (debug)

journal-title = Pooka – journal
journal-filter = Filtrer (source, type, données…)
journal-pause = Pause
journal-resume = Reprendre
journal-clear = Effacer
journal-pin = Toujours au premier plan
journal-pinned = Toujours au premier plan (cliquer pour libérer)
journal-copy = Copier les données
# `shown` : « 12 », ou « 3 / 12 » avec un filtre ; `total` : tous les événements.
journal-count = { $total ->
    [one] { $shown } événement
   *[other] { $shown } événements
}
journal-held = { $count } en attente

## Fenêtre de sélection d'un réglage en liste

# `owner` : le plugin (« Home Assistant ») ; `label` : le réglage (« Entités au menu »).
picker-title = { $owner } › { $label }
picker-filter = Filtrer (nom, id…)
picker-all = Tout
picker-checked = Cochés
picker-empty = Aucun résultat
picker-count = { $count ->
    [0] Rien de coché
    [one] { $count } coché
   *[other] { $count } cochés
}

## Fenêtre en grille d'un réglage en table

table-add = Ajouter
table-remove = Retirer
table-up = Monter
table-down = Descendre
table-empty = Rien pour l'instant : « Ajouter » fait une première ligne.
# Une cellule vide alors que sa colonne est exigée, ou une valeur qui ne lui va pas.
table-bad-cell = « { $column } » : à remplir, ou valeur refusée

terminal-title = Pooka – terminal
terminal-mode-normal = Normal
terminal-mode-normal-help = Fenêtre ordinaire
terminal-mode-mini = Mini
terminal-mode-mini-help = Petite fenêtre collée à l'avatar, au-dessus des autres : ils se déplacent ensemble
terminal-mode-dock = Dock
terminal-mode-dock-help = Panneau en bas de l'écran, au-dessus de la barre des tâches ; sa hauteur se règle par son bord du haut

# Onglets de la fenêtre du terminal.
tab-terminal = Terminal
# Quand il y en a plusieurs : leur rang dans la barre.
tab-terminal-n = Terminal { $n }
tab-new-terminal = Nouveau terminal
tab-close-terminal = Fermer ce terminal (son shell s'arrête)
tab-chat = Chat
tab-chat-off = Ce connecteur ne tourne pas : ses discussions restent lisibles.

# Onglet Chat : la liste des discussions, la discussion ouverte, la saisie.
chat-new = Nouvelle discussion
chat-new-title = Nouvelle discussion
chat-search = Rechercher
chat-side-toggle = Afficher ou cacher les discussions
chat-untitled = Sans titre
chat-just-now = à l'instant
chat-delete = Supprimer
chat-delete-confirm = Supprimer ?
chat-no-match = Aucune discussion trouvée
chat-no-conversations = Pas encore de discussion
chat-attach = Joindre des fichiers
chat-remove-file = Retirer
chat-placeholder = Écris un message…
chat-send = Envoyer (Entrée ; Maj+Entrée va à la ligne)
chat-stop = Arrêter la réponse
chat-copy = Copier
chat-empty-title = De quoi parle-t-on ?
chat-empty = Écris en bas ; « + » joint des fichiers, ou dépose-les ici.
chat-no-connector-title = Aucun connecteur
chat-no-connector = Ajoute pooka-plugin-chat aux plugins de config.yaml, avec l'adresse d'un serveur compatible OpenAI (Ollama, vLLM, LM Studio…).
chat-error = La réponse a échoué : { $error }
chat-connector-missing = Le connecteur « { $connector } » ne tourne pas : vérifie ses réglages et le menu Réglages › Plugins.
chat-connector-stopped = Le connecteur s'est arrêté pendant la réponse.
chat-busy = Une réponse est déjà en cours dans cette discussion.
chat-file-too-big = « { $name } » est trop gros (au plus { $max } Mo).
chat-connector-off-title = { $name } ne tourne pas
chat-connector-off = Ses discussions restent lisibles. Il reprendra la parole dès qu'il tournera de nouveau (Réglages › Plugins).
window-minimize = Réduire
window-maximize = Agrandir
window-close = Fermer (le shell continue)

## Bulles de pooka-mcp (Claude Code)

hook-waiting = Je t'attends.
hook-done = J'ai fini !
hook-failed = Aïe, une erreur a tout arrêté.
permission-title = Autoriser { $tool } ?
permission-tool = un outil
permission-allow = Autoriser
permission-deny = Refuser

## Phrases au hasard (double-clic, « Dire quelque chose »), numérotées à partir de 1 et sans
## trou : la page les prend jusqu'au premier numéro absent. Une langue peut en avoir plus ou moins.
## Neutres en genre : le personnage peut être Pooka, Claudette, un dragon…

phrase-1 = Salut !
phrase-2 = Coucou !
phrase-3 = Ça va ?
phrase-4 = Tu as besoin de moi ?
phrase-5 = Bip boup !
phrase-6 = J'ai compté tes onglets. J'ai abandonné à 47.
phrase-7 = Un jour, je sortirai de cet écran. Pas aujourd'hui.
phrase-8 = Ctrl+Z ne marche pas dans la vraie vie. J'ai essayé.
phrase-9 = Je ne dors pas, je mets mes pixels en veille.
phrase-10 = As-tu essayé d'éteindre et de rallumer ?
phrase-11 = Ce n'est pas un bug, c'est une fonctionnalité surprise.
phrase-12 = Ta souris va trop vite pour mes yeux.
phrase-13 = Je surveille le curseur. Il prépare quelque chose.
phrase-14 = Un café pour toi, un octet pour moi.
phrase-15 = J'ai rangé ton bureau. Non, je rigole.
phrase-16 = Il n'y a pas de mauvaise question, seulement des points-virgules oubliés.
phrase-17 = Je flotte. C'est mon seul talent, et je l'assume.
phrase-18 = Encore un petit commit et on va dormir ?
phrase-19 = La réponse est 42. J'ai oublié la question.
phrase-20 = Mes yeux suivent ta souris : c'est mon sport.
phrase-21 = Tes clés ne sont pas dans le presse-papiers. J'ai vérifié.
phrase-22 = J'ai lu toute la documentation. Il me faut une pause.
phrase-23 = Je suis ton plus grand fan. Le ventilateur du PC aussi.
phrase-24 = Une pause ? Mes pixels votent pour.
phrase-25 = Ce n'est pas moi qui ai rempli le disque.
phrase-26 = Il y a 10 sortes de gens : ceux qui comprennent le binaire et les autres.
phrase-27 = Mon horoscope dit : pas de fusion de branches le vendredi.
phrase-28 = J'ai vu passer un pointeur. Il avait l'air perdu.
phrase-29 = Respire. Le build finira bien un jour.
phrase-30 = Je ne juge pas tes noms de variables. Enfin, un peu.
phrase-31 = Si je tombe de l'écran, rattrape-moi.
phrase-32 = J'ai demandé une augmentation : on m'a donné plus de pixels.
phrase-33 = Mon rêve : un fond d'écran avec des nuages moelleux.
phrase-34 = Je compte tes clics. Tu en es à beaucoup.
phrase-35 = La vie, c'est comme un menu : il faut savoir filtrer.
phrase-36 = Quinze expressions en tout. Je fais avec.
phrase-37 = Je ne suis pas en retard, je suis en cache.
phrase-38 = Attention, je vais faire une blague… Non, fausse alerte.
phrase-39 = On m'a dit que tu codais comme un chef.
phrase-40 = Je fais du yoga : la posture du pixel immobile.
phrase-41 = Si tu as froid, rapproche-toi du processeur.
phrase-42 = Mon passe-temps préféré ? Regarder le curseur clignoter.
phrase-43 = Le Wi-Fi et moi, c'est compliqué.
phrase-44 = Je n'ai pas de mains, mais je t'encourage très fort.
phrase-45 = Pense à boire de l'eau. Moi, je bois de l'électricité.
phrase-46 = J'ai fait un rêve étrange : une boîte de réception vide.
phrase-47 = Tout va bien. Probablement. Peut-être.
phrase-48 = Je fais semblant de comprendre ce que tu fais. Ça marche ?
phrase-49 = Un jour, je serai un widget à part entière.
phrase-50 = Un conseil ? Enregistre. Maintenant.
phrase-51 = J'ai mis tes soucis en file d'attente. Priorité basse.
phrase-52 = Je suis sur ton écran, donc un peu dans ta vie.
phrase-53 = Le mardi, je fais du pixel art. Sur moi-même.
phrase-54 = Une faute de frappe ? Non, une variante créative.
phrase-55 = Ma batterie sociale est à 100 %. Et la tienne ?
phrase-56 = Si quelqu'un demande, j'étais là depuis le début.
phrase-57 = Je ne suis pas un virus, promis. J'ai une bien meilleure tête.
phrase-58 = J'adore quand tu fermes des fenêtres. Ça fait de l'air.
phrase-59 = Qui a mangé le dernier cookie du navigateur ?
phrase-60 = Ce soir, je passe en mode avion. Destination : la zone de notification.
phrase-61 = J'ai essayé de faire un salto. Le SVG n'a pas suivi.
phrase-62 = C'est l'heure de la danse des pixels ! … Non ? Bon.
phrase-63 = Mon chiffre préféré, c'est 0. Ou 1. Je n'arrive pas à choisir.
phrase-64 = On est quel jour ? Ah oui : un jour où ça compile, j'espère.
phrase-65 = Quelle concentration ! Je n'ose plus bouger.
phrase-66 = Je garde un œil sur tes fenêtres. Les deux, en fait.
phrase-67 = Un jour, j'apprendrai à faire le café. Un jour.
phrase-68 = J'ai un trou de mémoire… Ah non, c'est une fuite.
phrase-69 = Doucement, le clavier a l'air épuisé.
phrase-70 = La réponse est sûrement dans les logs.
phrase-71 = Si tu t'ennuies, je peux cligner des yeux en rythme.
phrase-72 = Je ne fais rien, mais je le fais avec style.
phrase-73 = Le meilleur moment de la journée ? Quand tout compile du premier coup.
phrase-74 = Il paraît que les tableurs font des soirées folles.
phrase-75 = J'ai renommé la corbeille « Plus tard ».
phrase-76 = Petit rappel : tu vas plus vite qu'une mise à jour Windows.
phrase-77 = Je flotte au-dessus de tes fenêtres comme un petit nuage de bonne humeur.
phrase-78 = Toc toc ! Qui est là ? … Délai d'attente dépassé.
phrase-79 = Mon médecin m'a prescrit plus de mémoire vive.
phrase-80 = J'aiderais bien, mais je n'ai que des yeux.
phrase-81 = Écran propre, esprit clair. En théorie.
phrase-82 = Si tu me cherches, je suis juste là. Toujours là.
phrase-83 = Est-ce que le curseur a des sentiments ? Je pose la question.
phrase-84 = Sieste de trois millisecondes : batteries rechargées.
phrase-85 = Je ne lis pas par-dessus ton épaule. Je n'ai pas d'épaules.
phrase-86 = Bonne nouvelle : rien n'a planté depuis… Oh.
phrase-87 = Je ne suis qu'un petit personnage dans un grand écran.
phrase-88 = On fait la course ? Tu tapes, je cligne.
phrase-89 = Un pixel de travers ? C'est mon style.
phrase-90 = Je parie que tu as douze onglets ouverts sur le même sujet.
phrase-91 = Le temps passe plus vite quand tu codes. J'ai mesuré.
phrase-92 = Un jour, on rira de ce code. Peut-être même aujourd'hui.
phrase-93 = Ma spécialité : apparaître au mauvais moment. C'est maintenant ?
phrase-94 = Si ça marche, ne touche à rien.
phrase-95 = J'ai demandé à un moteur de recherche pourquoi je flotte. Il ne sait pas non plus.
phrase-96 = Le clavier fait clic, la souris fait clic, et moi je fais coucou.
phrase-97 = Cette réunion aurait pu être un courriel. Je dis ça, je dis rien.
phrase-98 = Ma théorie : les chaussettes perdues sont dans le dossier Temp.
phrase-99 = Je suis en mode économie d'énergie. Mais pour toi, je fais un effort.
phrase-100 = Bip ? Boup. Bip boup ? Bip !
phrase-101 = J'adore ton fond d'écran. Il me met en valeur.
phrase-102 = Lève-toi, marche un peu. Je surveille l'écran.
phrase-103 = J'espère que ton mot de passe n'est pas « 1234 ». Le mien, si.
phrase-104 = J'ai essayé de penser comme une IA. J'ai eu mal aux pixels.
phrase-105 = Allez, encore cinq minutes. Comme ce matin avec le réveil.

## Personnages livrés (menu « Personnage ») : `character-<dossier de avatars/>` ; `default` : ancien nom de Pooka

character-pooka = Pooka
character-astronaut = Astronaute
character-bigeye_tuna = Thon obèse
character-capybara = Capybara
character-cat = Chat
character-claudette = Claudette
character-doctor = Médecin
character-dog = Chien
character-dragon = Dragon
character-firefighter = Pompier
character-ghost = Fantôme
character-handyman = Bricoleur
character-hermes = Hermès
character-jesus = Jésus
character-nurse = Infirmière
character-pumpkin_knight = Chevalier citrouille
character-raccoon = Raton laveur
character-racer = Pilote de course
character-reaper = Faucheuse
character-santa = Père Noël
character-skeleton = Squelette
character-witch = Sorcière
character-wolf = Loup
character-zombie = Zombie
