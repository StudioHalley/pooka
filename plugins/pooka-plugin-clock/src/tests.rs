//! Tests du plugin : textes, saisies, et la vie d'un minuteur, du chronomètre et d'une alarme,
//! sans fichier, sans son et sans attendre (l'instant est donné à chaque appel).

use super::*;
use chrono::Utc;

fn french() {
    pooka_i18n::init(LOCALES, Some("fr"));
}

fn quiet() -> Settings {
    Settings { seconds: false, twelve: false, sound: false }
}

/// Une horloge sans fichier ni son, et un instant de départ.
fn clock() -> (Clock, DateTime<Local>) {
    french();
    (Clock::new(State::default(), quiet(), None), Local.with_ymd_and_hms(2026, 11, 12, 14, 32, 0).unwrap())
}

fn later(now: &DateTime<Local>, ms: i64) -> DateTime<Local> {
    *now + chrono::Duration::milliseconds(ms)
}

/// Les cartes envoyées depuis le dernier appel : (carte, event, open).
fn sent_cards(clock: &mut Clock) -> Vec<(Value, bool, bool)> {
    let out: Vec<_> = clock.out.drain(..).collect();
    out.into_iter().filter(|(m, _)| *m == "notifications/pooka/card").map(|(_, p)| (p["card"].clone(), p["event"] == true, p["open"] == true)).collect()
}

fn card<'a>(cards: &'a [(Value, bool, bool)], id: &str) -> &'a (Value, bool, bool) {
    cards.iter().find(|(c, _, _)| c["id"] == id).unwrap_or_else(|| panic!("pas de carte {id}"))
}

fn ids(card: &Value, key: &str) -> Vec<String> {
    card[key].as_array().map(|a| a.iter().map(|x| x["id"].as_str().unwrap().to_string()).collect()).unwrap_or_default()
}

#[test]
fn langues_completes() {
    let composed: Vec<String> = (1..=7).map(|n| format!("weekday-{n}")).chain((1..=12).map(|n| format!("month-{n}"))).collect();
    let composed: Vec<&str> = composed.iter().map(String::as_str).collect();
    let problems = pooka_i18n::check_crate(LOCALES, env!("CARGO_MANIFEST_DIR"), &composed);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn heure_du_jour() {
    assert_eq!(time_of_day(14, 32, None, false), "14:32");
    assert_eq!(time_of_day(7, 5, Some(9), false), "07:05:09");
    assert_eq!(time_of_day(14, 32, None, true), "2:32 PM");
    assert_eq!(time_of_day(0, 5, None, true), "12:05 AM");
    assert_eq!(time_of_day(12, 0, Some(1), true), "12:00:01 PM");
}

#[test]
fn date_en_toutes_lettres() {
    french();
    assert_eq!(date_text(NaiveDate::from_ymd_opt(2026, 11, 12).unwrap()), "jeudi 12 novembre 2026");
    assert_eq!(date_text(NaiveDate::from_ymd_opt(2027, 2, 28).unwrap()), "dimanche 28 février 2027");
}

#[test]
fn comptes_et_durees() {
    french();
    assert_eq!(digits(272), "04:32");
    assert_eq!(digits(3872), "1:04:32");
    assert_eq!(elapsed_text(12_480, false), "00:12");
    assert_eq!(elapsed_text(12_480, true), "00:12,4");
    assert_eq!(duration(300), "5 min");
    assert_eq!(duration(5400), "1 h 30 min");
    assert_eq!(duration(90), "1 min 30 s");
    assert_eq!(duration(0), "0 s");
}

#[test]
fn durees_tapees() {
    assert_eq!(parse_duration("5"), Some(300));
    assert_eq!(parse_duration(" 1:30 "), Some(90));
    assert_eq!(parse_duration("1:00:00"), Some(3600));
    assert_eq!(parse_duration("90s"), Some(90));
    assert_eq!(parse_duration("1h30"), Some(5400));
    assert_eq!(parse_duration("2 min 30"), Some(150));
    assert_eq!(parse_duration("1H 5M 3S"), Some(3903));
    for wrong in ["", "0", "abc", "5 jours", "1:2:3:4", "-5", "999999999999h", "101h", "1,5"] {
        assert_eq!(parse_duration(wrong), None, "{wrong}");
    }
}

#[test]
fn heures_tapees() {
    assert_eq!(parse_time("7:30"), Some((7, 30)));
    assert_eq!(parse_time("7h30"), Some((7, 30)));
    assert_eq!(parse_time("19h"), Some((19, 0)));
    assert_eq!(parse_time("7"), Some((7, 0)));
    assert_eq!(parse_time("0730"), Some((7, 30)));
    assert_eq!(parse_time("730"), Some((7, 30)));
    assert_eq!(parse_time("7:30 PM"), Some((19, 30)));
    assert_eq!(parse_time("12am"), Some((0, 0)));
    assert_eq!(parse_time("12:15 pm"), Some((12, 15)));
    for wrong in ["", "24:00", "7:60", "13pm", "0am", "midi", "7:3:0", "12345", "é7", "-7"] {
        assert_eq!(parse_time(wrong), None, "{wrong}");
    }
}

#[test]
fn prochaine_heure() {
    let now = Utc.with_ymd_and_hms(2026, 11, 12, 14, 32, 10).unwrap();
    let at = |d, h, m| Utc.with_ymd_and_hms(2026, 11, d, h, m, 0).unwrap().timestamp() as u64;
    assert_eq!(next_at(15, 0, &now), at(12, 15, 0));
    assert_eq!(next_at(7, 30, &now), at(13, 7, 30), "déjà passée : demain");
    assert_eq!(next_at(14, 32, &now), at(13, 14, 32), "la minute en cours est passée");
    assert_eq!(next_at(14, 33, &now), at(12, 14, 33));
}

#[test]
fn numero_libre() {
    assert_eq!(free_id([].into_iter()), 1);
    assert_eq!(free_id([1, 2, 4].into_iter()), 3);
    assert_eq!(free_id([2, 3].into_iter()), 1);
}

#[test]
fn carte_de_l_heure_seulement_quand_elle_change() {
    let (mut clock, now) = clock();
    clock.sync(&now);
    let cards = sent_cards(&mut clock);
    let (c, event, open) = card(&cards, "clock");
    assert_eq!((c["title"].as_str(), c["subtitle"].as_str(), c["display"].as_str()), (Some("14:32"), Some("jeudi 12 novembre 2026"), Some("always")));
    assert!(!event && !open);
    clock.sync(&later(&now, 30_000));
    assert!(sent_cards(&mut clock).is_empty(), "même minute : rien à dire");
    clock.sync(&later(&now, 60_000));
    assert_eq!(card(&sent_cards(&mut clock), "clock").0["title"], "14:33");
    // Depuis le menu : renvoyée, ouverte, même inchangée.
    assert!(clock.choose("clock", &now));
    clock.sync(&later(&now, 60_000));
    assert!(card(&sent_cards(&mut clock), "clock").2);
    clock.settings.seconds = true;
    assert_eq!(clock.clock_card(&later(&now, 5_000))["title"], "14:32:05");
}

#[test]
fn minuteur_du_depart_a_la_sonnerie() {
    let (mut clock, now) = clock();
    assert!(clock.choose("timer:5m", &now));
    clock.sync(&now);
    let cards = sent_cards(&mut clock);
    let (c, event, open) = card(&cards, "timer-1");
    assert_eq!((c["title"].as_str(), c["subtitle"].as_str()), (Some("05:00"), Some("Minuteur de 5 min")));
    assert_eq!(ids(c, "actions"), ["pause", "add", "cancel"]);
    assert!(*event && !open);
    // Une seconde plus tard, puis en pause : le temps ne passe plus.
    let t1 = later(&now, 1_000);
    clock.sync(&t1);
    assert_eq!(card(&sent_cards(&mut clock), "timer-1").0["title"], "04:59");
    assert!(clock.act("timer-1", "pause", &t1));
    clock.sync(&later(&now, 60_000));
    let cards = sent_cards(&mut clock);
    let c = &card(&cards, "timer-1").0;
    assert_eq!((c["title"].as_str(), c["subtitle"].as_str()), (Some("04:59"), Some("Minuteur de 5 min · en pause")));
    assert_eq!(ids(c, "actions"), ["resume", "add", "cancel"]);
    // Repris une minute après, avec une minute de plus : 5 min 59 s à courir.
    let t2 = later(&now, 61_000);
    assert!(clock.act("timer-1", "resume", &t2));
    assert!(clock.act("timer-1", "add", &t2));
    clock.sync(&t2);
    let cards = sent_cards(&mut clock);
    let c = &card(&cards, "timer-1").0;
    assert_eq!((c["title"].as_str(), c["subtitle"].as_str()), (Some("05:59"), Some("Minuteur de 6 min")));
    assert_eq!(clock.wait(ms(&later(&t2, 358_600))), Duration::from_millis(405), "réveil à la fin");
    // Au bout : il sonne, la carte reste, l'avatar le dit.
    let end = later(&t2, 359_000);
    clock.tick(&later(&end, -1));
    assert!(clock.out.is_empty());
    clock.tick(&end);
    clock.sync(&end);
    let said: Vec<String> = clock.out.iter().filter(|(m, _)| *m == "notifications/pooka/command").map(|(_, p)| p["text"].as_str().unwrap().to_string()).collect();
    assert_eq!(said, ["Le minuteur de 6 min est terminé !"]);
    let cards = sent_cards(&mut clock);
    let (c, event, open) = card(&cards, "timer-1");
    assert_eq!(c["title"], "Terminé");
    assert_eq!((ids(c, "actions"), ids(c, "menu")), (vec!["stop".to_string(), "restart".into()], vec!["close".to_string()]));
    assert!(*event && *open);
    assert!(clock.ringing(ms(&end)) && !clock.ringing(ms(&later(&end, 60_000))), "une minute de sonnerie");
    // Relancé : la carte est retirée puis renvoyée ; annulé : elle disparaît.
    assert!(clock.act("timer-1", "restart", &end));
    clock.sync(&end);
    let cards = sent_cards(&mut clock);
    assert_eq!(cards[0].0, json!({ "id": "timer-1", "remove": true }));
    assert_eq!(card(&cards[1..], "timer-1").0["title"], "06:00");
    assert!(clock.act("timer-1", "cancel", &end));
    clock.sync(&end);
    assert_eq!(sent_cards(&mut clock)[0].0, json!({ "id": "timer-1", "remove": true }));
    assert!(!clock.act("timer-1", "pause", &end), "il n'existe plus");
}

#[test]
fn minuteurs_numerotes_et_duree_tapee() {
    let (mut clock, now) = clock();
    clock.choose("timer:1m", &now);
    clock.choose("timer:1h", &now);
    clock.act("timer-1", "cancel", &now);
    clock.choose("timer:custom", &now);
    assert_eq!(clock.out[0].0, "notifications/pooka/input");
    assert_eq!((clock.out[0].1["id"].as_str(), clock.out[0].1["focus"].as_bool()), (Some("timer"), Some(true)));
    clock.input("timer", &json!("1h30"), &now);
    let timers: Vec<(u64, u64)> = clock.state.timers.iter().map(|t| (t.id, t.total)).collect();
    assert_eq!(timers, [(1, 5400), (2, 3600)], "le numéro libéré est repris");
    // Saisie fermée : rien ; illisible : l'avatar le dit.
    clock.out.clear();
    clock.input("timer", &Value::Null, &now);
    assert!(clock.out.is_empty());
    clock.input("timer", &json!("bientôt"), &now);
    assert_eq!(clock.out[0].1["text"], "Je n'ai pas compris cette durée.");
    assert!(!clock.choose("timer:7m", &now), "durée qui n'est pas au menu");
}

#[test]
fn chronometre() {
    let (mut clock, now) = clock();
    assert!(!clock.act("stopwatch", "start", &now), "pas encore ouvert");
    assert!(clock.choose("stopwatch", &now));
    clock.sync(&now);
    let cards = sent_cards(&mut clock);
    let (c, _, open) = card(&cards, "stopwatch");
    assert_eq!((c["title"].as_str(), c["subtitle"].as_str()), (Some("00:00,0"), Some("Chronomètre")));
    assert_eq!((ids(c, "actions"), ids(c, "menu")), (vec!["start".to_string()], vec!["close".to_string()]));
    assert!(*open);
    // En marche : à la seconde, sans × du plugin.
    clock.act("stopwatch", "start", &now);
    let c = clock.stopwatch_card(clock.state.stopwatch.as_ref().unwrap(), ms(&later(&now, 12_480)));
    assert_eq!((c["title"].as_str(), ids(&c, "actions"), c.get("menu")), (Some("00:12"), vec!["pause".to_string(), "lap".into()], None));
    // Deux tours, puis pause : au dixième.
    clock.act("stopwatch", "lap", &later(&now, 7_300));
    clock.act("stopwatch", "lap", &later(&now, 12_480));
    clock.act("stopwatch", "pause", &later(&now, 20_000));
    let c = clock.stopwatch_card(clock.state.stopwatch.as_ref().unwrap(), ms(&later(&now, 99_000)));
    assert_eq!((c["title"].as_str(), c["subtitle"].as_str(), c["body"].as_str()), (Some("00:20,0"), Some("Chronomètre · en pause"), Some("Tour 2 : 00:05,1")));
    assert_eq!(ids(&c, "actions"), ["start", "reset"]);
    assert_eq!(c["actions"][0]["label"], "Reprendre");
    // Reprise : le temps de la pause ne compte pas.
    clock.act("stopwatch", "start", &later(&now, 100_000));
    assert_eq!(clock.state.stopwatch.as_ref().unwrap().total(ms(&later(&now, 105_000))), 25_000);
    clock.act("stopwatch", "pause", &later(&now, 105_000));
    clock.act("stopwatch", "reset", &later(&now, 105_000));
    assert_eq!(clock.state.stopwatch, Some(Stopwatch::default()));
    clock.act("stopwatch", "close", &now);
    assert_eq!(clock.state.stopwatch, None);
}

#[test]
fn alarme_reglee_puis_sonne() {
    let (mut clock, now) = clock();
    clock.choose("alarm:new", &now);
    assert_eq!(clock.out.remove(0).1["id"], "alarm");
    clock.input("alarm", &json!("15h"), &now);
    clock.sync(&now);
    let cards = sent_cards(&mut clock);
    let (c, event, open) = card(&cards, "alarm-1");
    assert_eq!((c["title"].as_str(), c["subtitle"].as_str(), c["display"].as_str()), (Some("15:00"), Some("Alarme dans 28 min"), Some("events")));
    assert_eq!((ids(c, "actions"), c["menu"][0]["label"].as_str()), (vec!["delete".to_string()], Some("Sonner tous les jours")));
    assert!(*event && !open);
    assert_eq!(clock.menu()["items"][0]["items"][3]["items"][1], json!({ "id": "alarm:1", "label": "15:00" }));
    // Pas encore l'heure ; puis l'heure : elle sonne.
    let due = later(&now, 28 * 60_000);
    clock.tick(&later(&due, -1_000));
    assert!(clock.out.is_empty());
    assert_eq!(clock.wait(ms(&later(&due, -400))), Duration::from_millis(405));
    clock.tick(&due);
    clock.sync(&due);
    assert_eq!(clock.out[0].1["text"], "Il est 15:00 !");
    let cards = sent_cards(&mut clock);
    let (c, event, open) = card(&cards, "alarm-1");
    assert_eq!((c["subtitle"].as_str(), ids(c, "actions"), ids(c, "menu")), (Some("Alarme"), vec!["stop".to_string(), "snooze".into()], vec!["close".to_string()]));
    assert!(*event && *open);
    // « Dans 5 min » : elle se tait, cachée, puis sonne de nouveau.
    assert!(clock.act("alarm-1", "snooze", &due));
    clock.sync(&due);
    let cards = sent_cards(&mut clock);
    assert_eq!(cards[0].0, json!({ "id": "alarm-1", "remove": true }));
    let (c, event, open) = card(&cards[1..], "alarm-1");
    assert_eq!((c["subtitle"].as_str(), *event, *open), (Some("Alarme dans 5 min"), false, false));
    let again = later(&due, 300_000);
    clock.tick(&again);
    assert_eq!(clock.state.alarms[0].ringing, Some(ms(&again) / 1000));
    // Arrêtée : une alarme d'une seule fois disparaît.
    assert!(clock.act("alarm-1", "stop", &again));
    assert!(clock.state.alarms.is_empty());
    assert!(!clock.act("alarm-1", "stop", &again));
}

#[test]
fn alarme_de_tous_les_jours() {
    let (mut clock, now) = clock();
    clock.add_alarm(15, 0, &now);
    assert!(clock.act("alarm-1", "repeat", &now));
    assert!(!clock.act("alarm-1", "stop", &now), "elle ne sonne pas : rien à arrêter");
    clock.sync(&now);
    let cards = sent_cards(&mut clock);
    let c = &card(&cards, "alarm-1").0;
    assert_eq!((c["subtitle"].as_str(), c["menu"][0]["label"].as_str()), (Some("Alarme dans 28 min · tous les jours"), Some("Sonner une seule fois")));
    assert_eq!(clock.menu()["items"][0]["items"][3]["items"][1]["label"], "15:00 · tous les jours");
    // Arrêtée, elle attend le lendemain, carte cachée.
    let due = later(&now, 28 * 60_000);
    clock.tick(&due);
    assert!(clock.act("alarm-1", "close", &later(&due, 5_000)));
    let tomorrow = clock.state.alarms[0].next;
    assert_eq!((clock.state.alarms[0].ringing, tomorrow), (None, next_at(15, 0, &due)));
    assert!(tomorrow > ms(&due) / 1000 + 22 * 3600);
    // En retard de plus de dix minutes (ordinateur en veille) : pas de sonnerie, au lendemain.
    clock.out.clear();
    let late = Local.timestamp_opt(tomorrow as i64 + 3600, 0).unwrap();
    clock.tick(&late);
    assert!(clock.out.is_empty());
    assert_eq!((clock.state.alarms[0].ringing, clock.state.alarms[0].next), (None, next_at(15, 0, &late)));
    // Une alarme d'une seule fois, elle, sonne même en retard.
    clock.state.alarms[0].daily = false;
    let later_still = Local.timestamp_opt(clock.state.alarms[0].next as i64 + 3600, 0).unwrap();
    clock.tick(&later_still);
    assert!(clock.state.alarms[0].ringing.is_some());
}

#[test]
fn etat_garde_puis_relu() {
    let (mut clock, now) = clock();
    clock.choose("timer:10m", &now);
    clock.choose("stopwatch", &now);
    clock.act("stopwatch", "start", &now);
    clock.add_alarm(7, 30, &now);
    let text = serde_json::to_string(&clock.state).unwrap();
    let back: State = serde_json::from_str(&text).unwrap();
    assert_eq!((&back.timers, &back.alarms, &back.stopwatch), (&clock.state.timers, &clock.state.alarms, &clock.state.stopwatch));
    let empty: State = serde_json::from_str("{}").unwrap();
    assert!(empty.timers.is_empty() && empty.alarms.is_empty() && empty.stopwatch.is_none());
    // Relu après la fin du minuteur : il sonne au retour.
    let mut clock = Clock::new(back, quiet(), None);
    clock.tick(&later(&now, 3_600_000));
    assert!(matches!(clock.state.timers[0].state, TimerState::Ringing { .. }));
}

#[test]
fn attente_jusqu_au_prochain_tour() {
    let (mut clock, now) = clock();
    let at = ms(&now) + 20_250;
    assert_eq!(clock.wait(at), Duration::from_millis(39_755), "rien ne tourne : à la minute");
    clock.settings.seconds = true;
    assert_eq!(clock.wait(at), Duration::from_millis(755));
    clock.settings.seconds = false;
    clock.choose("stopwatch", &now);
    assert_eq!(clock.wait(at), Duration::from_millis(39_755), "chronomètre arrêté");
    clock.act("stopwatch", "start", &now);
    assert_eq!(clock.wait(at), Duration::from_millis(755));
}

#[test]
fn menu_et_reglages() {
    let (clock, _) = clock();
    let menu = clock.menu();
    let sub = &menu["items"][0];
    assert_eq!(sub["label"], "Horloge");
    let labels: Vec<&str> = sub["items"].as_array().unwrap().iter().map(|i| i["label"].as_str().unwrap()).collect();
    assert_eq!(labels, ["Heure", "Chronomètre", "Minuteur", "Alarme"]);
    let timers: Vec<&str> = sub["items"][2]["items"].as_array().unwrap().iter().map(|i| i["label"].as_str().unwrap()).collect();
    assert_eq!(timers, ["1 min", "5 min", "10 min", "15 min", "30 min", "1 h", "Autre durée…"]);
    let s = Settings::from_json(&json!({ "format": "12h", "seconds": true, "sound": false }));
    assert!(s.twelve && s.seconds && !s.sound);
    let s = Settings::from_json(&Value::Null);
    assert!(!s.twelve && !s.seconds && s.sound);
}
