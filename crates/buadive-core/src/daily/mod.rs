//! Demandes du quotidien comprises sur place, sans Claude : routines, son, lenteurs, mode jeu, alertes.
mod parse;
pub(crate) mod pattern;
pub mod phrases;
pub mod routines;
pub mod top;
pub mod facts;
pub mod talk;
pub mod volume;
pub mod learned;
pub mod work;
pub mod extras;
pub mod watching;
#[cfg(test)]
mod tests;

pub use parse::{parse, sound_key, starts, Daily, Move, Said, Waiting};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// Petits réglages changés à la voix, dans `quotidien.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choices {
    /// Prévenir quand un téléchargement est fini.
    pub alertes: bool,
    /// Noter les phrases mal entendues. Éteint tant que l'utilisateur ne le demande pas.
    pub journal: bool,
    /// Noms appris à la voix : chaînes, jeux, amis...
    pub mots: Vec<String>,
}

impl Default for Choices {
    fn default() -> Self { Self { alertes: true, journal: false, mots: Vec::new() } }
}

impl Choices {
    fn path() -> std::path::PathBuf { crate::AppConfig::config_path().with_file_name("quotidien.json") }
    pub fn load() -> Self {
        std::fs::read_to_string(Self::path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }
    pub fn save(&self) -> std::io::Result<()> { routines::write(&Self::path(), &serde_json::to_string_pretty(self)?) }
}

#[derive(Default)]
struct Memory { heard: [String; 2], names: Vec<String>, waiting: Option<(Waiting, Instant)>, last: Option<(String, Instant)>, journal: bool }
static MEMORY: Mutex<Memory> = Mutex::new(Memory { heard: [String::new(), String::new()], names: Vec::new(), waiting: None, last: None, journal: false });

/// Fin d'une attente voulue : l'écran affiche « En attente, 12 s ».
static PAUSE: Mutex<Option<Instant>> = Mutex::new(None);
pub fn pause_until(end: Option<Instant>) { *PAUSE.lock() = end; }
pub fn pause_left() -> Option<u64> { (*PAUSE.lock()).map(|e| e.saturating_duration_since(Instant::now()).as_secs()) }

/// Une question de Sky attend sa réponse une minute.
const PATIENCE: Duration = Duration::from_secs(60);

pub fn set_names(names: Vec<String>) { MEMORY.lock().names = names; }
pub fn set_journal(on: bool) { MEMORY.lock().journal = on; }
pub fn journal_on() -> bool { MEMORY.lock().journal }
pub fn wait_for(what: Option<Waiting>) { MEMORY.lock().waiting = what.map(|w| (w, Instant::now())); }
pub fn take_waiting() -> Option<Waiting> { MEMORY.lock().waiting.take().map(|w| w.0) }
fn known() -> (Vec<String>, Option<Waiting>) {
    let m = MEMORY.lock();
    (m.names.clone(), m.waiting.as_ref().filter(|(_, at)| at.elapsed() < PATIENCE).map(|(w, _)| w.clone()))
}

/// La demande, si elle est entièrement comprise ici.
pub fn understand(raw: &str) -> Option<Daily> {
    let text = &*crate::speech::repaired(raw);
    // Arrêté : ce qu'il dit concerne d'abord ce qui est figé.
    if crate::mission::stopped() && let Some(ask) = crate::mission::heard::hear(text) { return Some(Daily::Mission(ask)); }
    // Pendant une dictée, tout est du texte, sauf ce qui la finit.
    if extras::dictating() { return extras::hear(raw).map(Daily::Extra); }
    if let Some(said) = crate::style::heard::hear(text) { return Some(Daily::Style(said)); }
    if let Some(said) = crate::trust::hear(text) { return Some(Daily::Trust(said)); }
    if let Some(said) = crate::replies::heard::hear(text) { return Some(Daily::Replies(said)); }
    if let Some(ask) = crate::zones::heard::hear(text) { return Some(Daily::Zone(ask)); }
    if let Some(ask) = crate::mission::heard::about_the_past(text) { return Some(Daily::Mission(ask)); }
    // Pendant qu'il dicte sa liste, tout ce qu'il dit la concerne : rien ne s'exécute.
    if let Some(order) = top::hear(text) { return Some(Daily::Top(order)); }
    if let Some(order) = learned::hear(text) { return Some(Daily::Learned(order)); }
    let (names, waiting) = known();
    if waiting.is_none() && let Some(order) = watching::hear(text) { return Some(Daily::Watching(order)); }
    if waiting.is_none() && let Some(e) = extras::hear(text) { return Some(Daily::Extra(e)); }
    if waiting.is_none() && let Some(order) = work::hear(text) { return Some(Daily::Work(order)); }
    if waiting.is_none() && let Some(v) = volume::hear(text) { return Some(Daily::Volume(v)); }
    if waiting.is_none() && let Some(f) = facts::hear(text) { return Some(Daily::Fact(f)); }
    parse(text, &names, waiting.as_ref())
}

/// Une petite demande entière, faite ici, que rien ne prolonge d'habitude : elle peut partir plus vite.
pub fn is_whole(text: &str) -> bool {
    if text.split_whitespace().count() > 9 { return false; }
    use work::Work;
    match understand(text) {
        Some(Daily::Fact(f)) => !matches!(f, facts::Fact::Folder { .. }),
        Some(Daily::Work(w)) => matches!(w, Work::Again | Work::Status | Work::Left | Work::StopJob(Some(_)) | Work::PauseJob(Some(_)) | Work::ResumeJob(Some(_))),
        Some(Daily::Sound | Daily::Title | Daily::Slow | Daily::Usage | Daily::Downloads | Daily::Untile | Daily::MediaOf(..)) => true,
        Some(Daily::Media(m)) => m != Move::Pause || text.split_whitespace().count() > 3,
        Some(Daily::Volume(v)) => text.split_whitespace().count() > 2 && (v.app.is_some() || !matches!(v.level, volume::Level::Mute | volume::Level::Unmute)),
        _ => crate::french::stands_alone(text) || crate::english::stands_alone(text),
    }
}

/// La phrase en cours peut encore devenir une demande d'ici : ne rien lancer avant la fin.
pub fn may_become(text: &str) -> bool {
    let (names, waiting) = known();
    waiting.is_some() || top::recording() || extras::dictating() || starts(text, &names)
}

/// Sky vient de poser une question.
pub fn is_waiting() -> bool { known().1.is_some() || top::recording() || extras::dictating() }

/// Ce que Sky vient de faire seule, pour que Claude comprenne la suite de la conversation.
pub fn remember(said: &str, answer: &str) {
    let line = format!("user: \"{said}\" -> Sky: \"{}\"", answer.chars().take(300).collect::<String>());
    MEMORY.lock().last = Some((line, Instant::now()));
}
pub fn take_note() -> Option<String> {
    MEMORY.lock().last.take().filter(|(_, at)| at.elapsed() < Duration::from_secs(180)).map(|(l, _)| l)
}

/// Les deux dernières phrases entendues, en mémoire seulement : « tu as mal compris » parle de l'avant-dernière.
pub fn heard(text: &str) {
    let mut m = MEMORY.lock();
    m.heard.swap(0, 1);
    m.heard[1] = text.chars().take(300).collect();
}
pub fn heard_before() -> String { MEMORY.lock().heard[0].clone() }

/// Journal des phrases mal entendues : un fichier texte sur ce PC, éteint par défaut.
pub mod journal {
    const KEEP: usize = 200;
    pub fn path() -> std::path::PathBuf { crate::AppConfig::config_path().with_file_name("phrases-mal-entendues.txt") }
    pub fn lines() -> Vec<String> { std::fs::read_to_string(path()).unwrap_or_default().lines().map(str::to_string).collect() }
    /// `false` : rien écrit (éteint, vide, ou la phrase parle d'un secret).
    pub fn note(phrase: &str) -> bool {
        let phrase = phrase.split_whitespace().collect::<Vec<_>>().join(" ");
        if !super::journal_on() || phrase.is_empty() || crate::speech::sensitive(&phrase) { return false; }
        let mut all = lines();
        all.push(format!("{}  {phrase}", chrono::Local::now().format("%d/%m %H:%M")));
        let from = all.len().saturating_sub(KEEP);
        super::routines::write(&path(), &(all[from..].join("\n") + "\n")).is_ok()
    }
    pub fn erase() -> bool { !path().exists() || std::fs::remove_file(path()).is_ok() }
}
