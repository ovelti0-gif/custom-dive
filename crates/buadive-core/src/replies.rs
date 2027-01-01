//! Répondre à la place de l'utilisateur : à qui il l'a permis, son ton avec cette personne, et ce qui ne part jamais tout seul.
//! Rien n'est gardé des messages : seulement des notes de style, visibles et effaçables.
pub mod check;
pub mod heard;
pub mod tone;

use crate::french::fold;
use crate::persona::say;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};
pub use check::{judge, serious, Verdict};
pub use tone::Tone;

/// Une permission. `person` vide : toute l'appli. `app` vide : cette personne partout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Right { pub person: String, pub app: String }
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Kept { droits: Vec<Right>, tons: Vec<(String, Tone)> }

fn file() -> std::path::PathBuf { crate::AppConfig::config_path().with_file_name("reponses.json") }
static KEPT: Mutex<Option<Kept>> = Mutex::new(None);
/// « Réponds à Paul à ma place » : cette fois seulement, et pas longtemps.
static ONCE: Mutex<Vec<(Right, Instant)>> = Mutex::new(Vec::new());
const SOON: Duration = Duration::from_secs(20 * 60);
/// Envois récents, pour arrêter une conversation entre robots : (personne, quand).
static SENT: Mutex<Vec<(String, Instant)>> = Mutex::new(Vec::new());

fn kept<T>(f: impl FnOnce(&mut Kept) -> T) -> T { f(KEPT.lock().get_or_insert_with(|| if cfg!(test) { Kept::default() } else { std::fs::read_to_string(file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default() })) }
fn save() -> std::io::Result<()> { if cfg!(test) { return Ok(()); } let text = kept(|k| serde_json::to_string_pretty(k))?; crate::daily::routines::write(&file(), &text) }

fn key(s: &str) -> String { fold(s).chars().filter(|c| c.is_alphanumeric()).collect() }
/// « Paul » vaut pour « Paul Durand », jamais pour « Pauline ».
fn same_person(asked: &str, shown: &str) -> bool {
    let words = |s: &str| fold(s).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect::<Vec<_>>();
    let (a, b) = (words(asked), words(shown));
    !a.is_empty() && a.iter().all(|w| b.contains(w))
}
fn same_app(asked: &str, shown: &str) -> bool { asked.is_empty() || { let (a, b) = (key(asked), key(shown)); !b.is_empty() && (b.contains(&a) || a.contains(&b)) } }
impl Right {
    fn covers(&self, person: &str, app: &str) -> bool { same_app(&self.app, app) && (self.person.is_empty() || same_person(&self.person, person)) }
    pub fn said(&self) -> String {
        match (self.person.as_str(), self.app.as_str()) { ("", a) => format!("{} {a}", say("tout le monde sur", "everyone on")), (p, "") => p.into(), (p, a) => format!("{p} {} {a}", say("sur", "on")) }
    }
}

pub fn allow(right: Right, always: bool) -> std::io::Result<()> {
    if !always { let mut o = ONCE.lock(); o.retain(|(_, t)| t.elapsed() < SOON); o.push((right, Instant::now())); return Ok(()); }
    kept(|k| if !k.droits.contains(&right) { k.droits.push(right); });
    save()
}
/// Retire. `None` : tout. Rend ce qui a été retiré.
pub fn forbid(right: Option<&Right>) -> std::io::Result<Vec<Right>> {
    let hit = |r: &Right| right.is_none_or(|x| (x.person.is_empty() || same_person(&x.person, &r.person) || same_person(&r.person, &x.person)) && (x.app.is_empty() || same_app(&x.app, &r.app)));
    let mut gone: Vec<Right> = kept(|k| { let (out, stay) = std::mem::take(&mut k.droits).into_iter().partition(hit); k.droits = stay; out });
    let mut once = ONCE.lock();
    gone.extend(once.iter().filter(|(r, _)| hit(r)).map(|(r, _)| r.clone()));
    once.retain(|(r, _)| !hit(r));
    drop(once);
    save()?;
    Ok(gone)
}
pub fn rights() -> Vec<Right> { kept(|k| k.droits.clone()) }
/// A-t-il le droit de répondre à cette personne, ici, maintenant ?
pub fn may(person: &str, app: &str) -> bool {
    if person.trim().is_empty() { return false; }
    kept(|k| k.droits.iter().any(|r| r.covers(person, app))) || ONCE.lock().iter().any(|(r, t)| t.elapsed() < SOON && r.covers(person, app))
}
/// Une appli où une permission durable existe : un message qui arrive peut le réveiller.
pub fn standing(app: &str) -> bool { kept(|k| k.droits.iter().any(|r| !r.app.is_empty() && same_app(&r.app, app))) }

const BURST: Duration = Duration::from_secs(10 * 60);
const MOST: usize = 6;
/// Trop de réponses d'affilée à la même personne : quelque chose tourne en rond.
pub fn too_many(person: &str) -> bool { let mut s = SENT.lock(); s.retain(|(_, t)| t.elapsed() < BURST); s.iter().filter(|(p, _)| *p == key(person)).count() >= MOST }
pub fn sent(person: &str) {
    SENT.lock().push((key(person), Instant::now()));
    // « Une fois » est consommé.
    let mut once = ONCE.lock();
    if let Some(i) = once.iter().position(|(r, _)| !r.person.is_empty() && same_person(&r.person, person)) { once.remove(i); }
}

pub fn learn(person: &str, tone: &Tone) {
    if tone.from < 3 { return; }
    kept(|k| { let id = person.trim().to_string(); k.tons.retain(|(p, _)| key(p) != key(&id)); k.tons.push((id, tone.clone())); if k.tons.len() > 60 { k.tons.remove(0); } });
    if let Err(e) = save() { tracing::debug!("Style notes not saved: {e}"); }
}
pub fn tone(person: &str) -> Option<Tone> { kept(|k| k.tons.iter().find(|(p, _)| key(p) == key(person)).map(|(_, t)| t.clone())) }
pub fn tones() -> Vec<(String, Tone)> { kept(|k| k.tons.clone()) }
/// Efface les notes de style. `None` : toutes.
pub fn forget_tone(person: Option<&str>) -> std::io::Result<usize> {
    let n = kept(|k| { let n = k.tons.len(); k.tons.retain(|(p, _)| person.is_some_and(|x| !same_person(x, p))); n - k.tons.len() });
    save()?;
    Ok(n)
}

#[cfg(test)]
pub(crate) static ONE: Mutex<()> = Mutex::new(());
#[test]
fn he_answers_only_where_he_was_allowed() {
    let _one = ONE.lock();
    forbid(None).unwrap();
    assert!(!may("Paul", "Discord"));
    let r = |p: &str, a: &str| Right { person: p.into(), app: a.into() };
    allow(r("Paul", "Discord"), true).unwrap();
    assert!(may("Paul Durand", "discord") && !may("Pauline", "Discord") && !may("Paul", "web.whatsapp.com") && !may("", "Discord"));
    allow(r("", "WhatsApp"), true).unwrap();
    assert!(may("Léa", "web.whatsapp.com") && standing("whatsapp") && !standing("telegram"));
    // Une fois : consommé par l'envoi.
    allow(r("Karim", ""), false).unwrap();
    assert!(may("Karim", "Telegram"));
    sent("Karim");
    assert!(!may("Karim", "Telegram"));
    assert_eq!(forbid(Some(&r("Paul", ""))).unwrap(), [r("Paul", "Discord")]);
    assert!(!may("Paul", "Discord") && may("Léa", "whatsapp"));
    for _ in 0..MOST { assert!(!too_many("Léa")); sent("Léa"); }
    assert!(too_many("léa"));
    forbid(None).unwrap();
    assert!(rights().is_empty());
}
