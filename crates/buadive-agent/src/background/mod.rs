//! Sait qu'une IA a répondu, qu'un téléchargement ou une installation est fini, pendant que l'utilisateur fait autre chose.
//! Un seul fil, réveillé par Windows. Aucun appel à un modèle, aucun texte de page gardé, montré ou envoyé.
pub mod mission;
pub mod notice;
pub mod registry;
pub mod rules;
pub mod state;
#[cfg(windows)]
mod live;

use buadive_core::daily::watching::{self, Watching};
use buadive_core::persona::say;
use buadive_core::sayf;
use notice::{Notice, Open, Queue, What};
use parking_lot::Mutex;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub enum Ask { /// Relit les réglages.
    Reload, Watch(Option<String>, mpsc::Sender<String>), Forget(mpsc::Sender<usize>), List(mpsc::Sender<String>), Hold(isize, bool), /// Le nom de l'IA de la fenêtre devant.
    Front(mpsc::Sender<Option<String>>) }

static QUEUE: Mutex<Option<Queue>> = Mutex::new(None);
fn queue<T>(f: impl FnOnce(&mut Queue) -> T) -> T { f(QUEUE.lock().get_or_insert_with(Queue::default)) }

pub struct Ways { /// Il parle, une tâche tourne : le message attend.
    pub quiet: Box<dyn Fn() -> bool + Send>, pub show: Box<dyn Fn(&str) + Send>, /// Un message est arrivé dans une appli où il a le droit de répondre.
    pub message: Box<dyn Fn(&str) + Send>, pub excluded: Box<dyn Fn(&str, &str) -> bool + Send> }

pub fn start(ways: Ways) {
    #[cfg(windows)]
    live::start(ways);
    #[cfg(not(windows))]
    drop(ways);
}
fn ask(a: Ask) -> bool {
    #[cfg(windows)]
    return live::ask(a);
    #[cfg(not(windows))]
    { drop(a); false }
}
/// Cette fenêtre est déjà suivie par un échange en cours.
pub fn hold(hwnd: isize, on: bool) { ask(Ask::Hold(hwnd, on)); }

pub fn post(n: Notice) { queue(|q| q.add(n, Instant::now())); }
pub fn downloaded(dir: &std::path::Path, files: &[String]) {
    if rules::Choices::load().silent("téléchargements") { return; }
    let open = files.last().map_or(Open::Nothing, |f| Open::File(dir.join(f)));
    post(Notice { name: String::new(), what: What::Downloaded(files.to_vec()), open });
}
/// Dit ce qui attend, si le moment est bon.
pub fn flush(ways: &Ways) -> bool {
    if !queue(|q| q.any()) || !(ways.quiet)() { return false; }
    let Some(text) = queue(|q| q.tell(Instant::now())) else { return false };
    watching::told(queue(|q| q.last(Instant::now())).is_some());
    (ways.show)(&text);
    true
}
/// « Montre » : la fenêtre ou le fichier du dernier message.
pub fn shown() -> Option<Open> { watching::told(false); queue(|q| q.last(Instant::now())).map(|n| n.open) }

fn wait<T>(rx: mpsc::Receiver<T>) -> Option<T> { rx.recv_timeout(Duration::from_secs(4)).ok() }
fn only_windows() -> String { say("Je ne peux pas surveiller en fond ici.", "I can't watch in the background here.").into() }
fn change(f: impl FnOnce(&mut rules::Choices)) -> bool { let mut c = rules::Choices::load(); f(&mut c); let ok = c.save(); ask(Ask::Reload); ok }
fn saved(ok: bool, text: String) -> String { if ok { text } else { say("Je n'ai pas réussi à enregistrer ce réglage.", "I couldn't save that setting.").into() } }

/// Bloquant quelques millisecondes : à appeler hors du fil d'affichage.
pub fn answer(order: Watching) -> String {
    match order {
        Watching::Start(name) => { let (tx, rx) = mpsc::channel(); if !ask(Ask::Watch(name, tx)) { return only_windows(); } wait(rx).unwrap_or_else(|| say("Cette fenêtre ne me répond pas, je ne peux pas la surveiller.", "That window isn't responding, I can't watch it.").into()) }
        Watching::Stop => { let (tx, rx) = mpsc::channel(); if !ask(Ask::Forget(tx)) { return only_windows(); } if wait(rx) == Some(0) { say("Je ne surveillais rien de spécial.", "I wasn't watching anything in particular.").into() } else { say("OK, j'arrête de surveiller.", "OK, I've stopped watching.").into() } }
        Watching::List => { let (tx, rx) = mpsc::channel(); if !ask(Ask::List(tx)) { return only_windows(); } wait(rx).unwrap_or_else(only_windows) }
        Watching::Mute(name) => {
            let last = || queue(|q| q.last(Instant::now())).map(|n| if n.name.is_empty() { "téléchargements".to_string() } else { n.name });
            let front = || { let (tx, rx) = mpsc::channel(); ask(Ask::Front(tx)).then(|| wait(rx).flatten()).flatten() };
            let Some(name) = name.or_else(last).or_else(front) else { return say("Pour quelle appli ? Dis par exemple « ne me préviens plus pour ChatGPT ».", "For which app? Say for example \"don't tell me about ChatGPT\".").into() };
            let ok = change(|c| c.mute(&name, true));
            saved(ok, sayf!("OK, plus de message pour {name}.", "OK, no more messages about {name}."))
        }
        Watching::Unmute(name) => { let Some(name) = name else { return only_windows() }; let ok = change(|c| c.mute(&name, false)); saved(ok, sayf!("OK, je te préviens à nouveau pour {name}.", "OK, I'll tell you about {name} again.")) }
        Watching::All(on) => { let ok = turn(on); saved(ok, if on { say("OK, je te préviens quand une IA répond en arrière-plan.", "OK, I'll tell you when an AI replies in the background.") } else { say("OK, je ne surveille plus rien en arrière-plan.", "OK, I no longer watch anything in the background.") }.into()) }
        Watching::Show => String::new(),
    }
}
/// Lu une fois : la page de réglages le demande à chaque image.
static ON: std::sync::OnceLock<std::sync::atomic::AtomicBool> = std::sync::OnceLock::new();
fn state() -> &'static std::sync::atomic::AtomicBool { ON.get_or_init(|| std::sync::atomic::AtomicBool::new(!rules::Choices::load().eteint)) }
pub fn on() -> bool { state().load(std::sync::atomic::Ordering::Relaxed) }
pub fn turn(on: bool) -> bool { let ok = change(|c| c.eteint = !on); if ok { state().store(on, std::sync::atomic::Ordering::Relaxed); } ok }
