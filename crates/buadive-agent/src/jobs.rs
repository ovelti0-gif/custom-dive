//! Travaux en fond : ce qui tourne, où ça en est, combien de temps il reste, arrêter ou mettre en pause.
//! Tout est lu dans l'état réel, sans modèle. Les durées passées servent aux estimations suivantes.
use crate::harness::{Activity, LiveStatus};
use buadive_core::daily::work;
use buadive_core::persona::say;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind { Point, Ask, /// Un dessin : il tient la souris, il est devant.
    Draw }
impl Kind {
    fn id(self) -> &'static str { match self { Self::Point => "point", Self::Ask => "demande", Self::Draw => "dessin" }
    }
    /// Travaille avec la souris et le clavier, au lieu de rester en fond.
    fn front(self) -> bool { self == Self::Draw }
    /// Avant la première mesure.
    fn guess(self) -> Duration { Duration::from_secs(match self { Self::Point => 160, Self::Ask => 120, Self::Draw => 90 }) }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State { Running, Done, Failed, Stopped }

#[derive(Clone)]
struct Job { id: u64, kind: Kind, name: String, doing: String, part: f32, began: Instant, paused: Option<Instant>, rested: Duration, expected: Duration, /// Le reste compté par le travail lui-même, et quand il l'a dit.
    known: Option<(f32, Instant)>, state: State, result: String, ended: Option<Instant>, stop: Arc<AtomicBool> }
static JOBS: Mutex<Vec<Job>> = Mutex::new(Vec::new());
static NEXT: AtomicU64 = AtomicU64::new(1);

impl Job {
    /// Temps de vrai travail, sans les pauses.
    fn worked(&self) -> Duration {
        let now = self.ended.or(self.paused).unwrap_or_else(Instant::now);
        now.saturating_duration_since(self.began).saturating_sub(self.rested)
    }
}

/// Le reste, d'après l'avancement réel et l'habitude. `None` : plus long que d'habitude, on ne sait pas.
fn remaining(worked: f32, part: f32, expected: f32) -> Option<f32> {
    let habit = (expected - worked).max(0.);
    if part < 0.15 { return (habit > 0.).then_some(habit); }
    let pace = worked * (1. - part) / part;
    Some(part * pace + (1. - part) * habit.max(pace * 0.5))
}
/// Arrondi comme on parle : 10 s, 40 s, 2 min.
fn spoken(s: f32) -> String {
    let s = s.max(5.) as u64;
    if s < 60 { return format!("{} s", s.div_ceil(5) * 5); }
    let half = (s + 15) / 30;
    if half % 2 == 0 { format!("{} min", half / 2) } else { format!("{} min 30", half / 2) }
}

fn durations_file() -> std::path::PathBuf { buadive_core::AppConfig::config_path().with_file_name("durees.json") }
fn habit(kind: Kind) -> Duration {
    let all: HashMap<String, Vec<u32>> = std::fs::read_to_string(durations_file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let mut v = all.get(kind.id()).cloned().unwrap_or_default();
    v.sort_unstable();
    v.get(v.len() / 2).map_or(kind.guess(), |s| Duration::from_secs((*s).clamp(5, 3_600).into()))
}
fn learn(kind: Kind, took: Duration) {
    let path = durations_file();
    let mut all: HashMap<String, Vec<u32>> = std::fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let v = all.entry(kind.id().into()).or_default();
    v.push(took.as_secs() as u32);
    if v.len() > 12 { v.remove(0); }
    if let Ok(text) = serde_json::to_string(&all) && let Err(e) = std::fs::write(&path, text) { tracing::debug!("Durations not saved: {e}"); }
}

/// Tenu par le travail. Le lâcher sans finir le note comme raté : rien ne reste « en cours » pour toujours.
pub struct Ticket { id: u64, stop: Arc<AtomicBool> }

pub fn start(kind: Kind, name: &str) -> Ticket {
    let (id, stop) = (NEXT.fetch_add(1, Ordering::Relaxed), Arc::new(AtomicBool::new(false)));
    let mut all = JOBS.lock();
    all.push(Job { id, kind, name: name.into(), doing: say("je commence", "starting").into(), part: 0., began: Instant::now(), paused: None, rested: Duration::ZERO, expected: habit(kind), known: None, state: State::Running, result: String::new(), ended: None, stop: stop.clone() });
    // Les vieux travaux finis s'oublient.
    while all.len() > 12 { let Some(i) = all.iter().position(|j| j.state != State::Running) else { break }; all.remove(i); }
    scene(&all);
    Ticket { id, stop }
}
fn scene(all: &[Job]) {
    let live = all.iter().filter(|j| j.state == State::Running);
    work::set_jobs(live.clone().count(), live.clone().any(|j| j.paused.is_some()));
}

impl Ticket {
    fn edit(&self, f: impl FnOnce(&mut Job)) { let mut all = JOBS.lock(); if let Some(j) = all.iter_mut().find(|j| j.id == self.id) { f(j); } scene(&all); }
    /// `part` : de 0 à 1, ne recule jamais.
    pub fn doing(&self, what: &str, part: f32) {
        self.edit(|j| { j.doing = what.into(); j.part = j.part.max(part.clamp(0., 0.99)); });
        crate::panel::progress(what, self.left(), Some(self.part()));
    }
    /// Quand le travail connaît vraiment son reste (traits à faire × durée mesurée d'un trait) : `left` en secondes.
    pub fn doing_in(&self, what: &str, part: f32, left: f32) {
        self.edit(|j| { j.doing = what.into(); j.part = j.part.max(part.clamp(0., 0.99)); j.known = Some((left.max(0.), Instant::now())); });
        crate::panel::progress(what, Some(left as u64), Some(self.part()));
    }
    /// Pour un fil à part, qui bouge la souris sans attendre l'agent.
    pub fn hand(&self) -> Hand { Hand { id: self.id, stop: self.stop.clone() } }
    fn part(&self) -> f32 { JOBS.lock().iter().find(|j| j.id == self.id).map_or(0., |j| j.part) }
    pub fn stopped(&self) -> bool { self.stop.load(Ordering::Relaxed) }
    pub fn stop_flag(&self) -> Arc<AtomicBool> { self.stop.clone() }
    pub fn paused(&self) -> bool { paused(self.id) }
    /// Attend la fin d'une pause. `false` : arrêté.
    pub async fn go_on(&self) -> bool {
        while self.paused() && !self.stopped() { tokio::time::sleep(Duration::from_millis(200)).await; }
        !self.stopped()
    }
    pub fn left(&self) -> Option<u64> { JOBS.lock().iter().find(|j| j.id == self.id).and_then(rest_of).map(|s| s as u64) }
    pub fn finish(self, state: State, result: &str) {
        let mut took = None;
        self.edit(|j| { if j.state == State::Running { j.ended = Some(Instant::now()); j.state = state; j.result = result.into(); j.part = 1.; took = Some((j.kind, j.worked())); } });
        if let Some((kind, t)) = took && state == State::Done { learn(kind, t); }
    }
}
fn paused(id: u64) -> bool { JOBS.lock().iter().any(|j| j.id == id && j.paused.is_some()) }
fn rest_of(j: &Job) -> Option<f32> {
    match j.known {
        Some((left, at)) => Some((left - j.paused.unwrap_or_else(Instant::now).saturating_duration_since(at).as_secs_f32()).max(0.)),
        None => remaining(j.worked().as_secs_f32(), j.part, j.expected.as_secs_f32()),
    }
}

/// À consulter entre deux gestes : la main se lève pendant une pause et reprend au même endroit.
#[derive(Clone)]
pub struct Hand { id: u64, stop: Arc<AtomicBool> }
impl Hand {
    pub fn paused(&self) -> bool { paused(self.id) }
    pub fn stopped(&self) -> bool { self.stop.load(Ordering::Relaxed) }
    /// Attend ici tant que la pause dure, `lift` d'abord (relâcher le bouton). `false` : arrêté.
    pub fn go_on(&self, lift: impl FnOnce()) -> bool {
        if self.paused() { lift(); while self.paused() && !self.stopped() { std::thread::sleep(Duration::from_millis(40)); } }
        !self.stopped()
    }
}

/// Un travail en cours, pour l'affichage et pour répondre à une question pendant qu'il tourne.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown { pub id: u64, pub label: String, pub doing: String, /// De 0 à 1.
    pub part: f32, pub left_secs: Option<u64>, pub paused: bool, pub front: bool }
pub fn running() -> Vec<Shown> {
    JOBS.lock().iter().filter(|j| j.state == State::Running).map(|j| Shown { id: j.id, label: j.name.clone(), doing: j.doing.clone(), part: j.part, left_secs: rest_of(j).map(|s| s as u64), paused: j.paused.is_some(), front: j.kind.front() }).collect()
}
/// Suspend ou relance ce qui tient la souris, sans rien dire. Rend le nombre de travaux touchés.
pub fn hold_front(on: bool) -> usize {
    let mut all = JOBS.lock();
    let mut n = 0;
    for j in all.iter_mut().filter(|j| j.state == State::Running && j.kind.front()) {
        match (on, j.paused) { (true, None) => { j.paused = Some(Instant::now()); n += 1; } (false, Some(_)) => { resume(j); n += 1; } _ => {} }
    }
    scene(&all);
    n
}
fn resume(j: &mut Job) {
    let Some(at) = j.paused.take() else { return };
    j.rested += at.elapsed();
    if let Some((_, said)) = &mut j.known { *said += at.elapsed(); }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        let state = if self.stopped() { State::Stopped } else { State::Failed };
        self.edit(|j| if j.state == State::Running { j.state = state; j.ended = Some(Instant::now()); if j.result.is_empty() { j.result = if state == State::Stopped { say("arrêté", "stopped") } else { say("interrompu", "interrupted") }.into(); } });
    }
}

/// Le travail désigné : par son nom, sinon le dernier lancé.
fn pick(all: &mut [Job], said: Option<&str>) -> Option<usize> {
    let kind = said.and_then(|s| match s { "point" | "bilan" | "briefing" | "dossier" | "recherche" | "research" | "search" => Some(Kind::Point), "dessin" | "drawing" => Some(Kind::Draw), _ => None });
    let live = |j: &Job| j.state == State::Running;
    all.iter().rposition(|j| live(j) && kind == Some(j.kind)).or_else(|| all.iter().rposition(live))
}
pub fn stop(said: Option<&str>) -> Option<String> {
    let mut all = JOBS.lock();
    let i = pick(&mut all, said)?;
    all[i].stop.store(true, Ordering::Relaxed);
    all[i].paused = None;
    let name = all[i].name.clone();
    scene(&all);
    Some(format!("{} : {name}.", say("OK, j'arrête", "OK, stopping")))
}
/// Un travail en pause : les suivants attendent.
pub fn resting() -> bool { JOBS.lock().iter().any(|j| j.state == State::Running && j.paused.is_some()) }
/// Échap ou « stop » : tout s'arrête.
pub fn stop_all() -> usize { let all = JOBS.lock(); all.iter().filter(|j| j.state == State::Running).map(|j| j.stop.store(true, Ordering::Relaxed)).count() }
pub fn pause(said: Option<&str>, on: bool) -> Option<String> {
    let mut all = JOBS.lock();
    let i = if on { pick(&mut all, said)? } else { all.iter().rposition(|j| j.state == State::Running && j.paused.is_some())? };
    let j = &mut all[i];
    match (on, j.paused) {
        (true, None) => j.paused = Some(Instant::now()),
        (false, Some(_)) => resume(j),
        _ => {}
    }
    let name = j.name.clone();
    scene(&all);
    Some(if on { format!("{} : {name}. {}", say("En pause", "Paused"), say("Dis « reprends » pour continuer.", "Say \"resume\" to go on.")) } else { format!("{} : {name}.", say("Je reprends", "Resuming")) })
}

fn left_of(j: &Job) -> String {
    if j.paused.is_some() { return say("en pause", "paused").into(); }
    match rest_of(j) {
        Some(s) => format!("{} {}", say("encore environ", "about"), spoken(s)) + say("", " left"),
        None => say("plus long que d'habitude, je ne sais pas combien de temps il reste", "longer than usual, I can't tell how long is left").into(),
    }
}
/// « Il reste combien de temps ? »
pub fn time_left() -> Option<String> {
    let all = JOBS.lock();
    let lines: Vec<String> = all.iter().filter(|j| j.state == State::Running).map(|j| format!("{} : {}.", j.name, left_of(j))).collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// « Tu fais quoi ? » : la vérité, tout de suite.
pub fn status(live: &LiveStatus, own_goal: Option<&str>) -> String {
    let mut out: Vec<String> = Vec::new();
    if live.running && live.goal.as_str() != own_goal.unwrap_or("\0") {
        let now = match (&live.tool_caption, live.activity) {
            (Some((_, at, what)), Activity::Acting | Activity::Watching | Activity::Reading) => {
                let since = at.elapsed().as_secs();
                format!("{}{}", what, if since >= 5 { format!(" ({} {since} s)", say("depuis", "for")) } else { String::new() })
            }
            (_, Activity::Verifying) => say("je vérifie le résultat", "checking the result").into(),
            (_, Activity::StartingCli) => say("je démarre l'IA", "starting the AI").into(),
            _ => say("je réfléchis à la suite", "thinking about the next step").into(),
        };
        let goal: String = live.goal.chars().take(70).collect();
        let goal = if live.goal.chars().count() > 70 { format!("{}…", goal.rsplit_once(' ').map_or(goal.as_str(), |g| g.0)) } else { goal };
        out.push(format!("{} : {now}.\n{} : « {goal} »", say("Là", "Now"), say("Ta demande", "Your request")));
    }
    let all = JOBS.lock();
    for j in all.iter().filter(|j| j.state == State::Running) { out.push(format!("{} : {}, {}, {}.", if j.kind.front() { say("Là", "Now") } else { say("En fond", "In the background") }, j.name, j.doing, left_of(j))); }
    if out.is_empty() {
        let last = all.iter().rev().find(|j| j.ended.is_some_and(|e| e.elapsed() < Duration::from_secs(1_800)));
        let cost = cost_line().map(|c| format!("\n{c}.")).unwrap_or_default();
        let text: String = match last {
            Some(j) => format!("{} {} : {}", say("Rien en ce moment. Dernier travail,", "Nothing right now. Last job,"), j.name, j.result),
            None => say("Rien en ce moment, je t'écoute.", "Nothing right now, I'm listening.").into(),
        };
        return text + &cost;
    }
    drop(all);
    work::talked();
    out.join("\n")
}

/// Coût des dernières demandes. Les jetons relus du cache coûtent dix fois moins : ils sont dits à part.
static COST: Mutex<Option<(String, buadive_core::usage::DayUsage)>> = Mutex::new(None);
pub fn spent(goal: &str, cost: buadive_core::usage::DayUsage) { *COST.lock() = Some((goal.chars().take(60).collect(), cost)); }
fn thousands(n: u64) -> String { if n < 1_000 { n.to_string() } else { format!("{:.1} k", n as f64 / 1_000.).replace('.', if buadive_core::persona::english() { "." } else { "," }) } }
/// « 2,1 k jetons, plus 30,4 k relus du cache »
pub fn cost_line() -> Option<String> {
    let c = COST.lock().as_ref().map(|c| c.1).filter(|c| c.total() > 0)?;
    Some(format!("{} : {} {}{}", say("Dernière demande", "Last request"), thousands(c.input + c.cache_write + c.output), say("jetons", "tokens"),
        if c.cache_read > 0 { format!(", {} {} {}", say("plus", "plus"), thousands(c.cache_read), say("relus du cache", "read from cache")) } else { String::new() }))
}

/// Ce que fait un outil, dit simplement. Jamais le texte tapé ni une adresse complète.
pub fn doing(tool: &str, args: &serde_json::Value) -> String {
    if buadive_core::persona::english() { return crate::executor::action_caption(tool, args); }
    let short = |s: &str| { let s = s.trim(); if s.chars().count() > 30 { format!("{}…", s.chars().take(29).collect::<String>().trim_end()) } else { s.to_string() } };
    let arg = |k: &str| short(args[k].as_str().unwrap_or(""));
    let site = || args["url"].as_str().unwrap_or("").split_once("://").map_or("", |(_, r)| r).split(['/', '?', '#']).next().unwrap_or("").rsplit('@').next().unwrap_or("").trim_start_matches("www.").to_string();
    let with = |verb: &str, what: String, alone: &str| if what.is_empty() { alone.to_string() } else { format!("{verb} {what}") };
    match tool {
        "open_app" => with(say("j'ouvre", "opening"), arg("app"), say("j'ouvre une appli", "opening an app")),
        "open_url" => with(say("j'ouvre", "opening"), site(), say("j'ouvre une page", "opening a page")),
        "switch_tab" | "focus_window" => with(say("je vais sur", "going to"), arg("target"), say("je change de fenêtre", "switching windows")),
        "window_control" => say("je range les fenêtres", "arranging the windows").into(),
        "open_path" | "list_files" | "read_file" | "clipboard_copy_files" => say("je regarde les fichiers", "looking at the files").into(),
        "list_apps" | "list_windows" | "inspect" | "screenshot" | "snippet" => say("je regarde l'écran", "looking at the screen").into(),
        "click" | "select" | "toggle" | "expand" => with(say("je clique sur", "clicking"), arg("name"), say("je clique", "clicking")),
        "type_text" | "clipboard_write" => say("j'écris", "typing").into(),
        "hotkey" | "press" | "press_key" | "keypress" | "key" | "hold_key" => say("j'utilise un raccourci", "using a shortcut").into(),
        "scroll" => say("je fais défiler", "scrolling").into(),
        "drag" | "drag_drop" | "relative_move" => say("je déplace", "moving things").into(),
        "draw_svg" | "draw_strokes" => say("je dessine", "drawing").into(),
        "fast_game" => say("je joue", "playing").into(),
        "annotate_screen" | "highlight" => say("je te montre à l'écran", "showing you on screen").into(),
        "wait" | "watch_dom" => say("j'attends que l'écran change", "waiting for the screen to change").into(),
        "parallel" => say("j'agis dans plusieurs fenêtres", "working in several windows").into(),
        "split_board" | "board_control" => say("je m'occupe du tableau", "working on the board").into(),
        "briefing" => say("je prépare le point", "preparing the briefing").into(),
        "ask_ai" => say("je parle à l'autre IA", "talking to the other AI").into(),
        "reply_for_me" => say("je réponds à ta place", "answering in your place").into(),
        "style" => say("je change d'allure", "changing my look").into(),
        "off_limits" => say("je retiens cet interdit", "saving that limit").into(),
        "site_rule" => say("je retiens ce réglage", "saving that setting").into(),
        "look_up" => say("je cherche dans l'aide", "looking in the help pages").into(),
        "memory_save" | "memory_search" | "memory_read" => say("je consulte mes notes", "checking my notes").into(),
        _ => say("j'avance", "making progress").into(),
    }
}

// ----- Points d'accroche pour l'affichage (branche apparence) : tout message de fond passe par ici. -----

/// Un message venu d'un travail en fond. Texte entier, `==mot==` pour surligner.
pub fn tell(text: &str) {
    crate::panel::reply(text);
}

#[cfg(test)]
mod tests {
    use super::*;
    static ONE: Mutex<()> = Mutex::new(());

    #[test]
    fn the_estimate_follows_the_real_pace() {
        assert_eq!(remaining(10., 0., 100.), Some(90.));
        assert_eq!(remaining(130., 0.05, 100.), None, "en retard et sans avancement connu : ne pas inventer");
        let half = remaining(60., 0.5, 100.).unwrap();
        assert!((45. ..65.).contains(&half), "{half}");
        assert!(remaining(200., 0.9, 100.).unwrap() < 30.);
        assert_eq!((spoken(12.), spoken(61.), spoken(95.)), ("15 s".into(), "1 min".into(), "1 min 30".into()));
    }

    #[test]
    fn a_job_is_listed_paused_stopped_and_never_left_running() {
        let _one = ONE.lock();
        JOBS.lock().clear();
        let live = LiveStatus::default();
        assert!(status(&live, None).starts_with("Rien en ce moment"));
        let t = start(Kind::Point, "point sur les robots");
        t.doing("je lis 9 pages", 0.4);
        let s = status(&live, None);
        assert!(s.contains("point sur les robots") && s.contains("je lis 9 pages") && s.contains("encore environ"), "{s}");
        assert!(pause(Some("point"), true).unwrap().contains("reprends") && t.paused());
        assert!(time_left().unwrap().contains("en pause"));
        assert!(pause(None, false).is_some() && !t.paused());
        assert!(stop(None).unwrap().contains("robots") && t.stopped());
        drop(t);
        assert!(time_left().is_none());
        assert!(status(&live, None).contains("arrêté"));
        assert!(stop(None).is_none());
    }

    /// Un faux dessin de 40 traits, dans son fil, mis en pause puis relancé : aucun trait perdu ni refait.
    #[test]
    fn a_drawing_pauses_and_goes_on_where_it_was() {
        let _one = ONE.lock();
        JOBS.lock().clear();
        let t = start(Kind::Draw, "dessin");
        let (hand, made) = (t.hand(), Arc::new(AtomicU64::new(0)));
        let count = made.clone();
        let thread = std::thread::spawn(move || { for _ in 0..40 { if !hand.go_on(|| {}) { return false; } count.fetch_add(1, Ordering::Relaxed); std::thread::sleep(Duration::from_millis(3)); } true });
        std::thread::sleep(Duration::from_millis(25));
        t.doing_in(say("je dessine", "drawing"), 0.2, 30.);
        assert_eq!(hold_front(true), 1);
        std::thread::sleep(Duration::from_millis(20));
        let at = made.load(Ordering::Relaxed);
        std::thread::sleep(Duration::from_millis(80));
        assert_eq!(made.load(Ordering::Relaxed), at, "la souris ne bouge plus");
        let s = &running()[0];
        assert!(s.front && s.paused && s.left_secs.is_some_and(|l| (28..=30).contains(&l)));
        assert_eq!((hold_front(false), hold_front(false)), (1, 0));
        assert!(thread.join().unwrap() && made.load(Ordering::Relaxed) == 40);
        t.finish(State::Stopped, "");
    }

    #[test]
    fn the_foreground_task_is_described_from_its_real_state() {
        let _one = ONE.lock();
        JOBS.lock().clear();
        let mut live = LiveStatus { running: true, activity: Activity::Acting, goal: "Ouvre la calculatrice".into(), ..Default::default() };
        live.tool_caption = Some((Activity::Acting, Instant::now(), doing("open_app", &serde_json::json!({"app": "Calculatrice"}))));
        let s = status(&live, None);
        assert!(s.contains("j'ouvre Calculatrice") && s.contains("Ouvre la calculatrice"), "{s}");
        assert_eq!(doing("type_text", &serde_json::json!({"text": "secret"})), say("j'écris", "typing"));
        assert_eq!(doing("open_url", &serde_json::json!({"url": "https://a:b@www.exemple.fr/x?t=1"})), "j'ouvre exemple.fr");
    }
}
