//! Ce qui a été copié récemment. En mémoire seulement : rien sur le disque, rien vers une IA, oublié à la fermeture.
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const MOST: usize = 20;
const LONGEST: usize = 20_000;
/// Au-delà, c'est sans doute oublié, et inutile de garder.
const KEEP: Duration = Duration::from_secs(8 * 3600);
static ALL: Mutex<Vec<(String, Instant)>> = Mutex::new(Vec::new());
static OFF: AtomicBool = AtomicBool::new(false);

pub fn on() -> bool { !OFF.load(Ordering::Relaxed) }
pub fn set(on: bool) { OFF.store(!on, Ordering::Relaxed); if !on { forget(); } }
/// Un nouveau texte copié. Les secrets et les textes trop longs ne sont pas gardés.
pub fn note(text: &str) {
    if !on() || text.trim().is_empty() || text.len() > LONGEST || looks_secret(text) { return; }
    let mut all = ALL.lock();
    all.retain(|(t, at)| t != text && at.elapsed() < KEEP);
    all.push((text.into(), Instant::now()));
    if all.len() > MOST { all.remove(0); }
}
/// Un seul mot serré qui mélange lettres, chiffres et signes, ou un numéro de carte : sans doute un mot de passe ou une clé.
fn looks_secret(t: &str) -> bool {
    let t = t.trim();
    if t.contains("://") || t.contains(['\\', '/']) && !t.contains(char::is_whitespace) && t.len() > 30 { return false; }
    let one = !t.contains(char::is_whitespace);
    let has = |f: fn(char) -> bool| t.chars().any(f);
    let digits = t.chars().filter(char::is_ascii_digit).count();
    one && t.len() >= 8 && !t.contains('@') && has(|c| c.is_ascii_digit()) && has(|c| c.is_ascii_uppercase()) && has(|c| c.is_ascii_lowercase())
        || one && (4..=8).contains(&t.len()) && digits == t.len() || digits >= 13 && t.chars().all(|c| c.is_ascii_digit() || c == ' ' || c == '-')
        || { let f = crate::french::fold(t); ["mot de passe", "password", "api key", "secret key", "private key"].iter().any(|w| f.contains(w)) }
}
/// Du plus récent au plus ancien.
pub fn list() -> Vec<String> { let mut all = ALL.lock(); all.retain(|(_, at)| at.elapsed() < KEEP); all.iter().rev().map(|(t, _)| t.clone()).collect() }
pub fn forget() -> usize { std::mem::take(&mut *ALL.lock()).len() }

#[test]
fn copies_are_remembered_except_secrets() {
    for t in ["un", "deux", "un", "Tr0ub4dor&3xY", "4821", "4970 1012 3456 7890", "le mot de passe est x"] { note(t); }
    assert_eq!(list(), ["un", "deux"]);
    note("https://exemple.fr/Abc123def");
    assert_eq!(list().len(), 3);
    for i in 0..40 { note(&format!("texte numéro {i} assez long")); }
    assert_eq!(list().len(), MOST);
    set(false);
    note("rien");
    assert!(list().is_empty());
    set(true);
}
