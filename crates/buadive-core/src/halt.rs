//! Arrêt net. Un seul endroit décide si un geste peut partir, juste avant qu'il parte.
//!
//! Chaque demande reçoit un numéro. Un arrêt périme d'un coup tous les numéros déjà donnés et ferme la porte :
//! un geste préparé avant (outil en attente, trait de dessin, réponse de l'IA encore en route) est refusé.
//! La porte ne se rouvre que pour une nouvelle demande de l'utilisateur, avec un nouveau numéro.
//! Le contrôle et l'envoi se font sous le même verrou : quand `stop` rend la main, plus rien ne peut partir.
pub mod ear;
pub mod words;
use parking_lot::{Condvar, Mutex};
use std::cell::Cell;
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

/// Le droit d'agir, donné par une demande.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Order { number: u64, stops: u64 }
/// Un clic de l'utilisateur dans nos propres fenêtres (un lien, un bouton) : jamais refusé.
const BY_HAND: Order = Order { number: u64::MAX, stops: 0 };

/// Le geste a été refusé : l'utilisateur a dit stop depuis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("Stopped by the user.")]
pub struct Stopped;

/// D'où vient l'arrêt, pour l'affichage et le journal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Voice, Keyboard, Button, Mouse,
    /// Une surprise (« oh non pas là ») : arrêté, il écoute la suite.
    Surprise,
    /// Une phrase inquiète que personne n'a pu trancher à temps.
    Doubt,
}

struct Gate {
    number: u64,
    stops: u64,
    frozen: bool,
    /// Une phrase ressemble à un arrêt : tout attend de savoir. L'instant est la limite de l'attente.
    doubt: Option<Instant>,
    /// Le dernier geste parti.
    last: Option<Instant>,
}
static GATE: Mutex<Gate> = Mutex::new(Gate { number: 1, stops: 0, frozen: false, doubt: None, last: None });
static DECIDED: Condvar = Condvar::new();
/// Un arrêt vient d'être demandé : personne ne prend plus le verrou avant lui.
static CLOSING: AtomicBool = AtomicBool::new(false);
type Hook = Arc<dyn Fn(Why) + Send + Sync>;
static HOOKS: Mutex<Vec<(&'static str, Hook)>> = Mutex::new(Vec::new());
/// Lâcher les touches et les boutons : toujours en premier.
static RELEASE: OnceLock<fn()> = OnceLock::new();
pub fn releases_with(f: fn()) { let _ = RELEASE.set(f); }

thread_local! { static HERE: Cell<Option<Order>> = const { Cell::new(None) }; }
tokio::task_local! { static TASK: Order; }

/// La demande au nom de laquelle ce code tourne.
fn mine() -> Option<Order> { HERE.with(Cell::get).or_else(|| TASK.try_with(|o| *o).ok()) }
/// La demande en cours, ou à défaut le numéro du moment : un travail lancé maintenant ne survivra pas au prochain arrêt.
pub fn order() -> Order { mine().unwrap_or_else(|| { let g = GATE.lock(); Order { number: g.number, stops: g.stops } }) }

/// Combien d'arrêts jusqu'ici. Une phrase dite avant un arrêt porte l'ancien compte : elle ne lancera plus rien.
pub fn stops() -> u64 { GATE.lock().stops }
/// Le compte que porte une phrase émise d'ici : celui de la demande qui l'émet, sinon celui du moment.
pub fn stamp() -> u64 { mine().filter(|o| *o != BY_HAND).map_or_else(stops, |o| o.stops) }
pub fn frozen() -> bool { GATE.lock().frozen }
pub fn last_gesture() -> Option<Instant> { GATE.lock().last }

/// Une demande de l'utilisateur commence. `heard_at` : `stops()` au moment où elle a été dite.
/// Après un arrêt, elle reçoit un numéro neuf : ce qui a été préparé entre-temps reste périmé.
pub fn open(heard_at: u64) -> Result<Order, Stopped> {
    let mut g = GATE.lock();
    if g.stops != heard_at { return Err(Stopped); }
    if g.frozen { g.number += 1; g.frozen = false; }
    Ok(Order { number: g.number, stops: g.stops })
}

/// Ferme la porte, relâche touches et boutons, prévient le reste du programme. Jamais bloqué par une action en cours.
pub fn stop(why: Why) {
    CLOSING.store(true, Ordering::SeqCst);
    {
        let mut g = GATE.lock();
        g.number += 1;
        g.stops += 1;
        g.frozen = true;
        g.doubt = None;
        DECIDED.notify_all();
        CLOSING.store(false, Ordering::SeqCst);
    }
    if let Some(release) = RELEASE.get() { release(); }
    let hooks: Vec<Hook> = HOOKS.lock().iter().map(|(_, h)| h.clone()).collect();
    for hook in hooks { hook(why); }
}
/// Un autre programme (le serveur d'outils pour d'autres IA) obéit au même arrêt : un petit fichier change de date.
fn mark() -> std::path::PathBuf { crate::AppConfig::config_path().with_file_name("arret") }
pub fn tell_other_programs() { on_stop("autres programmes", |_| { let _ = std::fs::write(mark(), "stop"); }); }
static ELSEWHERE: Mutex<Option<std::time::SystemTime>> = Mutex::new(None);
static LISTENS_ELSEWHERE: AtomicBool = AtomicBool::new(false);
/// L'appel qui commence n'obéit qu'aux arrêts à venir.
pub fn obey_other_programs() { *ELSEWHERE.lock() = Some(marked()); LISTENS_ELSEWHERE.store(true, Ordering::SeqCst); }
fn marked() -> std::time::SystemTime { std::fs::metadata(mark()).and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH) }
fn stopped_elsewhere() -> bool { LISTENS_ELSEWHERE.load(Ordering::Relaxed) && ELSEWHERE.lock().is_some_and(|seen| marked() > seen) }

/// Ce qui a commencé trop tôt (un début de phrase mal compris) est périmé, sans que l'utilisateur ait dit stop : rien ne se fige.
pub fn expire() {
    { let mut g = GATE.lock(); if !g.frozen { g.number += 1; } g.doubt = None; DECIDED.notify_all(); }
    if let Some(release) = RELEASE.get() { release(); }
}
/// À faire à chaque arrêt. Un même nom ne s'inscrit qu'une fois.
pub fn on_stop(name: &'static str, hook: impl Fn(Why) + Send + Sync + 'static) {
    let mut all = HOOKS.lock();
    if all.iter().all(|(n, _)| *n != name) { all.push((name, Arc::new(hook))); }
}

/// La phrase en cours ressemble à un arrêt : les gestes attendent, sans rien perdre. Sans réponse à temps, c'est un arrêt.
pub fn doubt(limit: Duration) { let mut g = GATE.lock(); if !g.frozen { g.doubt = Some(Instant::now() + limit); } }
/// Ce n'était pas un arrêt : l'action continue où elle en était.
pub fn go_on() { let mut g = GATE.lock(); g.doubt = None; DECIDED.notify_all(); }
pub fn doubting() -> bool { GATE.lock().doubt.is_some() }

fn pass(order: Option<Order>) -> Result<parking_lot::MutexGuard<'static, Gate>, Stopped> {
    if order == Some(BY_HAND) { return Ok(GATE.lock()); }
    if CLOSING.load(Ordering::SeqCst) || stopped_elsewhere() { return Err(Stopped); }
    let mut g = GATE.lock();
    loop {
        if g.frozen || order.is_some_and(|o| o.number != g.number) { return Err(Stopped); }
        match g.doubt {
            None => return Ok(g),
            Some(end) => if aside(|| DECIDED.wait_until(&mut g, end).timed_out()) && g.doubt.is_some_and(|d| d <= Instant::now()) {
                drop(g);
                stop(Why::Doubt);
                return Err(Stopped);
            },
        }
    }
}

/// Attendre ici ne doit pas retenir le reste du programme : celui qui cherche le sens de la phrase tourne sur les mêmes fils.
fn aside<T>(wait: impl FnOnce() -> T) -> T {
    use tokio::runtime::{Handle, RuntimeFlavor};
    if Handle::try_current().is_ok_and(|h| h.runtime_flavor() == RuntimeFlavor::MultiThread) { tokio::task::block_in_place(wait) } else { wait() }
}

/// Envoie un vrai geste (souris, clavier, message à une fenêtre). `send` doit être bref : l'arrêt l'attend.
pub fn act(what: &'static str, send: impl FnOnce() -> anyhow::Result<()>) -> anyhow::Result<()> {
    let mut g = pass(mine())?;
    g.last = Some(Instant::now());
    #[cfg(feature = "rehearsal")]
    rehearsal::note(what);
    let _ = what;
    send()
}
/// La demande au nom de laquelle ce code tourne a-t-elle encore le droit d'agir ?
pub fn valid() -> bool { let g = GATE.lock(); mine().is_none_or(|o| o == BY_HAND || o.number == g.number) }
/// Pour ce qui peut durer (ouvrir une appli, appuyer sur un bouton par l'accessibilité) : même contrôle, sans retenir l'arrêt.
pub fn check(what: &'static str) -> Result<(), Stopped> {
    let mut g = pass(mine())?;
    g.last = Some(Instant::now());
    #[cfg(feature = "rehearsal")]
    rehearsal::note(what);
    let _ = what;
    Ok(())
}

/// Ce fil agit au nom de `order` tant que la valeur vit.
pub struct Here(Option<Order>);
impl Here { pub fn new(order: Order) -> Self { Here(HERE.with(|h| h.replace(Some(order)))) } }
impl Drop for Here { fn drop(&mut self) { HERE.with(|h| h.set(self.0)); } }
pub fn by_hand<T>(work: impl FnOnce() -> T) -> T { let _here = Here::new(BY_HAND); work() }
/// Au début d'un geste fait de plusieurs envois : il garde le même numéro du premier au dernier, même hors de toute demande.
pub fn gesture() -> Result<Here, Stopped> { let o = order(); drop(pass(Some(o))?); Ok(Here::new(o)) }

// ----- Lancer un travail sans perdre le numéro de la demande. -----

pub fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> tokio::task::JoinHandle<T> {
    let o = order();
    tokio::task::spawn_blocking(move || { let _here = Here::new(o); work() })
}
pub fn spawn<F>(work: F) -> tokio::task::JoinHandle<F::Output> where F: Future + Send + 'static, F::Output: Send + 'static {
    tokio::spawn(TASK.scope(order(), work))
}
/// Le même travail, pour un groupe de tâches ou un `select!`.
pub fn under<F: Future>(order: Order, work: F) -> impl Future<Output = F::Output> { TASK.scope(order, work) }
pub fn thread<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> std::thread::JoinHandle<T> {
    let o = order();
    std::thread::spawn(move || { let _here = Here::new(o); work() })
}

/// Essais seulement : les gestes sont notés au lieu d'être faits.
#[cfg(feature = "rehearsal")]
pub mod rehearsal {
    use super::*;
    static SEEN: Mutex<Option<Vec<(&'static str, Instant)>>> = Mutex::new(None);
    pub fn on() -> bool { SEEN.lock().is_some() }
    pub fn start() { *SEEN.lock() = Some(Vec::new()); }
    pub fn seen() -> Vec<(&'static str, Instant)> { SEEN.lock().clone().unwrap_or_default() }
    pub(super) fn note(what: &'static str) { if let Some(s) = SEEN.lock().as_mut() { s.push((what, Instant::now())); } }
}
