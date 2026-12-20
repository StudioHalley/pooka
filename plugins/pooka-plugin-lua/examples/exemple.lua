-- Scripts de Pooka (Lua 5.4). Chaque fichier .lua de ce dossier est lancé au démarrage, et tout est
-- relu dès qu'un fichier change. Les modules partagés vont dans lib/ (require "nom").
-- Mode d'emploi complet : README du plugin pooka-plugin-lua.
--
-- Retirez les « -- » devant un exemple pour l'essayer.

-- Un élément dans le menu de l'avatar, sous « Scripts » (il peut aussi servir au double-clic :
-- Réglages › Double-clic).
-- menu.add("Bonjour", function()
--   avatar.say("Bonjour !", "happy")
-- end)

-- Une touche globale.
-- hotkey.bind("Ctrl+Alt+K", function()
--   avatar.emote("wink")
-- end)

-- Réagir à la fenêtre au premier plan (plugin Contexte).
-- on("window.focus", function(e)
--   if (e.data.app or ""):find("Telegram") then
--     avatar.say("Encore Telegram ?", "surprised")
--   end
-- end)

-- Une minuterie : rappel toutes les heures.
-- timer.every(3600, function()
--   avatar.say("Une pause ?", "sleepy")
-- end)

-- Le web et JSON.
-- menu.add("Blague", function()
--   local body, status = http.get("https://icanhazdadjoke.com/", { Accept = "application/json" })
--   if status == 200 then avatar.say(json.decode(body).joke) end
-- end)
