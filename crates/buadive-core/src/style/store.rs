//! L'apparence choisie, les précédentes et celles gardées sous un nom. Un fichier abîmé : l'apparence d'origine.
use super::{use_now, Look};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

const PAST: usize = 20;
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Before { /// Secondes depuis 1970.
    until: i64, /// `None` : celle d'origine.
    look: Option<Look> }
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Book { now: Option<Look>, past: Vec<Before>, kept: Vec<Look> }

fn file() -> std::path::PathBuf { crate::AppConfig::config_path().with_file_name("apparence.json") }
static BOOK: Mutex<Option<Book>> = Mutex::new(None);
fn book<T>(f: impl FnOnce(&mut Book) -> T) -> T {
    f(BOOK.lock().get_or_insert_with(|| {
        if cfg!(test) { return Book::default(); }
        let mut b: Book = std::fs::read_to_string(file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        // Un fichier retouché à la main passe par le même contrôle que l'IA.
        let sound = |l: &Look| l.with(&serde_json::json!({})).ok();
        b.now = b.now.as_ref().and_then(sound);
        b.kept = b.kept.iter().filter_map(sound).collect();
        b.past = b.past.into_iter().filter_map(|p| match p.look { None => Some(p), Some(l) => sound(&l).map(|l| Before { look: Some(l), ..p }) }).collect();
        b
    }))
}
fn save() -> bool { cfg!(test) || book(|b| serde_json::to_string_pretty(b)).is_ok_and(|s| crate::daily::routines::write(&file(), &s).is_ok()) }
fn time() -> i64 { chrono::Utc::now().timestamp() }

/// Au démarrage.
pub fn load() { let l = book(|b| b.now.clone()); if l.is_some() { use_now(l); } }
/// Applique et retient l'ancienne. Faux : appliquée, mais pas enregistrée.
pub fn put(look: Option<Look>) -> bool {
    book(|b| { let old = std::mem::replace(&mut b.now, look.clone()); if old != b.now { b.past.push(Before { until: time(), look: old }); if b.past.len() > PAST { b.past.remove(0); } } });
    use_now(look);
    save()
}
/// « Reviens comme avant ». `None` : rien avant.
pub fn back() -> Option<Option<Look>> {
    let old = book(|b| { let p = b.past.pop()?; b.now = p.look.clone(); Some(p.look) })?;
    use_now(old.clone());
    save();
    Some(old)
}
/// « Remets celui d'hier » : ce qui était là avant les changements d'aujourd'hui, sinon ce qui a été quitté hier.
pub fn yesterday() -> Option<Option<Look>> {
    let today = chrono::Local::now().date_naive().and_hms_opt(0, 0, 0)?.and_local_timezone(chrono::Local).earliest()?.timestamp();
    book(|b| b.past.iter().find(|p| p.until >= today).or_else(|| b.past.iter().rev().find(|p| p.until >= today - 86_400)).map(|p| p.look.clone()))
}
pub fn keep(name: &str) -> bool {
    let Some(mut l) = book(|b| b.now.clone()) else { return false };
    l.name = name.trim().chars().take(40).collect();
    book(|b| { let k = crate::french::fold(&l.name); b.kept.retain(|x| crate::french::fold(&x.name) != k); b.kept.push(l); if b.kept.len() > 40 { b.kept.remove(0); } });
    save()
}
pub fn find(name: &str) -> Option<Look> { let k = crate::french::fold(name.trim()); book(|b| b.kept.iter().find(|l| crate::french::fold(&l.name) == k).cloned()) }
pub fn names() -> Vec<String> { book(|b| b.kept.iter().map(|l| l.name.clone()).collect()) }

#[test]
fn every_look_can_be_found_again() {
    use crate::config::AnswerStyle;
    use serde_json::json;
    let l = |r: f32| Look::of(AnswerStyle::Glass).with(&json!({"bubble": {"radius": r}})).unwrap();
    put(Some(l(5.)));
    put(Some(l(30.)));
    assert!(keep("Rond") && find("rond").unwrap().bubble.radius == 30.);
    assert_eq!(super::chosen().unwrap().bubble.radius, 30.);
    assert_eq!(back().unwrap().unwrap().bubble.radius, 5.);
    assert_eq!(back(), Some(None), "celle d'origine");
    assert_eq!((super::chosen(), back()), (None, None));
    put(Some(l(8.)));
    book(|b| b.past.last_mut().unwrap().until -= 86_400);
    assert_eq!(yesterday(), Some(None));
    use_now(None);
}
