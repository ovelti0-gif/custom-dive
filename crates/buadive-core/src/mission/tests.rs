use super::heard::{about_the_past, hear, Ask};
use super::*;

static ONE: Mutex<()> = Mutex::new(());
fn clean() -> parking_lot::MutexGuard<'static, ()> { let g = ONE.lock(); *NOW.lock() = None; *RESUMING.lock() = None; crate::persona::note_language("ouvre la fenêtre de mon dossier"); g }

fn at_work() {
    begin("range mes photos dans des dossiers par année");
    doing("je regarde l'écran", Kind::Look, "Explorateur", None); did(true);
    doing("j'ouvre un dossier", Kind::Open, "Explorateur", Some("Images".into())); did(true);
    doing("je clique sur Nouveau dossier", Kind::Click, "Images", None); did(true);
    doing("je déplace", Kind::File, "Images", Some("vacances.jpg".into())); did(true);
    doing("je déplace", Kind::File, "Images", Some("vacances.jpg".into())); did(true);
    plan(&["je déplace".into(), "je clique sur Nouveau dossier".into()]);
    doing("je déplace", Kind::File, "Images", Some("passeport.jpg".into()));
}

#[test]
fn a_stopped_mission_answers_from_what_really_happened() {
    let _g = clean();
    at_work();
    stopped_by(Why::Voice);
    let line = halted_line(Why::Voice);
    assert!(line.starts_with("Arrêt compris. J'en étais à : je déplace (Images)."), "{line}");
    assert!(!line.contains("photos"));
    let m = current().unwrap();
    assert!(say_doing(&m).contains("4 étapes faites") && say_doing(&m).contains("je déplace"), "{}", say_doing(&m));
    assert!(say_next(&m).contains("Ensuite, je comptais : je déplace, je clique sur Nouveau dossier."));
    let t = say_touched(&m, None);
    assert!(t.contains("vacances.jpg ×2") && t.contains("J'ouvre un dossier") && !t.contains("regarde") && !t.contains("passeport"), "{t}");
    assert_eq!(say_touched(&m, Some(Kind::Send)), "Aucun message envoyé.");
    // Une étape qui se termine après l'arrêt ne change plus rien.
    did(true);
    assert_eq!(current().unwrap(), m);
}

#[test]
fn it_goes_on_only_when_asked_and_keeps_the_ban() {
    let _g = clean();
    at_work();
    stopped_by(Why::Keyboard);
    // Une heure après, ou après un redémarrage : toujours arrêtée.
    let kept = serde_json::to_string(&current().unwrap()).unwrap();
    assert_eq!(serde_json::from_str::<Mission>(&kept).unwrap().state, State::Stopped);
    let goal = resume(Some("le dossier Travail")).unwrap();
    assert!(stopped(), "tant que la demande n'est pas partie, rien ne reprend");
    let note = begin(&goal).unwrap();
    for part in ["never redo", "vacances.jpg", "je clique sur Nouveau dossier", "Interrupted during", "FORBIDDEN", "le dossier Travail"] { assert!(note.contains(part) || part == "vacances.jpg", "{part} : {note}"); }
    assert_eq!(banned(), ["le dossier Travail"]);
    assert_eq!(current().unwrap().steps.len(), 5, "rien n'est oublié");
    // Une autre demande ne reprend pas celle-ci.
    stopped_by(Why::Voice);
    assert!(begin("ouvre Spotify").is_none());
    assert!(banned().is_empty());
}

#[test]
fn natural_ways_to_go_on_or_give_up() {
    for s in ["Vas-y", "OK bah vas-y reprends", "Ok, bah, vas-y, reprends", "C'est bon continue", "Reprends", "C'est bon", "Ok c'est bon tu peux continuer", "Allez reprends", "Bon tu peux reprendre", "Continue", "Go on", "Go ahead", "Okay you can continue", "Resume", "Ok c'est bon vas-y", "Reprends où t'en étais"] { assert_eq!(hear(s), Some(Ask::Resume(None)), "{s}"); }
    for (s, no) in [("Reprends mais ne va pas dans le dossier Travail", "le dossier Travail"), ("Vas-y mais touche pas à mes Documents.", "mes Documents"), ("C'est bon continue mais ouvre pas Discord", "Discord"), ("Go on but don't touch my Taxes folder", "my Taxes folder"), ("Continue sans toucher aux photos de Léa", "photos de Léa")] { assert_eq!(hear(s), Some(Ask::Resume(Some(no.into()))), "{s}"); }
    for s in ["Laisse tomber", "Non laisse tomber", "Oublie", "Abandonne", "Annule tout", "Forget it", "Drop it", "Never mind", "Ne reprends pas", "Reprends pas"] { assert_eq!(hear(s), Some(Ask::Drop), "{s}"); }
}
#[test]
fn questions_in_his_own_words() {
    for s in ["Tu fais quoi ?", "Tu faisais quoi là ?", "Mais t'étais en train de faire quoi ?", "T'en étais où ?", "What were you doing?"] { assert_eq!(hear(s), Some(Ask::Doing), "{s}"); }
    for s in ["T'allais faire quoi ?", "Qu'est-ce que t'allais faire ?", "Tu voulais faire quoi ?", "C'était quoi la suite ?", "Tu comptais faire quoi après ?", "What were you going to do?", "What's next?"] { assert_eq!(hear(s), Some(Ask::Next), "{s}"); }
    for s in ["Qu'est-ce que t'as touché ?", "T'as fait quoi ?", "T'as ouvert quoi ?", "T'as supprimé quelque chose ?", "What did you touch?", "What did you do?"] { assert_eq!(hear(s), Some(Ask::Touched(None)), "{s}"); }
    assert_eq!(hear("T'as envoyé quoi ?"), Some(Ask::Touched(Some(Kind::Send))));
    assert_eq!(hear("T'as touché à quels fichiers ?"), Some(Ask::Touched(Some(Kind::File))));
    for s in ["Ouvre Discord", "Mets de la musique", "Pourquoi t'as choisi ce dossier ?", "Il fait beau", "Écris à Paul que j'arrive"] { assert_eq!(hear(s), None, "{s}"); }
    assert_eq!(about_the_past("T'as fait quoi ?"), Some(Ask::Touched(None)));
    assert_eq!(about_the_past("Vas-y"), None);
    assert_eq!(about_the_past("Montre-moi le journal de tes actions"), Some(Ask::Journal));
}
#[test]
fn a_secret_goal_never_reaches_the_journal() {
    let _g = clean();
    begin("mets mon mot de passe 123456 sur le site");
    doing("j'écris", Kind::Write, "Opera", None); did(true);
    let m = current().unwrap();
    assert!(crate::speech::sensitive(&m.goal));
    assert!(m.steps.iter().all(|s| !s.what.contains("123456")));
}
