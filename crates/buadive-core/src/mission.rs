//! La mission en cours et son journal : ce qui a vraiment été fait, noté au moment où c'est fait.
//! Après un arrêt, elle est gardée telle quelle : but, étapes faites, étape en cours, suite prévue. Rien ne repart sans l'utilisateur.
//! Le journal reste sur ce PC. Il ne contient jamais ce qui a été écrit ou envoyé, seulement où et à qui.
pub mod heard;
#[cfg(test)]
mod tests;

use crate::daily::routines::write;
use crate::halt::Why;
use crate::persona::say;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Regarder, attendre : ne change rien.
    Look,
    Open, Click, Write,
    /// Un message ou un formulaire parti.
    Send,
    File, Window, Other,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    pub at: i64,
    /// Une phrase simple, sans le texte tapé.
    pub what: String,
    pub kind: Kind,
    /// L'appli ou la page, et la fenêtre : « Discord », « @lea ».
    #[serde(default)]
    pub place: String,
    #[serde(default)]
    pub file: Option<String>,
    pub ok: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State { Running, Stopped, Done, Failed, Dropped }

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mission {
    pub goal: String,
    pub began: i64,
    pub ended: Option<i64>,
    pub state: State,
    pub steps: Vec<Step>,
    /// L'étape commencée, pas finie.
    pub doing: Option<Step>,
    /// Ce que l'IA avait prévu juste après.
    pub next: Vec<String>,
    /// Interdit ajouté pour cette mission : « ne va pas dans tel dossier ».
    #[serde(default)]
    pub banned: Vec<String>,
}

const STEPS: usize = 300;
const KEPT: usize = 120;
static NOW: Mutex<Option<Mission>> = Mutex::new(None);
/// La demande suivante reprend la mission arrêtée au lieu d'en ouvrir une autre.
static RESUMING: Mutex<Option<String>> = Mutex::new(None);

#[cfg(not(test))]
fn file(name: &str) -> PathBuf { crate::AppConfig::config_path().with_file_name(name) }
#[cfg(test)]
fn file(name: &str) -> PathBuf { std::env::temp_dir().join(format!("mission-essai-{}", std::process::id())).join(name) }
fn clock() -> i64 { chrono::Local::now().timestamp() }
fn keep(m: &Mission) { put("mission.json", &serde_json::to_string(m).unwrap_or_default()); }
fn put(name: &str, text: &str) { if let Err(e) = write(&file(name), text) { tracing::warn!("Mission not saved: {e}"); } }

/// Au démarrage : une mission arrêtée avant la fermeture est toujours là, toujours arrêtée.
pub fn load() {
    let kept = std::fs::read_to_string(file("mission.json")).ok().and_then(|s| serde_json::from_str::<Mission>(&s).ok());
    if let Some(mut m) = kept && matches!(m.state, State::Stopped | State::Running) { m.state = State::Stopped; *NOW.lock() = Some(m); }
}

/// Une demande commence. Rend la note à donner à l'IA si elle reprend une mission arrêtée.
pub fn begin(goal: &str) -> Option<String> {
    let mut now = NOW.lock();
    if RESUMING.lock().take().is_some_and(|g| g == goal) && let Some(m) = now.as_mut().filter(|m| m.goal == goal) {
        m.state = State::Running;
        m.ended = None;
        return Some(note(m));
    }
    crate::trust::for_mission(crate::trust::in_request(goal));
    if let Some(mut old) = now.take() { if old.state == State::Stopped { old.state = State::Dropped; } archive(old); }
    *now = Some(Mission { goal: goal.into(), began: clock(), ended: None, state: State::Running, steps: vec![], doing: None, next: vec![], banned: vec![] });
    None
}
fn note(m: &Mission) -> String {
    let mut out = String::from("RESUMING A MISSION THE USER STOPPED. Read the screen first: it may have changed. Go on from the step below and never redo a step already done.\nAlready done:\n");
    let real: Vec<&Step> = m.steps.iter().filter(|s| s.ok && s.kind != Kind::Look).collect();
    for s in &real[real.len().saturating_sub(25)..] { out += &format!("- {}{}\n", s.what, at(s)); }
    if let Some(d) = &m.doing { out += &format!("Interrupted during (may or may not have happened, check): {}{}\n", d.what, at(d)); }
    if !m.next.is_empty() { out += &format!("Was going to: {}\n", m.next.join("; ")); }
    if !m.banned.is_empty() { out += &format!("FORBIDDEN by the user for this mission: {}\n", m.banned.join("; ")); }
    out
}
fn at(s: &Step) -> String { if s.place.is_empty() { String::new() } else { format!(" ({})", s.place) } }

/// La phrase s'est complétée depuis : « ouvre Discord » devient « ouvre Discord et écris à Léa ».
pub fn retitle(goal: &str) { if let Some(m) = NOW.lock().as_mut().filter(|m| m.state == State::Running && !goal.is_empty()) { m.goal = goal.into(); if let Some(l) = crate::trust::in_request(goal) { crate::trust::for_mission(Some(l)); } } }

/// Une étape commence. Si elle est coupée par un arrêt, elle reste « en cours ».
pub fn doing(what: &str, kind: Kind, place: &str, path: Option<String>) {
    if let Some(m) = NOW.lock().as_mut().filter(|m| m.state == State::Running) { m.doing = Some(Step { at: clock(), what: what.into(), kind, place: place.into(), file: path, ok: false }); }
}
/// Elle est finie. `ok` : le programme a vu qu'elle a réussi.
pub fn did(ok: bool) {
    let mut now = NOW.lock();
    let Some(m) = now.as_mut().filter(|m| m.state == State::Running) else { return };
    let Some(mut s) = m.doing.take() else { return };
    s.ok = ok;
    // Regarder dix fois l'écran ne remplit pas le journal.
    if s.kind == Kind::Look && m.steps.last().is_some_and(|l| l.kind == Kind::Look && l.what == s.what) { return; }
    m.steps.push(s);
    if m.steps.len() > STEPS { m.steps.remove(0); }
}
pub fn plan(next: &[String]) { if let Some(m) = NOW.lock().as_mut().filter(|m| m.state == State::Running) { m.next = next.iter().take(4).cloned().collect(); } }

/// L'arrêt : tout est figé et gardé sur le disque.
pub fn stopped_by(_: Why) { let mut now = NOW.lock(); if let Some(m) = now.as_mut().filter(|m| m.state == State::Running) { m.state = State::Stopped; m.ended = Some(clock()); keep(m); } }
pub fn finish(ok: bool) {
    // La tâche peut voir l'arrêt avant que la mission soit figée : elle n'est pas finie, elle est arrêtée.
    if !crate::halt::valid() { return stopped_by(Why::Voice); }
    let mut now = NOW.lock();
    if now.as_ref().is_none_or(|m| m.state != State::Running) { return; }
    let Some(mut m) = now.take() else { return };
    drop(now);
    m.state = if ok { State::Done } else { State::Failed };
    archive(m);
}
fn archive(mut m: Mission) {
    m.ended.get_or_insert_with(clock);
    (m.doing, m.next) = (None, vec![]);
    let _ = std::fs::remove_file(file("mission.json"));
    if !m.steps.iter().any(|s| s.kind != Kind::Look) { return; }
    // Une demande qui parle d'un secret n'est pas recopiée.
    m.goal = if crate::speech::sensitive(&m.goal) { say("(demande privée)", "(private request)").into() } else { m.goal.chars().take(160).collect() };
    let mut all = journal();
    all.push(m);
    let from = all.len().saturating_sub(KEPT);
    put("journal.json", &serde_json::to_string(&all[from..]).unwrap_or_default());
}
/// Ce qui est parti pendant la mission en cours : où, et combien de fois.
pub fn sent() -> Vec<String> { NOW.lock().as_ref().map(|m| { let mut v: Vec<String> = m.steps.iter().filter(|s| s.kind == Kind::Send && s.ok).map(|s| s.place.clone()).collect(); v.dedup(); v }).unwrap_or_default() }
pub fn journal() -> Vec<Mission> { std::fs::read_to_string(file("journal.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default() }
/// Pour l'affichage, à chaque image : relu seulement quand le fichier a changé.
pub fn journal_seen() -> Vec<Mission> {
    static SEEN: Mutex<Option<(std::time::SystemTime, Vec<Mission>)>> = Mutex::new(None);
    let Ok(at) = std::fs::metadata(file("journal.json")).and_then(|m| m.modified()) else { return vec![] };
    let mut seen = SEEN.lock();
    if seen.as_ref().is_none_or(|(t, _)| *t != at) { *seen = Some((at, journal().into_iter().rev().take(8).rev().collect())); }
    seen.as_ref().map(|s| s.1.clone()).unwrap_or_default()
}
pub fn erase_journal() -> bool { let p = file("journal.json"); !p.exists() || std::fs::remove_file(p).is_ok() }

pub fn current() -> Option<Mission> { NOW.lock().clone() }
pub fn stopped() -> bool { NOW.lock().as_ref().is_some_and(|m| m.state == State::Stopped) }
pub fn banned() -> Vec<String> { NOW.lock().as_ref().map(|m| m.banned.clone()).unwrap_or_default() }

/// « Reprends », « reprends mais ne va pas dans tel dossier » : le but à relancer.
pub fn resume(ban: Option<&str>) -> Option<String> {
    let mut now = NOW.lock();
    let m = now.as_mut().filter(|m| m.state == State::Stopped)?;
    if let Some(b) = ban.map(str::trim).filter(|b| !b.is_empty()) { m.banned.push(b.into()); keep(m); }
    *RESUMING.lock() = Some(m.goal.clone());
    Some(m.goal.clone())
}
/// « Laisse tomber » : abandonnée, rien n'est effacé.
pub fn drop_it() -> Option<String> {
    let mut m = { let mut now = NOW.lock(); if now.as_ref().is_none_or(|m| m.state != State::Stopped) { return None; } now.take()? };
    let goal = m.goal.clone();
    m.state = State::Dropped;
    archive(m);
    Some(goal)
}

fn count(m: &Mission) -> usize { m.steps.iter().filter(|s| s.kind != Kind::Look).count() }
fn upper(s: &str) -> String { let mut c = s.chars(); c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str()) }

/// Ce qui s'affiche à l'instant de l'arrêt.
pub fn halted_line(why: Why) -> String {
    let head = match why {
        Why::Surprise | Why::Doubt => say("Je me suis arrêté. Je t'écoute.", "I've stopped. I'm listening."),
        Why::Mouse => say("Tu as repris la souris, je me suis arrêté.", "You took the mouse, so I stopped."),
        _ => say("Arrêt compris.", "Stopped."),
    };
    let now = NOW.lock();
    let Some(m) = now.as_ref().filter(|m| m.state == State::Stopped) else { return head.into() };
    let n = count(m);
    let was = match &m.doing {
        Some(d) => format!("{} {}{}.", say("J'en étais à :", "I was at:"), d.what, at(d)),
        None if !m.next.is_empty() && n > 0 => format!("{} {}.", say("Je m'apprêtais à la suite :", "I was about to go on:"), m.next[0]),
        None if n == 0 => say("Je n'avais encore rien touché.", "I hadn't touched anything yet.").into(),
        None => say("Je réfléchissais à la suite.", "I was thinking about the next step.").into(),
    };
    format!("{head} {was} {}", say("Dis « reprends » ou « laisse tomber ».", "Say \"resume\" or \"drop it\"."))
}

/// « Tu fais quoi ? » pendant l'arrêt.
pub fn say_doing(m: &Mission) -> String {
    let n = count(m);
    let steps = if n == 0 { say("rien de fait encore", "nothing done yet").to_string() } else { format!("{n} {}", if n == 1 { say("étape faite", "step done") } else { say("étapes faites", "steps done") }) };
    let was = m.doing.as_ref().map_or_else(|| say("Je n'avais pas d'action en cours.", "No action was in progress.").to_string(), |d| format!("{} {}{}.", say("J'étais à :", "I was at:"), d.what, at(d)));
    format!("{} « {} », {steps}. {was}", say("Je suis arrêté. Mission :", "I'm stopped. Mission:"), m.goal.chars().take(90).collect::<String>())
}
/// « T'allais faire quoi ? »
pub fn say_next(m: &Mission) -> String {
    let mut out = String::new();
    if let Some(d) = &m.doing { out = format!("{} {}{}. ", say("J'étais à :", "I was at:"), d.what, at(d)); }
    out += &if m.next.is_empty() { say("La suite n'était pas encore décidée.", "The next step wasn't decided yet.").to_string() } else { format!("{} {}.", say("Ensuite, je comptais :", "Then I was going to:"), m.next.join(", ")) };
    out
}
/// « Qu'est-ce que t'as touché ? » : tout ce qui a changé quelque chose, regroupé.
pub fn say_touched(m: &Mission, only: Option<Kind>) -> String {
    let mut seen: Vec<(String, usize)> = vec![];
    for s in m.steps.iter().filter(|s| s.kind != Kind::Look && only.is_none_or(|k| k == s.kind)) {
        let line = format!("{}{}{}{}", upper(&s.what), at(s), s.file.as_ref().map(|f| format!(" : {f}")).unwrap_or_default(), if s.ok { "" } else { say(" (pas confirmé)", " (not confirmed)") });
        match seen.iter_mut().find(|(l, _)| *l == line) { Some(x) => x.1 += 1, None => seen.push((line, 1)) }
    }
    if seen.is_empty() {
        return match only {
            Some(Kind::Send) => say("Aucun message envoyé.", "No message sent."),
            Some(Kind::File) => say("Aucun fichier touché.", "No file touched."),
            _ => say("Rien : j'ai seulement regardé l'écran.", "Nothing: I only looked at the screen."),
        }.into();
    }
    let more = seen.len().saturating_sub(10);
    let mut out: Vec<String> = seen.into_iter().skip(more).map(|(l, n)| if n > 1 { format!("• {l} ×{n}") } else { format!("• {l}") }).collect();
    if more > 0 { out.insert(0, format!("{more} {}", say("actions plus tôt, puis :", "earlier actions, then:"))); }
    out.join("\n")
}

/// Pour une autre question pendant l'arrêt : les faits, et rien d'autre.
pub fn facts() -> Option<String> {
    let now = NOW.lock();
    let m = now.as_ref().filter(|m| m.state == State::Stopped)?;
    Some(format!("[STOPPED MISSION] {}\n[DONE]\n{}\n[WAS DOING] {}\n[PLANNED NEXT] {}\n", m.goal, say_touched(m, None), m.doing.as_ref().map_or("nothing".into(), |d| format!("{}{}", d.what, at(d))), if m.next.is_empty() { "not decided".into() } else { m.next.join("; ") }))
}
