//! Le nom de l'assistante et les deux langues : celle de l'interface (réglage) et celle que parle l'utilisateur.
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

static NAME: RwLock<String> = RwLock::new(String::new());
/// Langue parlée : pas encore entendue, français, anglais.
static SPOKEN: AtomicU8 = AtomicU8::new(0);
static FRENCH: AtomicBool = AtomicBool::new(true);

/// La langue de l'interface. Une nouvelle installation est en anglais.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language { English, French }
impl Language {
    /// Un profil d'avant ce réglage n'a que du français à l'écran : il le garde.
    pub fn before() -> Self { Self::French }
}
/// Appelé à chaque lecture et à chaque changement des réglages.
static CHOSEN: AtomicBool = AtomicBool::new(false);
/// La langue lue dans les réglages au démarrage. Une relecture plus tard ne défait pas un choix qui vient d'être fait.
pub fn start_interface(language: Language) { if !CHOSEN.load(Ordering::Relaxed) { set_interface(language); } }
pub fn set_interface(language: Language) { CHOSEN.store(true, Ordering::Relaxed); FRENCH.store(language == Language::French, Ordering::Relaxed); }
pub fn interface_french() -> bool { FRENCH.load(Ordering::Relaxed) }

/// Valeur tant que rien n'est réglé.
pub const DEFAULT_NAME: &str = crate::brand::NAME;

pub fn set_name(name: &str) {
    let clean: String = name.chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '\'')).take(24).collect();
    *NAME.write() = clean.trim().to_string();
}
pub fn name() -> String {
    let n = NAME.read();
    if n.is_empty() { DEFAULT_NAME.into() } else { n.clone() }
}

/// Phrase clairement anglaise. Dans le doute, `false`.
pub fn is_english(text: &str) -> bool {
    const EN: &[&str] = &["the", "what", "is", "are", "you", "my", "me", "please", "how", "on", "about", "give", "open", "show", "stop", "can", "do", "it", "this", "that", "with", "and", "doing", "long", "left", "say", "did"];
    let low = text.to_lowercase();
    let words: Vec<&str> = low.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let hits = words.iter().filter(|w| EN.contains(w)).count();
    hits >= 2 && hits * 4 >= words.len() && !crate::french::looks_french(text)
}
/// À appeler pour chaque demande complète : les réponses faites sur place suivent sa langue.
pub fn note_language(text: &str) {
    if is_english(text) { SPOKEN.store(2, Ordering::Relaxed); }
    else if crate::french::looks_french(text) || text.split_whitespace().count() >= 4 { SPOKEN.store(1, Ordering::Relaxed); }
}
/// Tant qu'il n'a rien dit de clair, la langue de l'interface.
pub fn english() -> bool { match SPOKEN.load(Ordering::Relaxed) { 0 => !interface_french(), n => n == 2 } }
/// Le texte dans la langue de l'utilisateur.
/// `format!` dans la langue de l'utilisateur : le français d'abord, puis l'anglais.
#[macro_export]
macro_rules! sayf {
    ($fr:literal, $en:literal $($rest:tt)*) => { if $crate::persona::english() { format!($en $($rest)*) } else { format!($fr $($rest)*) } };
}
pub fn say<'a>(fr: &'a str, en: &'a str) -> &'a str { if english() { en } else { fr } }

#[test]
fn language_is_guessed_with_care() {
    for s in ["What are you doing?", "Give me the news on AI", "How long is left?"] { assert!(is_english(s), "{s}"); }
    for s in ["Ouvre Discord", "Tu fais quoi ?", "Mets la vidéo en pause", "OK", "Spotify"] { assert!(!is_english(s), "{s}"); }
}
