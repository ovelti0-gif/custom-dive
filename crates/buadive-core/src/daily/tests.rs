use super::parse::*;
use super::routines::*;
use super::Daily::{self, *};

fn known() -> Vec<String> { vec!["travail".into(), "au boulot".into()] }
fn ask(s: &str) -> Option<Daily> { parse(s, &known(), None) }
fn say(l: &[Said]) -> String {
    l.iter().map(|i| format!("{}{}{}", if i.close { "-" } else { "" }, i.name, i.place.map(|p| format!("@{p}")).unwrap_or_default())).collect::<Vec<_>>().join("|")
}
fn short(d: Option<Daily>) -> String {
    match d {
        None => "Claude".into(),
        Some(Define { name, items, more, today }) => format!("{}{}{name} = {}", if today { "jour " } else { "" }, if more { "+" } else { "" }, say(&items)),
        Some(Edit { name, add, remove, today }) => format!("{}{name} +{} -{}", if today { "jour " } else { "" }, say(&add), say(&remove)),
        Some(Launch { name, without, plus, today }) => format!("{}go {name} -{} +{}", if today { "jour " } else { "" }, say(&without), say(&plus)),
        Some(Tile { count, items }) => format!("cases {} {}", count.unwrap_or(0), say(&items)),
        Some(d) => format!("{d:?}"),
    }
}

#[test]
fn routines_are_created_and_changed_by_voice() {
    for (said, want) in [
        ("Pour le mode travail, ouvre ChatGPT et Opera.", "travail = ChatGPT|Opera"),
        ("Bah pour le mode travail, je veux que tu m'ouvres Calcul et ChatGPT", "travail = Calcul|ChatGPT"),
        ("Alors euh, pour le mode travail tu m'ouvres euh ChatGPT, Discord et Spotify s'il te plaît", "travail = ChatGPT|Discord|Spotify"),
        ("Quand je dis mode muscu, ouvre Spotify", "muscu = Spotify"),
        ("Quand je te dis « au boulot », ouvre Opera et ferme Discord", "au boulot = Opera|-Discord"),
        ("Crée un mode montage avec CapCut et YouTube", "montage = CapCut|YouTube"),
        ("Crée un mode montage", "montage = "),
        ("Fais-moi une routine qui s'appelle soirée", "soirée = "),
        ("Le mode travail c'est ChatGPT et Opera", "travail = ChatGPT|Opera"),
        ("Le mode travail ouvre aussi Discord", "+travail = Discord"),
        ("Mode travail : ChatGPT à gauche, CapCut à droite", "travail = ChatGPT@gauche|CapCut@droite"),
        ("Pour le mode travail, mets ChatGPT et CapCut côte à côte", "travail = ChatGPT@gauche|CapCut@droite"),
        ("Ajoute Discord au mode travail", "travail +Discord -"),
        ("Rajoute Google Chrome et Paint dans le mode travail", "travail +Google Chrome|Paint -"),
        ("Enlève Opera du mode travail", "travail + -Opera"),
        ("Dans le mode travail, enlève Opera", "travail + -Opera"),
        ("Remplace Opera par Chrome dans le mode travail", "travail +Chrome -Opera"),
        ("Pour le mode travail, remplace Opera par Chrome", "travail +Chrome -Opera"),
        ("Aujourd'hui seulement, enlève Opera du mode travail", "jour travail + -Opera"),
        ("Pour le mode travail, aujourd'hui ouvre juste YouTube", "jour travail = YouTube"),
        ("Pour le mode jeu, ferme Discord et ouvre Steam", "jeu = -Discord|Steam"),
        ("Mode travail", "go travail - +"),
        ("Sky, mode travaille !", "go travail - +"),
        ("Mets le mode travail s'il te plaît", "go travail - +"),
        ("Lance la routine travail", "go travail - +"),
        ("Au boulot !", "go au boulot - +"),
        ("Mode travail sans Opera", "go travail -Opera +"),
        ("Mode travail mais sans Opera aujourd'hui", "jour go travail -Opera +"),
        ("Active le mode muscu", "go muscu - +"),
        ("Enregistre ce qui est ouvert comme mode travail", "SaveOpen { name: \"travail\" }"),
        ("Sauvegarde tout ce qui est ouvert dans le mode montage vidéo", "SaveOpen { name: \"montage vidéo\" }"),
        ("C'est quoi mes modes ?", "List"), ("Quels modes j'ai ?", "List"), ("Liste mes routines", "List"),
        ("Il y a quoi dans le mode travail ?", "Show { name: \"travail\" }"), ("Le mode travail ouvre quoi ?", "Show { name: \"travail\" }"),
        ("Supprime le mode travail", "Delete { name: \"travail\" }"), ("Oublie la routine travail", "Delete { name: \"travail\" }"),
        ("Remets le mode travail comme avant", "Restore { name: \"travail\" }"),
        ("Renomme le mode travail en mode bureau", "Rename { name: \"travail\", to: \"bureau\" }"),
    ] { assert_eq!(short(ask(said)), want, "{said}"); }
}

#[test]
fn everything_else_still_goes_to_claude() {
    for said in [
        "Mets le mode sombre", "Active le mode avion", "Passe en mode nuit", "Mode plein écran", "Mets la vidéo en mode cinéma",
        "Pour le mode travail, il me faut une idée de musique", "Pour le mode travail, ouvre ma playlist de concentration sur YouTube",
        "Pour le mode travail, envoie un message à Paul", "Travail terminé", "J'ai fini mon travail", "Ajoute un cercle rouge", "Enlève le fond de l'image",
        "Remplace le rouge par du bleu", "Ouvre Opera et Discord", "Ouvre Discord", "Supprime le fichier travail", "Enregistre le document", "Enregistre",
        "Quand je dis que j'ai faim, c'est vrai", "Demain, pour le mode travail, ouvre Opera", "Pourquoi le ciel est bleu ?",
        "Pour le mode travail, ouvre mon mot de passe", "Crée un tableau", "Dessine une maison à gauche et un arbre à droite", "C'est quoi le travail au noir ?",
        "Remets-toi en veille", "Fais le point sur l'IA en 4", "Range mes fichiers",
    ] { assert_eq!(short(ask(said)), "Claude", "{said}"); }
}

#[test]
fn windows_side_by_side_in_any_words() {
    for (said, want) in [
        ("Mets Discord, Spotify et YouTube côte à côte", "cases 0 Discord@gauche|Spotify@haut droite|YouTube@bas droite"),
        ("Mets Discord, Spotify et YouTube en 3", "cases 3 Discord@gauche|Spotify@haut droite|YouTube@bas droite"),
        ("Coupe l'écran en 4 avec Discord, Opera, Paint et Spotify", "cases 4 Discord@haut gauche|Opera@haut droite|Paint@bas gauche|Spotify@bas droite"),
        ("Ouvre ChatGPT à gauche et CapCut à droite", "cases 0 ChatGPT@gauche|CapCut@droite"),
        ("Mets à gauche ChatGPT et à droite CapCut", "cases 0 ChatGPT@gauche|CapCut@droite"),
        ("Mets-toi en vue en 4", "cases 4 "), ("Sky, mets-toi en vue en 3", "cases 3 "), ("Vue en quatre", "cases 4 "), ("Divise l'écran en deux", "cases 2 "),
        ("Remets comme avant", "Untile"), ("Remets les fenêtres comme avant", "Untile"),
    ] { assert_eq!(short(ask(said)), want, "{said}"); }
    let wait = Waiting::Tile { count: Some(3) };
    let reply = |s: &str| short(parse(s, &[], Some(&wait)));
    assert_eq!(reply("Discord et YouTube"), "cases 3 Discord@gauche|YouTube@droite");
    assert_eq!(reply("L'actu de l'IA"), "Topic(\"L'actu de l'IA\")");
    assert_eq!(reply("Non laisse tomber"), "Refuse");
    assert_eq!(reply("Dessine une maison"), "Claude");
}

#[test]
fn questions_about_sound_speed_and_alerts() {
    for (said, want) in [
        ("Quelle appli fait du bruit ?", "Sound"), ("C'est quoi ce bruit ?", "Sound"), ("Ça joue encore ?", "Sound"), ("D'où vient ce son ?", "Sound"),
        ("C'est quoi cette musique ?", "Title"), ("Qu'est-ce qui joue ?", "Title"),
        ("Pourquoi ça rame ?", "Slow"), ("Pourquoi mon PC rame autant ?", "Slow"), ("Mon PC rame", "Slow"), ("Qu'est-ce qui bouffe ma RAM ?", "Slow"), ("Pourquoi c'est lent ?", "Slow"),
        ("Pourquoi mon PC est lent ?", "Slow"), ("Il me reste combien de RAM ?", "Usage"),
        ("Mode jeu", "GameMode"), ("Active le mode gaming", "GameMode"), ("Je vais jouer, ferme tout", "GameMode"),
        ("Coupe les alertes", "Alerts(false)"), ("Remets les alertes", "Alerts(true)"), ("Préviens-moi quand le téléchargement est fini", "Alerts(true)"),
        ("Préviens-moi quand j'ai un message sur Discord", "Discord"), ("Où en est mon téléchargement ?", "Downloads"),
        ("Note les phrases que tu comprends mal", "Journal(true)"), ("Efface le journal", "EraseJournal"), ("Arrête le journal", "Journal(false)"),
        ("T'as mal compris", "Misheard"), ("Retiens le nom Zorvax", "Learn(\"Zorvax\")"),
        ("Tu vas lancer la musique Spotify en restant sur Opera.", "MediaOf(Play, \"spotify\")"), ("Ok, mets en pause la musique Spotify en restant sur Opera.", "MediaOf(Pause, \"spotify\")"), ("Voilà, mets-la en pause.", "Media(Pause)"), ("Lance la musique Spotify", "MediaOf(Play, \"spotify\")"),
        ("Mets en pause", "Media(Pause)"), ("Remets la musique", "Media(Play)"), ("Musique suivante", "Media(Next)"),
    ] { assert_eq!(short(ask(said)), want, "{said}"); }
}

#[test]
fn a_question_from_sky_waits_for_its_answer() {
    let items = Waiting::Items { name: "travail".into() };
    let reply = |s: &str, w: &Waiting| parse(s, &known(), Some(w));
    assert!(matches!(reply("ChatGPT et Opera", &items), Some(Answer(l)) if say(&l) == "ChatGPT|Opera"));
    assert!(matches!(reply("Ouvre-moi ChatGPT, et ferme Discord", &items), Some(Answer(l)) if say(&l) == "ChatGPT|-Discord"));
    assert_eq!(reply("Non, laisse tomber", &items), Some(Refuse));
    assert_eq!(reply("Il est quelle heure ?", &items), None);
    assert_eq!(reply("Dessine une maison", &items), None);
    let is = |d: Option<Daily>, e: &str, a: &str| matches!(d, Some(Close { except, also }) if say(&except) == e && say(&also) == a);
    for yes in ["Oui", "Oui vas-y", "Ferme tout", "Ok", "Oui, ferme"] { assert!(is(reply(yes, &Waiting::Game), "", ""), "{yes}"); }
    assert!(is(reply("Oui sauf Opera", &Waiting::Game), "-Opera", ""));
    assert!(is(reply("Oui et Discord aussi", &Waiting::Game), "", "-Discord"));
    for no in ["Non", "Non merci", "Attends"] { assert_eq!(reply(no, &Waiting::Game), Some(Refuse), "{no}"); }
    for other in ["Oui mais ça fait quoi ?", "Ouvre Opera", "Peut-être"] { assert!(!matches!(reply(other, &Waiting::Game), Some(Close { .. })), "{other}"); }
    assert_eq!(ask("Oui"), None);
}

#[test]
fn partial_speech_waits_only_when_it_may_be_for_here() {
    let k = known();
    for wait in ["Pour le mode", "pour le mode travail ouvre ChatGPT", "Quand je dis", "Mode tra", "Mets le mode travail", "Mets-toi en", "au bou", "Enregistre ce qui est", "Pourquoi mon PC", "Coupe l'écran en 4 avec Discord"] {
        assert!(starts(wait, &k), "{wait}");
    }
    for go in ["Ouvre", "Ouvre Discord", "Ouvre YouTube et", "Mets", "Dessine une maison", "Cherche des vidéos", "Ferme l'onglet", "Baisse le son", "Descends"] {
        assert!(!starts(go, &k), "{go}");
    }
}

#[test]
fn a_change_for_today_leaves_the_routine_alone_and_the_file_survives() {
    let item = |n: &str| Item { nom: n.into(), ..Default::default() };
    let mut r = Routine { nom: "travail".into(), contenu: vec![item("ChatGPT"), item("Opera")], ..Default::default() };
    r.change(vec![item("YouTube")], Some("2026-12-31"));
    assert_eq!(describe(r.items("2026-12-31")), "YouTube");
    assert_eq!(describe(r.items("2027-01-01")), "ChatGPT et Opera");
    let mut list = r.contenu.clone();
    let said = |n: &str| Said { name: n.into(), ..Default::default() };
    assert_eq!(remove(&mut list, &[said("opéra"), said("Steam")]), ["Steam"]);
    add(&mut list, vec![item("chatgpt"), item("Discord"), Item { nom: "Spotify".into(), fermer: true, ..Default::default() }]);
    assert_eq!(describe(&list), "chatgpt et Discord, et je ferme Spotify");
    r.change(list, None);
    assert_eq!(describe(r.avant.as_ref().unwrap()), "ChatGPT et Opera");

    let dir = std::env::temp_dir().join(format!("sky-routines-{}", uuid::Uuid::new_v4()));
    let path = dir.join("routines.json");
    let all = Routines { routines: vec![r], supprimee: None };
    write(&path, &serde_json::to_string_pretty(&all).unwrap()).unwrap();
    let back = Routines::read(&path);
    assert_eq!(back, all);
    assert_eq!(back.find("mode Travaille"), Some(0));
    std::fs::write(&path, "{ cassé").unwrap();
    assert_eq!(Routines::read(&path), Routines::default());
    assert_eq!(std::fs::read_to_string(path.with_extension("illisible.json")).unwrap(), "{ cassé");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn players_and_mixed_requests_need_no_model() {
    use super::parse::{Daily::*, Move::*, *};
    let p = |t: &str| parse(t, &[], None);
    for (said, m, app) in [("Mets en pause Spotify.", Pause, "spotify"), ("Mets Spotify en pause", Pause, "spotify"), ("Mets pause sur YouTube.", Pause, "youtube"), ("Relance Spotify", Play, "spotify"), ("Lance la musique sur Spotify.", Play, "spotify"), ("Mets la musique dans Spotify", Play, "spotify"),
        ("Mets en pause la vidéo YouTube", Pause, "youtube"), ("Mets en route la vidéo YouTube de l'écran", Play, "youtube"), ("Remets la musique sur Spotify s'il te plaît", Play, "spotify")] {
        assert_eq!(p(said), Some(MediaOf(m, app.into())), "{said}");
    }
    assert_eq!(p("Mets en pause Spotify et la vidéo YouTube qui tourne."), Some(Several(vec![MediaOf(Pause, "spotify".into()), MediaOf(Pause, "youtube".into())])));
    assert!(matches!(p("Ouvre Discord et mets la musique sur Spotify."), Some(Several(l)) if matches!(&l[0], Open(i) if i[0].name == "Discord") && l[1] == MediaOf(Play, "spotify".into())));
    for model in ["Mets une playlist de rap sur Spotify", "Ouvre Discord et envoie salut à Paul", "Mets la vidéo de Paul sur YouTube", "Cherche une vidéo sur YouTube et mets la musique en pause", "Ouvre Spotify et ma playlist préférée sur Spotify"] { assert_eq!(p(model), None, "{model}"); }
    assert!(matches!(p("Ouvre Opera, Discord, YouTube côte à côte avec Spotify."), Some(Tile { items, .. }) if items.len() == 4 && items[3].name == "Spotify"));
    assert_eq!(p("Bon, tu peux euh tout remettre comme avant, en plein écran et tout."), Some(Untile));
}

#[test]
fn the_sentences_suggested_in_english_work() {
    let hear = |t: &str| super::parse(t, &[], None);
    for (said, want) in [("turn on the journal", Daily::Journal(true)), ("erase the journal", Daily::EraseJournal), ("you misunderstood", Daily::Misheard)] {
        assert_eq!(format!("{:?}", hear(said)), format!("{:?}", Some(want)), "{said}");
    }
    assert!(format!("{:?}", super::parse("restore mode work", &["work".to_string()], None)).contains("Restore"));
}

#[test]
fn english_requests_are_understood_like_french_ones() {
    let known = vec!["work".to_string(), "travail".to_string()];
    let p = |t: &str| parse(t, &known, None);
    let app = |n: &str, place| Said { name: n.into(), close: false, place };
    assert_eq!(p("Start my work mode"), Some(Daily::Launch { name: "work".into(), without: vec![], plus: vec![], today: false }));
    assert_eq!(p("Work mode"), p("Turn on work mode please"));
    assert_eq!(p("Delete the work routine"), Some(Daily::Delete { name: "work".into() }));
    assert_eq!(p("Create a chill mode with Spotify and Discord"), Some(Daily::Define { name: "chill".into(), items: vec![app("Spotify", None), app("Discord", None)], more: false, today: false }));
    assert_eq!(p("Put Chrome on the left and Spotify on the right"), Some(Daily::Tile { count: None, items: vec![app("Chrome", Some("gauche")), app("Spotify", Some("droite"))] }));
    assert_eq!(p("Split the screen in three"), Some(Daily::Tile { count: Some(3), items: vec![] }));
    // Réglages de Windows, phrases ordinaires, suites plus riches : jamais une routine.
    for t in ["Turn on dark mode", "Turn on airplane mode", "Work mode is great", "Start the car mode", "Create a work mode and tell Paul about it", "Put a cat on the left", "Put it on the right"] {
        assert!(!matches!(p(t), Some(Daily::Launch { .. } | Daily::Define { .. } | Daily::Tile { .. })), "{t}: {:?}", p(t));
    }
}
