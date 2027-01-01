//! Ce que l'assistant montre pendant qu'il agit. Un seul endroit, à relier au panneau de réponse (branche apparence) :
//! `progress` -> `answer::progress_part`, `reply` -> `answer::reply`, `ended` -> `answer::finish`, `resumed` -> `answer::progress`.
//! Ici, en attendant, une ligne sous la forme d'un court message. Rien n'est lu à voix haute.
use buadive_core::daily::work;
use buadive_core::persona::say;
use parking_lot::Mutex;
use std::time::Duration;

/// Comment une action se termine. Jamais en silence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End { Done, Paused, Replaced, Abandoned(String) }

/// Les dernières lignes, pour les essais et pour « tu m'as dit quoi ? ».
static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());
pub fn lines() -> Vec<String> { LINES.lock().clone() }
#[cfg(test)]
pub fn forget() { LINES.lock().clear(); }

fn line(text: &str, stay: Duration) {
    { let mut l = LINES.lock(); l.push(text.into()); if l.len() > 40 { l.remove(0); } }
    if !cfg!(test) { buadive_cursor::show_caption(&text.replace("==", ""), stay); }
}

/// Avancement discret : secondes restantes et part faite (0 à 1). Le nouveau panneau l'affichera ; d'ici là « tu fais quoi ? » le dit.
pub fn progress(_text: &str, _left: Option<u64>, _part: Option<f32>) {}

/// L'arrêt : toujours affiché, quels que soient les réglages, et assez longtemps pour être lu.
pub fn halted(text: &str) { work::shown(text); line(text, buadive_cursor::reading_time(text).max(Duration::from_secs(8))); }

/// Une phrase courte sous l'action en cours, sans la cacher ni l'arrêter.
pub fn reply(text: &str) {
    let text = text.trim();
    if text.is_empty() { return; }
    work::shown(text);
    line(text, buadive_cursor::reading_time(text));
}
/// Ce qui a été compris, en quelques mots.
pub fn heard(text: &str) { line(text, Duration::from_millis(2_600)); }

/// « Ouvre Paint et dessine... » : assez pour savoir de quoi on parle.
pub fn short(goal: &str) -> String {
    let goal = goal.split_whitespace().collect::<Vec<_>>().join(" ");
    let goal = goal.trim_end_matches(['.', '!', ' ']);
    if goal.chars().count() <= 46 { return goal.into(); }
    let cut: String = goal.chars().take(46).collect();
    format!("{}…", cut.rsplit_once(' ').map_or(cut.as_str(), |c| c.0))
}
pub fn ended(end: End, goal: &str) {
    let g = short(goal);
    if g.is_empty() { return; }
    heard(&match end {
        End::Done => format!("{} : « {g} »", say("Fini", "Done")),
        End::Paused => format!("{} : « {g} ». {}", say("En pause", "Paused"), say("Je le reprends juste après.", "I'll go back to it right after.")),
        End::Replaced => format!("{} « {g} ».", say("Compris, je fais ça à la place de", "Got it, doing that instead of")),
        End::Abandoned(why) => format!("{} « {g} »{}", say("J'abandonne", "Dropping"), if why.is_empty() { ".".into() } else { format!(" : {why}.") }),
    });
}
pub fn resumed(goal: &str) { heard(&format!("{} « {} ».", say("Je reprends", "Back to"), short(goal))); }
