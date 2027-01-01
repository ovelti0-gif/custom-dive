//! « Entraîne-toi » : seulement quand il le demande, avec une durée et un budget annoncés avant de commencer.
//! Exercices sans danger, jamais de message, d'achat ni de partie contre quelqu'un. Échap arrête tout.
use buadive_core::sayf;
use buadive_core::persona::say;
use anyhow::{bail, ensure, Result};
use buadive_core::cards;
use buadive_core::french::fold;
use buadive_uia::UiSnapshot;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// Un texte dans une note neuve, relu lettre par lettre, puis effacé.
    Note,
    /// Un petit dessin sur une toile neuve.
    Draw,
    /// Le test de réflexes de Human Benchmark.
    Reaction,
    /// Une demande faite par le modèle dans une appli. `reset` : la touche qui referme ce qui s'est ouvert.
    Ask { app: String, goal: String, reset: Option<&'static str> },
}
#[derive(Debug, Clone, PartialEq)]
pub struct Exercise { pub name: String, pub kind: Kind, /// Combien de fois au plus dans une séance.
    pub times: usize }

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits { pub time: Duration, pub tokens: u64 }

pub const MINUTES: u32 = 5;
const PER_MINUTE: u64 = 30_000;
impl Limits {
    pub fn new(minutes: Option<u32>) -> Self {
        let m = minutes.unwrap_or(MINUTES).clamp(1, 30);
        Self { time: Duration::from_secs(m as u64 * 60), tokens: (m as u64 * PER_MINUTE).clamp(60_000, 400_000) }
    }
    pub fn announce(&self, plan: &[Exercise]) -> String {
        let names: Vec<&str> = plan.iter().map(|e| e.name.as_str()).collect();
        sayf!("Je m'entraîne {} min, {} k jetons au plus : {}. Je prends la souris dans 5 s. Échap pour arrêter.", "Training for {} min, {} k tokens at most: {}. I take the mouse in 5 s. Esc to stop.", self.time.as_secs() / 60, self.tokens / 1000, names.join(", "))
    }
}

/// Applis où l'on parle à des gens, où l'on paie, ou où l'on joue contre quelqu'un.
const NEVER: &[&str] = &["discord", "whatsapp", "messenger", "telegram", "signal", "slack", "teams", "skype", "zoom", "instagram", "snapchat", "facebook", "linkedin", "twitter", "tiktok", "gmail", "mail", "outlook", "thunderbird", "banque", "bank", "paypal", "revolut", "amazon", "shopify", "vinted", "leboncoin", "ebay",
    "steam", "epic", "battle", "riot", "valorant", "league", "fortnite", "roblox", "minecraft", "counter", "cs2", "rhythm", "chess", "lichess", "jeu", "game", "wallet", "binance", "coinbase", "explorateur", "explorer", "corbeille", "registre", "regedit", "terminal", "powershell", "cmd", "invite de commandes"];

/// Le programme de la séance, ou pourquoi il n'y en a pas.
pub fn plan(on: Option<&str>) -> Result<Vec<Exercise>, String> {
    let ask = |name: &str, app: &str, goal: &str, reset| Exercise { name: name.into(), kind: Kind::Ask { app: app.into(), goal: goal.into(), reset }, times: 4 };
    let note = Exercise { name: say("Bloc-notes", "Notepad").into(), kind: Kind::Note, times: 2 };
    let draw = Exercise { name: "Paint".into(), kind: Kind::Draw, times: 1 };
    let react = Exercise { name: say("réflexes", "reflexes").into(), kind: Kind::Reaction, times: 2 };
    let calc = [ask(say("calculatrice scientifique", "scientific calculator"), say("Calculatrice", "Calculator"), say("Passe la calculatrice en mode scientifique", "Switch the calculator to scientific mode"), None), ask(say("calculatrice standard", "standard calculator"), say("Calculatrice", "Calculator"), say("Remets la calculatrice en mode standard", "Switch the calculator back to standard mode"), None)];
    let props = ask(say("menu de Paint", "Paint menu"), "Paint", say("Ouvre les propriétés de l'image dans Paint", "Open the image properties in Paint"), Some("escape"));
    let Some(on) = on else { return Ok([vec![note, calc[0].clone(), calc[1].clone(), react, draw, props]].concat()) };
    let f = fold(on);
    if NEVER.iter().any(|n| f.contains(n)) { return Err(sayf!("Je ne m'entraîne pas sur {on} : jamais dans les messages, les achats, les jeux ou tes fichiers. Je peux sur Paint, le Bloc-notes, la calculatrice ou un logiciel comme Blender.", "I don't train on {on}: never in messages, shopping, games or your files. I can on Paint, Notepad, the calculator or a program like Blender.")); }
    Ok(match f.as_str() {
        "paint" => vec![Exercise { times: 2, ..draw }, props],
        "bloc notes" | "bloc-notes" | "notepad" | "la saisie" | "saisie" => vec![Exercise { times: 5, ..note }],
        "calculatrice" | "calculette" | "calculator" => calc.to_vec(),
        "human benchmark" | "reflexes" | "tes reflexes" => vec![Exercise { times: 5, ..react }],
        _ => vec![ask(&sayf!("menus de {on}", "{on} menus"), on, &sayf!("Découvre les menus de {on}", "Explore the menus of {on}"), Some("escape"))].into_iter().map(|e| Exercise { times: 2, ..e }).collect(),
    })
}

// ------------------------------------------------------------- garde-fou pendant une séance

/// L'appli où Sky s'entraîne en ce moment. Tant qu'elle est là, tout le reste est refusé par le programme lui-même.
static ONLY: Mutex<Option<String>> = Mutex::new(None);
pub struct Fence(());
impl Fence { pub fn around(app: &str) -> Self { *ONLY.lock() = Some(fold(app)); Self(()) } }
impl Drop for Fence { fn drop(&mut self) { *ONLY.lock() = None; } }

pub fn fenced() -> bool { ONLY.lock().is_some() }

/// Refuse tout geste qui sort de l'exercice.
pub fn check(tool: &str, args: &Value, snap: Option<&UiSnapshot>) -> Result<()> {
    let only = ONLY.lock().clone();
    only.map_or(Ok(()), |only| inside(&only, tool, args, snap))
}

/// La règle elle-même : ce geste reste-t-il dans l'exercice ?
fn inside(only: &str, tool: &str, args: &Value, snap: Option<&UiSnapshot>) -> Result<()> {
    let same = |name: &str| { let n = fold(name); !n.is_empty() && (n.contains(only) || only.contains(&n)) };
    match tool {
        "done" | "inspect" | "screenshot" | "snippet" | "wait" | "watch_dom" | "scroll" | "look_up" | "memory_save" | "memory_search" | "memory_read" | "list_windows" => Ok(()),
        "open_app" => { ensure!(same(args["app"].as_str().unwrap_or("")), "Training: only the app of this exercise may be opened"); Ok(()) }
        "click" | "toggle" | "select" | "expand" => {
            let s = snap.ok_or_else(|| anyhow::anyhow!("Training: look at the controls first"))?;
            let here = crate::learn::app_in(s).unwrap_or_default();
            ensure!(same(&here) || same(&s.window.title), "Training: this window is not part of the exercise");
            let Some(n) = s.find_node(args["id"].as_str(), args["name"].as_str()) else { bail!("Training: click a named control only") };
            ensure!(!cards::sensitive_label(&n.name), "Training: this kind of button is never pressed");
            Ok(())
        }
        "hotkey" => { ensure!(cards::keep_step("", "hotkey", "", "", &crate::executor::extract_hotkey_string(args)).is_some(), "Training: this shortcut is not allowed"); Ok(()) }
        _ => bail!("Training: {tool} is not allowed. Only look, open menus and close them."),
    }
}

/// Ce que le modèle lit en plus pendant une séance.
pub fn note() -> &'static str {
    if !fenced() { return ""; }
    "[TRAINING EXERCISE the user asked for]: stay in this app. Only look, open menus and panels, and close them. Create, change, save, send, buy and delete nothing. If the goal is to discover menus: open 3 or 4 main menus one after the other, read them, then memory_save kind \"app\" with the useful shortcuts and places, then done.\n"
}

// ------------------------------------------------------------- scores

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Score { pub jour: String, pub exercice: String, pub ms: u64, /// 0 à 100.
    pub note: u32, pub reussi: bool, #[serde(default)] pub sans_modele: bool }

fn file() -> PathBuf { buadive_core::AppConfig::config_path().with_file_name("entrainement.json") }
pub fn scores() -> Vec<Score> { std::fs::read_to_string(file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default() }
fn keep(new: &[Score]) {
    let mut all = scores();
    all.extend_from_slice(new);
    let cut = all.len().saturating_sub(400);
    if let Ok(t) = serde_json::to_string_pretty(&all[cut..]) && let Err(e) = buadive_core::daily::routines::write(&file(), &t) { tracing::warn!("Training scores not saved: {e}"); }
}

fn s(ms: u64) -> String { let t = format!("{:.1} s", ms as f64 / 1000.); if buadive_core::persona::english() { t } else { t.replace('.', ",") } }

/// « Montre tes scores » : le premier essai, le meilleur et le dernier de chaque exercice.
pub fn table(all: &[Score]) -> String {
    if all.is_empty() { return say("Pas encore de scores. Dis « entraîne-toi » pour commencer.", "No scores yet. Say \"train yourself\" to start.").into(); }
    let mut names: Vec<&str> = Vec::new();
    for x in all { if !names.contains(&x.exercice.as_str()) { names.push(&x.exercice); } }
    names.iter().map(|n| {
        let mine: Vec<&Score> = all.iter().filter(|x| x.exercice == *n).collect();
        let good: Vec<&&Score> = mine.iter().filter(|x| x.reussi).collect();
        let (Some(first), Some(last)) = (good.first(), good.last()) else { return sayf!("{n} : {} essais, pas encore réussi", "{n}: {} tries, not passed yet", mine.len()) };
        let best = good.iter().map(|x| x.ms).min().unwrap_or(0);
        sayf!("{n} : {}/{} réussis, {} au début, {} au dernier, record {}{}", "{n}: {}/{} passed, {} at first, {} last time, best {}{}", good.len(), mine.len(), s(first.ms), s(last.ms), s(best), if last.sans_modele { say(", devenu un réflexe", ", now a reflex") } else { "" })
    }).collect::<Vec<_>>().join("\n")
}

// ------------------------------------------------------------- la séance

pub struct Result1 { pub ms: u64, pub note: u32, pub ok: bool, pub local: bool }

/// Le vrai PC, ou une salle simulée pour les essais.
pub trait Gym {
    fn go(&mut self, ex: &Exercise, left: Limits) -> impl Future<Output = Result<Result1>> + Send;
    fn tokens(&self) -> u64;
    fn elapsed(&self) -> Duration;
    fn stopped(&self) -> bool;
    fn show(&mut self, line: &str);
}

pub struct Session { pub scores: Vec<Score>, pub tokens: u64, pub why: &'static str }

pub async fn session(gym: &mut impl Gym, plan: &[Exercise], limits: Limits) -> Session {
    let start = gym.tokens();
    let mut out: Vec<Score> = Vec::new();
    let mut fails = vec![0usize; plan.len()];
    let mut dearest = 0u64;
    let total: usize = plan.iter().map(|e| e.times).sum();
    let mut why = say("programme terminé", "all exercises done");
    'all: for turn in 0..plan.iter().map(|e| e.times).max().unwrap_or(0) {
        for (i, ex) in plan.iter().enumerate() {
            // Deux échecs de suite : insister ne sert à rien.
            if turn >= ex.times || fails[i] >= 2 { continue; }
            if gym.stopped() { why = say("arrêté", "stopped"); break 'all; }
            let (spent, passed) = (gym.tokens().saturating_sub(start), gym.elapsed());
            let model = matches!(ex.kind, Kind::Ask { .. });
            if passed + Duration::from_secs(8) >= limits.time { why = say("temps écoulé", "time is up"); break 'all; }
            // Le prochain essai avec le modèle doit tenir dans le budget.
            if model && spent + dearest >= limits.tokens { why = say("budget atteint", "budget reached"); continue; }
            gym.show(&sayf!("Entraînement {}/{total} · {} · reste {} min", "Training {}/{total} · {} · {} min left", out.len() + 1, ex.name, (limits.time - passed).as_secs().div_ceil(60)));
            let left = Limits { time: limits.time - passed, tokens: limits.tokens - spent.min(limits.tokens) };
            let r = gym.go(ex, left).await.unwrap_or_else(|e| { tracing::info!("Training {}: {e:#}", ex.name); Result1 { ms: 0, note: 0, ok: false, local: false } });
            if gym.stopped() { why = say("arrêté", "stopped"); break 'all; }
            if model { dearest = dearest.max(gym.tokens().saturating_sub(start + spent)); }
            fails[i] = if r.ok { 0 } else { fails[i] + 1 };
            gym.show(&format!("{} · {}", ex.name, if r.ok { format!("{} %, {}{}", r.note, s(r.ms), if r.local { say(", sans modèle", ", without the model") } else { "" }) } else { say("raté", "failed").into() }));
            out.push(Score { jour: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(), exercice: ex.name.clone(), ms: r.ms, note: r.note, reussi: r.ok, sans_modele: r.local });
        }
    }
    Session { scores: out, tokens: gym.tokens().saturating_sub(start), why }
}

impl Session {
    pub fn summary(&self) -> String {
        if self.scores.is_empty() { return sayf!("Entraînement {}, aucun exercice fini.", "Training: {}, no exercise finished.", self.why); }
        sayf!("Entraînement {}. {} essais, {} k jetons.\n{}", "Training: {}. {} tries, {} k tokens.\n{}", self.why, self.scores.len(), self.tokens.div_ceil(1000), table(&self.scores))
    }
}

// ------------------------------------------------------------- sur le vrai PC

pub struct Pc { pub harness: crate::harness::AgentHarness, pub cfg: buadive_core::AppConfig, pub start: std::time::Instant, pub epoch: u64, pub heard: std::sync::Arc<std::sync::atomic::AtomicBool>, pub mine: std::sync::Arc<Mutex<String>> }

const TEXT: &str = "Entraînement : à, é, è, ç, œ, 1 234,50 €.\nDeuxième ligne, sans une seule lettre répétée.";
const SVG: &str = "<svg viewBox='0 0 1600 900'><defs><linearGradient id='c' x1='0' y1='0' x2='0' y2='1'><stop offset='0' stop-color='#24406e'/><stop offset='1' stop-color='#f3b98a'/></linearGradient><radialGradient id='s'><stop offset='0' stop-color='#fff4c4'/><stop offset='1' stop-color='#f3a24a'/></radialGradient></defs><rect width='1600' height='900' fill='url(#c)'/><circle cx='1120' cy='470' r='120' fill='url(#s)'/><path d='M0 640C240 470 420 500 640 620S1120 700 1600 520V900H0Z' fill='#3d4f73'/><path d='M0 760C320 640 700 700 980 780S1420 800 1600 720V900H0Z' fill='#22304f'/></svg>";

impl Pc {
    fn hub(&self) -> buadive_core::SteeringHub { self.harness.hub.clone() }
    /// Ouvre une fenêtre neuve de cette appli et la rend, au premier plan.
    async fn fresh(&self, app: &str, process: &str) -> Result<UiSnapshot> {
        let exec = &self.harness.executor;
        let before: Vec<isize> = exec.uia.list_windows().await?.into_iter().map(|w| w.hwnd).collect();
        exec.apps.launch_app(app, None)?;
        for _ in 0..50 {
            tokio::time::sleep(Duration::from_millis(150)).await;
            ensure!(!self.stopped(), "Cancelled by user");
            let all = exec.uia.list_windows().await?;
            let w = all.iter().find(|w| fold(&w.process_name).starts_with(process) && !before.contains(&w.hwnd)).or_else(|| all.iter().find(|w| process == "notepad" && fold(&w.process_name).starts_with(process)));
            if let Some(w) = w {
                tokio::time::sleep(Duration::from_millis(500)).await;
                buadive_cursor::focus_window_by_hwnd(w.hwnd)?;
                tokio::time::sleep(Duration::from_millis(200)).await;
                return exec.uia.snapshot_window(w.hwnd, 160).await;
            }
        }
        bail!("{app} did not open")
    }

    async fn note(&self) -> Result<Result1> {
        let exec = &self.harness.executor;
        let mut snap = self.fresh("notepad", "notepad").await?;
        // Le Bloc-notes de Windows 11 rouvre les notes d'avant : seulement dans une note vide.
        let empty = |t: Option<String>| t.is_some_and(|t| t.trim().is_empty());
        if !empty(exec.uia.read_field(None).await?.text) {
            buadive_cursor::send_hotkey("ctrl+n")?;
            tokio::time::sleep(Duration::from_millis(700)).await;
            snap = exec.uia.snapshot_foreground(60).await?;
            ensure!(fold(&snap.window.process_name).starts_with("notepad") && empty(exec.uia.read_field(None).await?.text), "no empty note to train in");
        }
        let t = std::time::Instant::now();
        let w = crate::write::write(&exec.uia, snap.window.hwnd, &snap.window.process_name, TEXT, Some(self.hub())).await?;
        let ms = t.elapsed().as_millis() as u64;
        let front = buadive_cursor::foreground_window_rect().map(|r| r.0);
        // N'effacer que ce qui vient d'être écrit.
        let now = exec.uia.read_field(None).await?.text.unwrap_or_default().replace("\r\n", "\n").replace('\r', "\n");
        if front == Some(snap.window.hwnd) && now.trim_end() == TEXT { buadive_cursor::send_hotkey("ctrl+a")?; buadive_cursor::send_hotkey("delete")?; }
        let ok = w.sure == crate::write::Sure::Yes;
        Ok(Result1 { ms, note: if ok { 100 } else { 0 }, ok, local: true })
    }

    async fn draw(&self) -> Result<Result1> {
        let exec = &self.harness.executor;
        let snap = self.fresh("mspaint", "mspaint").await?;
        exec.drawing.lock().begin();
        let t = std::time::Instant::now();
        // draw_svg refuse de toucher à une toile qui n'est pas vide.
        let done = exec.execute_observed("draw_svg", &json!({ "mode": "new", "name": "Entrainement", "svg": SVG }), Some(&snap), &self.cfg, false, Some(self.hub())).await?;
        let faithful = done.output.split(" % faithful").next().and_then(|s| s.rsplit(' ').next()).and_then(|n| n.parse::<u32>().ok());
        Ok(Result1 { ms: t.elapsed().as_millis() as u64, note: faithful.unwrap_or(0), ok: faithful.is_some_and(|f| f >= 90), local: true })
    }

    async fn reaction(&self) -> Result<Result1> {
        let exec = &self.harness.executor;
        exec.execute_observed("open_url", &json!({ "url": "https://humanbenchmark.com/tests/reactiontime" }), None, &self.cfg, true, Some(self.hub())).await?;
        let mut snap = None;
        for _ in 0..40 {
            tokio::time::sleep(Duration::from_millis(250)).await;
            ensure!(!self.stopped(), "Cancelled by user");
            if let Ok(s) = exec.uia.snapshot_foreground(80).await && fold(&s.window.title).contains("human benchmark") { snap = Some(s); break; }
        }
        let snap = snap.ok_or_else(|| anyhow::anyhow!("the page did not open"))?;
        tokio::time::sleep(Duration::from_millis(900)).await;
        exec.execute_observed("fast_game", &json!({ "mode": "reaction", "rounds": 5 }), Some(&snap), &self.cfg, false, Some(self.hub())).await?;
        // Le score est celui que le site affiche, pas une estimation de Sky.
        let mut ms = None;
        for _ in 0..12 {
            tokio::time::sleep(Duration::from_millis(250)).await;
            if let Ok(s) = exec.uia.snapshot_foreground(160).await { ms = page_score(&s); }
            if ms.is_some() { break; }
        }
        let ms = ms.ok_or_else(|| anyhow::anyhow!("the page shows no score"))?;
        Ok(Result1 { ms, note: 100u64.saturating_sub(ms / 4) as u32, ok: true, local: true })
    }

    /// Une demande passe par le même chemin que la voix, à l'intérieur de la clôture.
    async fn ask(&self, app: &str, goal: &str, reset: Option<&str>, left: Limits) -> Result<Result1> {
        let exec = &self.harness.executor;
        let hub = self.hub();
        exec.apps.launch_app(app, None)?;
        tokio::time::sleep(Duration::from_millis(1_500)).await;
        ensure!(!self.stopped(), "Cancelled by user");
        let _fence = Fence::around(app);
        let (t, tokens) = (std::time::Instant::now(), self.tokens());
        *self.mine.lock() = goal.into();
        hub.send(buadive_core::SteerEvent::text_final(goal, goal.split_whitespace().count()));
        let mut begun = false;
        loop {
            tokio::time::sleep(Duration::from_millis(60)).await;
            let live = self.harness.status();
            if live.running { begun = true; }
            if begun && !live.running { break; }
            if self.stopped() { bail!("Cancelled by user"); }
            ensure!(begun || t.elapsed() < Duration::from_secs(8), "the request did not start");
            if t.elapsed() > left.time.min(Duration::from_secs(120)) || self.tokens().saturating_sub(tokens) > left.tokens {
                // Fin du temps ou du budget : l'exercice s'arrête, ce n'est pas l'utilisateur qui l'a demandé.
                hub.cancel_run(false);
                for _ in 0..60 { if !self.harness.status().running { break; } tokio::time::sleep(Duration::from_millis(50)).await; }
                bail!("time or budget reached");
            }
        }
        let live = self.harness.status();
        let ok = live.status_text.starts_with("Done (");
        let ms = t.elapsed().as_millis() as u64;
        if let Some(k) = reset && exec.uia.foreground_window_info().await.is_ok_and(|w| cards::app_of(&w.process_name, &w.title, None).is_some_and(|a| fold(&a).contains(&fold(app)) || fold(app).contains(&fold(&a)))) { buadive_cursor::send_hotkey(k)?; }
        Ok(Result1 { ms, note: if ok { 100 } else { 0 }, ok, local: ok && self.tokens() == tokens })
    }
}

/// « 23 ms » affiché seul par la page à la fin du test.
fn page_score(s: &UiSnapshot) -> Option<u64> {
    if !fold(&s.window.title).contains("human benchmark") { return None; }
    s.nodes.iter().filter_map(|n| n.name.trim().strip_suffix("ms")?.trim().parse::<u64>().ok()).find(|ms| (1..2_000).contains(ms))
}

impl Gym for Pc {
    async fn go(&mut self, ex: &Exercise, left: Limits) -> Result<Result1> {
        match &ex.kind {
            Kind::Note => self.note().await,
            Kind::Draw => self.draw().await,
            Kind::Reaction => self.reaction().await,
            Kind::Ask { app, goal, reset } => self.ask(app, goal, *reset, left).await,
        }
    }
    fn tokens(&self) -> u64 { buadive_core::usage::today_usage().total() }
    fn elapsed(&self) -> Duration { self.start.elapsed() }
    fn stopped(&self) -> bool {
        self.harness.hub.cancel_epoch() != self.epoch || self.heard.load(std::sync::atomic::Ordering::SeqCst) || buadive_cursor::escape_pressed()
    }
    fn show(&mut self, line: &str) { buadive_cursor::show_caption(line, Duration::from_secs(20)); }
}

/// Toute la séance, de l'annonce au résumé.
pub async fn start(harness: crate::harness::AgentHarness, cfg: buadive_core::AppConfig, minutes: Option<u32>, on: Option<String>) -> String {
    static BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    use std::sync::atomic::Ordering::SeqCst;
    let plan = match plan(on.as_deref()) { Ok(p) => p, Err(no) => return no };
    if cfg.pointer_independent_mode { return say("Je ne peux pas m'entraîner quand la souris m'est interdite dans les réglages.", "I can't train while the settings keep me off the mouse.").into(); }
    if BUSY.swap(true, SeqCst) { return say("Je m'entraîne déjà.", "I'm already training.").into(); }
    struct Free; impl Drop for Free { fn drop(&mut self) { BUSY.store(false, SeqCst); } }
    let _free = Free;
    let limits = Limits::new(minutes);
    let hub = harness.hub.clone();
    hub.reset_for_run();
    let _ = buadive_cursor::escape_pressed();
    let heard = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let mine = std::sync::Arc::new(Mutex::new(String::new()));
    let mut pc = Pc { harness, cfg, start: std::time::Instant::now(), epoch: hub.cancel_epoch(), heard: heard.clone(), mine: mine.clone() };
    // S'il parle ou écrit, il reprend la main.
    let mut events = hub.subscribe();
    let ear = buadive_core::halt::spawn(async move {
        loop {
            match events.recv().await {
                Ok(e) if e.is_user_intent() && e.text_changed && !e.text.trim().is_empty() && e.text != *mine.lock() => { heard.store(true, SeqCst); return; }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                _ => {}
            }
        }
    });
    buadive_cursor::show_caption(&limits.announce(&plan), Duration::from_secs(6));
    for _ in 0..50 { if pc.stopped() { break; } tokio::time::sleep(Duration::from_millis(100)).await; }
    pc.start = std::time::Instant::now();
    let done = session(&mut pc, &plan, limits).await;
    ear.abort();
    keep(&done.scores);
    done.summary()
}

#[cfg(test)]
#[path = "train_tests.rs"]
mod tests;
