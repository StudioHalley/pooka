use std::time::Duration;

use serde_json::{json, Value};

use super::*;
use crate::engine::{matches, unique_id, Engine, Schedule};

fn french() {
    pooka_i18n::init(LOCALES, Some("fr"));
}

/// Pooka ne répond pas.
fn nobody() -> Ask {
    Rc::new(|_, _, _| Err("personne".into()))
}

fn engine(script: &str) -> Engine {
    french();
    Engine::from_sources(vec![("test.lua".into(), Ok(script.into()))], None, nobody())
}

/// Les notifications envoyées, de cette méthode-là.
fn sent(engine: &mut Engine, method: &str) -> Vec<Value> {
    engine.take_outbox().into_iter().filter(|(m, _)| m == method).map(|(_, p)| p).collect()
}

fn says(engine: &mut Engine) -> Vec<String> {
    sent(engine, "notifications/pooka/command").into_iter().filter(|c| c["kind"] == "say").map(|c| c["text"].as_str().unwrap().to_string()).collect()
}

fn event(kind: &str, data: Value) -> Value {
    // Un événement daté de maintenant + 1 s : jamais pris pour un rappel de l'état courant.
    let time = SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64 + 1000;
    json!({ "seq": 1, "v": 1, "time": time, "source": "pooka-plugin-context", "type": kind, "data": data })
}

#[test]
fn langues_completes() {
    let problems = pooka_i18n::check_crate(LOCALES, env!("CARGO_MANIFEST_DIR"), &[]);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn motifs_comme_le_coeur() {
    assert!(matches("*", "window.focus"));
    assert!(matches("window.*", "window.focus"));
    assert!(!matches("window.*", "activity.away"));
    assert!(matches("window.focus", "window.focus"));
    assert!(!matches("window.focus", "window.focused"));
}

#[test]
fn declarations_envoyees_au_chargement() {
    let mut e = engine(
        r#"
        on("window.*", function(e) end)
        on("activity.away", function(e) end)
        on("window.*", function(e) end)
        menu.add("Lumière", function() end)
        menu.add("Lumière", function() end)
        hotkey.bind("Ctrl+Alt+K", function() end)
        "#,
    );
    assert!(e.take_errors().is_empty());
    let out = e.take_outbox();
    let find = |m: &str| out.iter().find(|(method, _)| method == m).map(|(_, p)| p.clone()).unwrap();
    assert_eq!(find("notifications/pooka/subscribe"), json!({ "types": ["activity.away", "window.*"] }));
    assert_eq!(find("notifications/pooka/hotkeys"), json!({ "items": [{ "keys": "Ctrl+Alt+K", "item": "hotkey:Ctrl+Alt+K" }] }));
    let menu = find("notifications/pooka/menu");
    let sub = &menu["items"][0];
    assert_eq!(sub["label"], "Scripts");
    let ids: Vec<&str> = sub["items"].as_array().unwrap().iter().map(|i| i["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["script:Lumière", "script:Lumière (2)", "reload", "open"]);
}

#[test]
fn ids_stables_tires_du_libelle() {
    assert_eq!(unique_id(&[], "Bureau"), "script:Bureau");
    assert_eq!(unique_id(&["script:Bureau", "script:Bureau (2)"], "Bureau"), "script:Bureau (3)");
}

#[test]
fn evenement_menu_et_touche_appellent_le_script() {
    let mut e = engine(
        r#"
        on("window.focus", function(e) avatar.say("focus " .. e.data.app, "happy") end)
        menu.add("Bonjour", function() avatar.say("bonjour") end)
        hotkey.bind("Ctrl+Alt+K", function() avatar.emote("wink", 3) end)
        "#,
    );
    e.take_outbox();
    e.event(event("window.focus", json!({ "app": "Code", "title": null })));
    let commands = sent(&mut e, "notifications/pooka/command");
    assert_eq!(commands, [json!({ "kind": "say", "text": "focus Code", "emotion": "happy" })]);
    e.event(event("activity.away", json!({})));
    assert!(e.take_outbox().is_empty(), "type non suivi");
    assert!(e.choose("script:Bonjour"));
    assert_eq!(says(&mut e), ["bonjour"]);
    assert!(e.choose("hotkey:Ctrl+Alt+K"));
    assert_eq!(sent(&mut e, "notifications/pooka/command"), [json!({ "kind": "emote", "emotion": "wink", "seconds": 3.0 })]);
    assert!(!e.choose("script:Inconnu"));
    assert!(e.take_errors().is_empty());
}

#[test]
fn rappel_de_l_etat_courant_garde_sans_appeler() {
    let mut e = engine(
        r#"
        on("window.focus", function(e) avatar.say("appelé") end)
        menu.add("Dernier", function() avatar.say(events.last("window.focus").data.app) end)
        "#,
    );
    e.take_outbox();
    let mut old = event("window.focus", json!({ "app": "Code" }));
    old["time"] = json!(1);
    e.event(old);
    assert!(says(&mut e).is_empty(), "un rappel n'appelle personne");
    assert!(e.choose("script:Dernier"));
    assert_eq!(says(&mut e), ["Code"], "mais il est gardé pour events.last");
}

#[test]
fn humeur_par_nom_ou_par_valeurs() {
    let mut e = engine(
        r#"
        avatar.mood("happy", { talking = true })
        avatar.mood({ smile = 0.8 }, { seconds = 5 })
        avatar.move("center")
        "#,
    );
    let commands = sent(&mut e, "notifications/pooka/command");
    assert_eq!(commands[0], json!({ "kind": "mood", "mood": "happy", "talking": true }));
    assert_eq!(commands[1], json!({ "kind": "mood", "values": { "smile": 0.8 }, "seconds": 5.0 }));
    assert_eq!(commands[2], json!({ "kind": "move", "to": "center" }));
}

#[test]
fn erreurs_avec_fichier_et_ligne() {
    french();
    let mut e = Engine::from_sources(
        vec![
            ("casse.lua".into(), Ok("local x = \n nil + 1".into())),
            ("syntaxe.lua".into(), Ok("if then".into())),
            ("bon.lua".into(), Ok("menu.add('A', function() local t = nil; t.x = 1 end)".into())),
        ],
        None,
        nobody(),
    );
    let errors = e.take_errors();
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert!(errors[0].starts_with("casse.lua:2:"), "{}", errors[0]);
    assert!(errors[1].starts_with("syntaxe.lua:1:"), "{}", errors[1]);
    assert_eq!(e.loaded, ["bon.lua"]);
    // Le script qui marche est bien là, malgré les autres ; son erreur à l'appel est rangée.
    assert!(e.choose("script:A"));
    let errors = e.take_errors();
    assert!(errors[0].starts_with("bon.lua:1:"), "{errors:?}");
}

#[test]
fn boucle_sans_fin_arretee() {
    french();
    let mut e = engine("menu.add('Boucle', function() while true do end end)");
    let start = std::time::Instant::now();
    assert!(e.choose("script:Boucle"));
    assert!(start.elapsed() < engine::LIMIT + Duration::from_secs(2));
    let errors = e.take_errors();
    assert!(errors[0].contains("arrêté après 5 s"), "{errors:?}");
}

#[test]
fn minuteries() {
    let mut e = engine(
        r#"
        n = 0
        timer.after(0, function() avatar.say("une fois") end)
        local id
        id = timer.every(0, function() n = n + 1; avatar.say("répétée " .. n); timer.cancel(id) end)
        timer.after(3600, function() end)
        "#,
    );
    e.take_outbox();
    let next = e.tick().unwrap();
    assert_eq!(says(&mut e), ["une fois"]);
    // La répétée attend au moins MIN_EVERY ; l'heure, elle, reste.
    assert!(next <= engine::MIN_EVERY, "{next:?}");
    std::thread::sleep(engine::MIN_EVERY);
    let next = e.tick().unwrap();
    assert_eq!(says(&mut e), ["répétée 1"]);
    assert!(next > Duration::from_secs(3000), "la répétée s'est annulée, reste l'heure : {next:?}");
}

/// Une heure locale : 2026-12-21 est un lundi.
fn le(day: u32, time: &str) -> chrono::NaiveDateTime {
    chrono::NaiveDate::from_ymd_opt(2026, 12, day).unwrap().and_time(chrono::NaiveTime::parse_from_str(time, "%H:%M:%S").unwrap())
}

#[test]
fn horaires_de_timer_at() {
    let at = |text: &str, now| Schedule::parse(text).unwrap().next_after(now);
    assert_eq!(at("17:30", le(21, "09:00:00")), le(21, "17:30:00"));
    assert_eq!(at("17:30", le(21, "17:30:00")), le(22, "17:30:00"), "l'heure exacte est passée");
    assert_eq!(at("7:05:30", le(21, "08:00:00")), le(22, "07:05:30"));
    // Vendredi soir : lundi.
    assert_eq!(at("mon-fri 08:15", le(25, "09:00:00")), le(28, "08:15:00"));
    assert_eq!(at("SAT,sun 10:00", le(21, "09:00:00")), le(26, "10:00:00"));
    // Plage qui passe par dimanche.
    assert_eq!(at("fri-mon 09:00", le(22, "08:00:00")), le(25, "09:00:00"));
    assert_eq!(at("fri-mon 09:00", le(27, "10:00:00")), le(28, "09:00:00"));
    for bad in ["", "25:00", "17h30", "lun-ven 17:30", "mon-fri", "mon 17:30 x", "mon-xyz 17:30"] {
        assert_eq!(Schedule::parse(bad), None, "{bad}");
    }
}

#[test]
fn timer_at_a_l_heure_dite() {
    let mut e = engine(r#"timer.at("mon-fri 17:30", function() avatar.say("Fin de journée !") end)"#);
    e.take_outbox();
    // Premier tour : la prochaine fois est calculée, rien n'est appelé.
    let next = e.tick_at(le(21, "17:29:50")).unwrap();
    assert!(next <= Duration::from_secs(10), "{next:?}");
    assert!(says(&mut e).is_empty());
    e.tick_at(le(21, "17:30:01"));
    assert_eq!(says(&mut e), ["Fin de journée !"]);
    e.tick_at(le(21, "17:30:30"));
    assert!(says(&mut e).is_empty(), "une seule fois par jour");
    // Relue souvent : une mise en veille n'arrête pas l'heure du mur.
    assert!(e.tick_at(le(21, "18:00:00")).unwrap() <= Duration::from_secs(20));
    // PC en veille à l'heure dite, réveillé bien plus tard : pas de rappel en retard.
    e.tick_at(le(22, "19:00:00"));
    assert!(says(&mut e).is_empty());
    e.tick_at(le(23, "17:30:00"));
    assert_eq!(says(&mut e), ["Fin de journée !"]);
}

#[test]
fn timer_at_heure_illisible() {
    let mut e = engine(r#"timer.at("17h30", function() end)"#);
    let errors = e.take_errors();
    assert!(errors[0].contains("timer.at") && errors[0].contains("17h30"), "{errors:?}");
}

#[test]
fn json_et_journal() {
    let mut e = engine(
        r#"
        local t = json.decode('{"a": [1, 2], "b": null}')
        log("a", #t.a, t.b == nil)
        print(json.encode({ x = true }))
        emit("lua.test", { ok = true })
        "#,
    );
    assert!(e.take_errors().is_empty());
    let events = sent(&mut e, "notifications/pooka/event");
    assert_eq!(events[0], json!({ "type": "lua.log", "data": { "text": "a\t2\ttrue" } }));
    assert_eq!(events[1], json!({ "type": "lua.log", "data": { "text": "{\"x\":true}" } }));
    assert_eq!(events[2], json!({ "type": "lua.test", "data": { "ok": true } }));
}

#[test]
fn dossier_par_defaut_a_cote_de_config() {
    let data = PathBuf::from("C:/Users/x/AppData/Roaming/pooka/data/pooka-plugin-lua");
    assert_eq!(scripts_dir(&json!({}), Some(data.clone())), Some(PathBuf::from("C:/Users/x/AppData/Roaming/pooka/scripts")));
    assert_eq!(scripts_dir(&json!({ "dir": "  " }), Some(data.clone())), Some(PathBuf::from("C:/Users/x/AppData/Roaming/pooka/scripts")));
    assert_eq!(scripts_dir(&json!({ "dir": "D:/mes-scripts" }), Some(data)), Some(PathBuf::from("D:/mes-scripts")));
}

#[test]
fn dossier_neuf_avec_l_exemple_qui_ne_fait_rien() {
    let dir = std::env::temp_dir().join(format!("pooka-lua-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    prepare(&dir);
    assert!(dir.join("lib").is_dir());
    let before = fingerprint(&dir);
    assert_eq!(before.len(), 1);
    french();
    let mut e = Engine::load(&dir, nobody());
    assert_eq!(e.loaded, ["exemple.lua"]);
    assert!(e.take_errors().is_empty());
    let menu = sent(&mut e, "notifications/pooka/menu");
    assert_eq!(menu[0]["items"][0]["items"].as_array().unwrap().len(), 2, "Recharger et Ouvrir seulement");
    // Un module de lib/ se charge par require, et compte dans l'empreinte.
    std::fs::write(dir.join("lib").join("outils.lua"), "return { nom = 'outils' }").unwrap();
    std::fs::write(dir.join("a.lua"), "local o = require 'outils'; menu.add(o.nom, function() end)").unwrap();
    assert_ne!(fingerprint(&dir), before);
    let mut e = Engine::load(&dir, nobody());
    assert!(e.take_errors().is_empty());
    let menu = sent(&mut e, "notifications/pooka/menu");
    assert_eq!(menu[0]["items"][0]["items"][0]["id"], "script:outils");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ne_pas_deranger() {
    let mut e = engine(r#"avatar.dnd(true) avatar.dnd("45m") avatar.say("feu", nil, { urgent = true })"#);
    let commands = sent(&mut e, "notifications/pooka/command");
    let dnd: Vec<&str> = commands.iter().filter(|c| c["kind"] == "dnd").map(|c| c["state"].as_str().unwrap()).collect();
    assert_eq!(dnd, ["on", "45m"]);
    assert!(commands.iter().any(|c| c["text"] == "feu" && c["urgent"] == true));
}

#[test]
fn piloter_l_avatar() {
    let mut e = engine(
        r#"
        avatar.show() avatar.hide()
        avatar.resize(150) avatar.resize("120%")
        avatar.character("hermes")
        avatar.move("cursor") avatar.move("center", { screen = 2 })
        progress.set("copie", "Copie", 0.4, "4 / 10")
        progress.done("copie", "Fini")
        progress.set("envoi", "Envoi")
        progress.fail("envoi")
        "#,
    );
    assert!(e.take_errors().is_empty());
    assert_eq!(
        sent(&mut e, "notifications/pooka/command"),
        [
            json!({ "kind": "show" }),
            json!({ "kind": "hide" }),
            json!({ "kind": "resize", "size": 150.0, "relative": false }),
            json!({ "kind": "resize", "size": 120.0, "relative": true }),
            json!({ "kind": "profile", "name": "hermes" }),
            json!({ "kind": "move", "to": "cursor" }),
            json!({ "kind": "move", "to": "center", "screen": 2 }),
            json!({ "kind": "progress", "id": "copie", "title": "Copie", "text": "4 / 10", "value": 0.4, "state": "running" }),
            json!({ "kind": "progress", "id": "copie", "title": "Copie", "text": "Fini", "value": 1.0, "state": "done" }),
            json!({ "kind": "progress", "id": "envoi", "title": "Envoi", "text": null, "value": null, "state": "running" }),
            json!({ "kind": "progress", "id": "envoi", "title": "Envoi", "text": null, "value": null, "state": "error" }),
        ]
    );
    let mut e = engine("avatar.resize('grand')");
    assert!(e.take_errors()[0].contains("« grand »"));
}

#[test]
fn questions_a_pooka() {
    french();
    let asked = Rc::new(std::cell::RefCell::new(Vec::new()));
    let seen = asked.clone();
    let ask: Ask = Rc::new(move |method, params, before| {
        seen.borrow_mut().push((method.to_string(), params.clone(), before.len()));
        Ok(match method {
            "pooka/state" => json!({ "do_not_disturb": true, "character": { "id": "pooka" } }),
            "pooka/menu_list" => json!({ "items": [{ "id": "say", "path": "Dire quelque chose", "label": "Dire quelque chose" }] }),
            _ => json!({ "chosen": params["item"] == "say" }),
        })
    });
    let script = r#"
        avatar.dnd(true)
        if avatar.state().do_not_disturb then avatar.say(avatar.state().character.id) end
        menu.choose(menu.list()[1].id)
        menu.choose("Absent")
    "#;
    let mut e = Engine::from_sources(vec![("test.lua".into(), Ok(script.into()))], None, ask);
    assert_eq!(e.take_errors(), ["menu.choose : « Absent » n'est pas dans le menu (voir menu.list)"]);
    let asked = asked.borrow();
    // La commande d'avant part avant la question ; la bulle, avant la suivante.
    assert_eq!(asked.iter().map(|(m, _, n)| (m.as_str(), *n)).collect::<Vec<_>>(), [("pooka/state", 1), ("pooka/state", 0), ("pooka/menu_list", 1), ("pooka/menu_choose", 0), ("pooka/menu_choose", 0)]);
    let mut e = engine("avatar.state()");
    assert!(e.take_errors()[0].contains("personne"));
}

#[test]
fn carte_avec_boutons_et_curseur() {
    let mut e = engine(
        r#"
        card.show({
          id = "lampe", title = "Lampe", checklist = { { text = "a", done = true } }, stats = {},
          buttons = { { "Allumer", function() avatar.say("allumée") end }, { label = "Copier", icon = "copy", close = true, fn = function() avatar.say("copiée") end }, "Plus tard" },
          sliders = { { label = "☀", max = 50, fn = function(v) card.update("lampe", { body = "à " .. v }) end } },
          on_close = function() avatar.say("fermée") end,
        })
        "#,
    );
    assert_eq!(e.take_errors(), Vec::<String>::new());
    let shown = sent(&mut e, "notifications/pooka/card");
    assert_eq!(
        shown,
        [json!({ "event": true, "open": true, "urgent": false, "card": {
            "id": "lampe", "title": "Lampe", "checklist": [{ "text": "a", "done": true }], "stats": [],
            "actions": [{ "id": "button:1", "label": "Allumer" }, { "id": "button:2", "label": "Copier", "icon": "copy" }, { "id": "button:3", "label": "Plus tard" }],
            "sliders": [{ "id": "slider:1", "label": "☀", "max": 50, "value": 0.0 }],
            "menu": [{ "id": "close", "label": "Fermer" }],
        } })]
    );
    e.action("lampe", "button:1", Value::Null);
    assert_eq!(says(&mut e), ["allumée"]);
    e.action("lampe", "slider:1", json!(30));
    let updated = sent(&mut e, "notifications/pooka/card");
    assert_eq!(updated[0]["card"]["body"], "à 30");
    assert_eq!(updated[0]["card"]["actions"].as_array().unwrap().len(), 3, "le reste est gardé");
    assert!(updated[0].get("event").is_none(), "une mise à jour ne rouvre pas la carte");
    e.action("lampe", "close", Value::Null);
    let out = e.take_outbox();
    assert_eq!(out[0].1, json!({ "card": { "id": "lampe", "remove": true } }));
    assert_eq!(out[1].1["text"], "fermée");
    e.action("lampe", "button:1", Value::Null);
    assert!(e.take_outbox().is_empty(), "carte partie");
    assert!(e.take_errors().is_empty());
}

#[test]
fn carte_simple_et_rechargement() {
    let mut e = engine("local id = card.show({ title = 'Bonjour' }) log(id) log(tostring(card.update('absente', {})))");
    let out = e.take_outbox();
    let card = &out.iter().find(|(m, _)| m == "notifications/pooka/card").unwrap().1;
    assert_eq!(card["open"], false, "rien à cliquer : elle s'efface seule");
    e.close();
    assert_eq!(sent(&mut e, "notifications/pooka/card"), [json!({ "card": { "id": card["card"]["id"], "remove": true } })]);
    let mut e = engine("card.show({ titre = 'Bonjour' })");
    assert_eq!(e.take_errors(), ["card.show : champ inconnu « titre »"]);
    let mut e = engine("card.show({ buttons = { 3 } })");
    assert!(e.take_errors()[0].starts_with("buttons :"));
}

#[test]
fn questions_a_l_utilisateur() {
    let mut e = engine(
        r#"
        local function tell(v) avatar.say(tostring(v)) end
        avatar.ask("Ton nom ?", tell)
        avatar.ask({ title = "On y va ?", buttons = { "Oui", "Non" }, seconds = 10, urgent = true }, tell)
        avatar.ask({ title = "Lampe", options = { "Bureau", { value = "s", label = "Salon" } } }, tell)
        menu.add("Demander", function() avatar.ask({ title = "Combien ?", type = "number", min = 1 }, tell) end)
        "#,
    );
    assert!(e.take_errors().is_empty());
    let asked = sent(&mut e, "notifications/pooka/input");
    let id = |i: usize| asked[i]["id"].as_str().unwrap().to_string();
    assert_eq!(asked[0]["field"], json!({ "type": "text" }));
    assert_eq!((&asked[0]["seconds"], &asked[0]["focus"]), (&json!(120.0), &json!(false)));
    assert_eq!((&asked[1]["choices"], &asked[1]["urgent"], &asked[1]["seconds"]), (&json!(["Oui", "Non"]), &json!(true), &json!(10)));
    assert!(asked[1].get("field").is_none());
    assert_eq!(asked[2]["field"]["type"], "choice");
    e.answer(&id(0), json!("Pat"));
    e.answer(&id(1), Value::Null);
    e.answer(&id(0), json!("encore"));
    assert_eq!(says(&mut e), ["Pat", "nil"], "une seule réponse par question");
    e.choose("script:Demander");
    assert_eq!(sent(&mut e, "notifications/pooka/input")[0]["focus"], true, "choisi au menu : le clavier vient");
    let mut e = engine("avatar.ask({ title = 'x', type = 'date' }, print)");
    assert!(e.take_errors()[0].contains("« date »"));
}

#[test]
fn home_assistant() {
    french();
    let asked = Rc::new(std::cell::RefCell::new(Vec::new()));
    let seen = asked.clone();
    let ask: Ask = Rc::new(move |_, params, _| {
        let request = &params["request"];
        seen.borrow_mut().push(request.clone());
        Ok(match request["call"].as_str() {
            Some("light.rate") => json!({ "provided": true, "error": "Home Assistant : raté" }),
            Some("weather.get") => json!({ "provided": true, "result": { "done": true, "response": { "t": 21 } } }),
            Some(_) => json!({ "provided": true, "result": { "done": true } }),
            None if request["state"] == "light.bureau" => json!({ "provided": true, "result": { "state": "on" } }),
            None => json!({ "provided": true, "result": null }),
        })
    });
    let script = r#"
        ha.call("light.turn_on", "light.bureau", { brightness_pct = 40 })
        ha.call("light.turn_off", { "light.a", "light.b" }, {})
        ha.call("light.turn_off", { area_id = "salon" })
        local t = ha.call("weather.get", nil, nil, { response = true }).t
        local on, none = ha.state("light.bureau").state, ha.state("light.absente")
        avatar.say(t .. " " .. on .. " " .. tostring(none))
        menu.add("Raté", function() ha.call("light.rate") end)
    "#;
    let mut e = Engine::from_sources(vec![("test.lua".into(), Ok(script.into()))], None, ask);
    assert!(e.take_errors().is_empty());
    assert_eq!(says(&mut e), ["21 on nil"]);
    e.choose("script:Raté");
    assert!(e.take_errors()[0].ends_with("Home Assistant : raté"));
    let asked = asked.borrow();
    assert_eq!(asked[0], json!({ "call": "light.turn_on", "target": "light.bureau", "data": { "brightness_pct": 40 } }));
    assert_eq!(asked[1], json!({ "call": "light.turn_off", "target": ["light.a", "light.b"] }));
    assert_eq!(asked[2]["target"], json!({ "area_id": "salon" }));
    let off: Ask = Rc::new(|_, _, _| Ok(json!({ "provided": false })));
    let mut e = Engine::from_sources(vec![("test.lua".into(), Ok("ha.state('light.a')".into()))], None, off);
    assert!(e.take_errors()[0].starts_with("ha :"));
}
