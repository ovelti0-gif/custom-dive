use super::heard::{hear, Ask};
use super::*;
static ONE: parking_lot::Mutex<()> = parking_lot::Mutex::new(());
fn with(dossiers: &[&str], applis: &[&str]) -> parking_lot::MutexGuard<'static, ()> { let g = ONE.lock(); use_now(Zones { dossiers: dossiers.iter().map(|s| s.to_string()).collect(), applis: applis.iter().map(|s| s.to_string()).collect() }); g }

#[test]
fn a_forbidden_folder_is_closed_by_every_road() {
    let _g = with(&["Travail", r"C:\Users\moi\Compta"], &[]);
    for p in [r"C:\Users\moi\Documents\Travail\contrat.pdf", r"C:\Users\moi\Documents\Travail", "~/Documents/travail/x", r"Documents\Autre\..\Travail\x", r"c:/users/MOI/compta/2026.xlsx", "\"C:\\Users\\moi\\Compta\\a b.txt\"", "TRAVAIL"] { assert!(path(p).is_err(), "{p}"); }
    for p in [r"C:\Users\moi\Documents\Travaux\x", r"C:\Users\moi\Compta2\x", r"Documents\Travail\..\Photos\x", "Downloads"] { assert!(path(p).is_ok(), "{p}"); }
    assert!(window("explorer.exe", "Travail - Explorateur de fichiers").is_err());
    assert!(window("explorer.exe", "Compta").is_err());
    assert!(window("explorer.exe", "Images").is_ok());
    assert!(entry("Travail").is_err() && entry(r"D:\x\Travail\y").is_err() && entry("Travailler moins").is_ok());
    // Un document ouvert qui parle de travail n'est pas le dossier.
    assert!(window("winword.exe", "Travail de groupe - Word").is_ok());
}
#[test]
fn a_link_to_a_forbidden_folder_is_the_folder() {
    #[cfg(unix)] {
        let dir = std::env::temp_dir().join(format!("interdits-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Secret")).unwrap();
        let _ = std::os::unix::fs::symlink(dir.join("Secret"), dir.join("innocent"));
        let _g = with(&["Secret"], &[]);
        assert!(path(&dir.join("innocent").to_string_lossy()).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
#[test]
fn a_forbidden_app_is_closed_in_the_browser_too() {
    let _g = with(&["mes photos"], &["WhatsApp", "Opera GX"]);
    for (p, t) in [("WhatsApp.exe", "WhatsApp"), ("chrome.exe", "(3) WhatsApp - Google Chrome"), ("opera_gx.exe", "x"), ("msedge.exe", "WhatsApp")] { assert!(window(p, t).is_err(), "{p} {t}"); }
    for (p, t) in [("chrome.exe", "Comment installer WhatsApp sur PC - Google Chrome"), ("Discord.exe", "@léa - Discord"), ("opera.exe", "YouTube")] { assert!(window(p, t).is_ok(), "{p} {t}"); }
    assert!(app("whatsapp").is_err() && app("web.whatsapp.com").is_err() && app("Paint").is_ok());
    assert!(path(r"C:\Users\moi\Pictures\a.jpg").is_err(), "« mes photos » est le dossier Images de Windows");
}
#[test]
fn nothing_forbidden_costs_nothing() { let _g = with(&[], &[]); assert!(!any() && path("x").is_ok() && window("a", "b").is_ok()); }

#[test]
fn said_in_his_own_words() {
    let _g = with(&["Travail"], &["WhatsApp"]);
    let no = |what: &str, folder| Some(Ask::Forbid { what: what.into(), folder });
    for (s, a) in [("Ne va jamais dans mon dossier Travail", no("Travail", true)), ("Sky, touche jamais à mes photos !", no("photos", true)), ("N'ouvre jamais WhatsApp.", no("WhatsApp", false)), ("Va plus jamais sur Discord", no("Discord", false)), ("Never open my Taxes folder", no("Taxes", true)), ("Never touch Discord", no("Discord", false)), ("Ouvre jamais le dossier Impôts 2026", no("Impôts 2026", true)),
        ("Tu peux retourner dans Travail", Some(Ask::Allow("Travail".into()))), ("Tu peux rouvrir WhatsApp maintenant", Some(Ask::Allow("WhatsApp".into()))), ("C'est quoi tes interdits ?", Some(Ask::Show))] { assert_eq!(hear(s), a, "{s}"); }
    for s in ["Tu peux ouvrir Paint", "Ouvre Discord", "Il ne va jamais dans la forêt", "Ne va pas trop vite"] { assert_eq!(hear(s), None, "{s}"); }
}
