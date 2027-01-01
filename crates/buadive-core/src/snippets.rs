//! Les textes à soi : signature, adresse pro, réponse type. Sur ce PC, dans `textes.json`. Jamais un secret.
use crate::daily::sound_key;
use parking_lot::Mutex;

static ALL: Mutex<Option<Vec<(String, String)>>> = Mutex::new(None);
fn file() -> std::path::PathBuf { crate::AppConfig::config_path().with_file_name("textes.json") }
fn with<T>(f: impl FnOnce(&mut Vec<(String, String)>) -> T) -> T { f(ALL.lock().get_or_insert_with(|| if cfg!(test) { vec![] } else { std::fs::read_to_string(file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default() })) }
fn save() -> bool { cfg!(test) || with(|v| serde_json::to_string_pretty(v)).is_ok_and(|s| crate::daily::routines::write(&file(), &s).is_ok()) }

#[derive(Debug, PartialEq, Eq)]
pub enum Kept { Yes, Secret, Failed }
pub fn keep(name: &str, text: &str) -> Kept {
    if text.trim().is_empty() || text.len() > 20_000 { return Kept::Failed; }
    // Un numéro de téléphone a sa place ici, un mot de passe non.
    if secret(text) || secret(name) { return Kept::Secret; }
    with(|v| { v.retain(|(n, _)| sound_key(n) != sound_key(name)); v.push((name.trim().into(), text.trim().into())); });
    if save() { Kept::Yes } else { Kept::Failed }
}
fn secret(t: &str) -> bool { let f = crate::french::fold(t).replace('-', " "); ["mot de passe", "mdp", "code secret", "code pin", "password", "carte bancaire", "carte bleue", "cryptogramme", "iban", "cle api", "api key"].iter().any(|s| f.contains(s)) }
pub fn find(name: &str) -> Option<String> { with(|v| v.iter().find(|(n, _)| sound_key(n) == sound_key(name)).map(|(_, t)| t.clone())) }
pub fn names() -> Vec<String> { with(|v| v.iter().map(|(n, _)| n.clone()).collect()) }
pub fn remove(name: &str) -> bool { let gone = with(|v| { let n = v.len(); v.retain(|(x, _)| sound_key(x) != sound_key(name)); n != v.len() }); gone && save() }

#[test]
fn own_texts_come_back_exactly() {
    assert_eq!(keep("essai signature", "Bien à vous,\nMoi"), Kept::Yes);
    assert_eq!(find("Essai signatures").as_deref(), Some("Bien à vous,\nMoi"));
    assert_eq!(keep("wifi", "le mot de passe est lapin"), Kept::Secret);
    assert!(remove("essai signature") && find("essai signature").is_none() && !remove("essai signature"));
}
