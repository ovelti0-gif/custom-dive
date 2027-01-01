//! Chaque case dans sa propre fenêtre, rangée dans un carré de l'écran.
//! WebView2 d'abord ; sinon Edge sans barre ; sinon l'appelant garde l'onglet du navigateur.
use buadive_core::persona::say;
use super::{Board, TITLE};
use anyhow::{Context, Result, bail};
use buadive_cursor::squares::{self, Area};
use buadive_cursor::{AppCatalog, desk, glass};
use parking_lot::Mutex;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

enum Host { Glass(glass::Glass), Edge }
struct Stage { host: Host, board: Arc<Board>, work: Area, home: Vec<(usize, Area)> }
static STAGE: Mutex<Option<Stage>> = Mutex::new(None);
/// Le premier démarrage du moteur, sur un PC occupé, peut prendre quelques secondes.
const PATIENCE: Duration = Duration::from_secs(8);

impl Stage {
    fn place(&self, i: usize, to: Area) {
        match &self.host {
            Host::Glass(g) => g.place(i, to, true),
            Host::Edge => if let Some(h) = edge_window(&self.board.title(i)) { buadive_core::halt::thread(move || desk::place(h, to)); },
        }
    }
}

pub fn on() -> bool { STAGE.lock().is_some() }

fn edge_window(title: &str) -> Option<isize> {
    let title = format!("{TITLE}{title}");
    desk::windows().into_iter().find(|t| t.program() == "msedge" && t.title.starts_with(&title)).map(|t| t.hwnd)
}

/// Affiche les cases et attend qu'elles vivent vraiment. Une erreur veut dire : rien n'est affiché.
pub async fn show(board: &Arc<Board>, work: Area, spots: Vec<(usize, Area)>) -> Result<()> {
    *STAGE.lock() = None;
    let began = Instant::now();
    let before = board.clients();
    let first = with_glass(board, work, &spots);
    match first {
        Ok(failed) => if alive(board, before + spots.len(), &failed).await {
            tracing::info!("Board windows ready in {} ms", began.elapsed().as_millis());
            return Ok(());
        },
        Err(e) => tracing::warn!("Board windows: {e:#}"),
    }
    *STAGE.lock() = None;
    with_edge(board, work, &spots)?;
    if alive(board, before + spots.len(), &AtomicBool::new(false)).await {
        for (i, a) in &spots { if let Some(h) = edge_window(&board.title(*i)) { let a = *a; let _ = buadive_core::halt::blocking(move || desk::place(h, a)).await; } }
        return Ok(());
    }
    clear();
    bail!("{}", say("ni WebView2 ni Edge n'affichent les cases", "neither WebView2 nor Edge can show the squares"))
}

async fn alive(board: &Board, want: usize, failed: &AtomicBool) -> bool {
    let began = Instant::now();
    while began.elapsed() < PATIENCE && !failed.load(Ordering::SeqCst) {
        if board.clients() >= want { return true; }
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
    false
}

fn with_glass(board: &Arc<Board>, work: Area, spots: &[(usize, Area)]) -> Result<Arc<AtomicBool>> {
    let url = board.url();
    let panes = spots.iter().map(|(i, area)| glass::Pane { id: *i, title: format!("{TITLE}{}", board.title(*i)), url: format!("{url}?p={i}"), area: *area }).collect();
    let failed = Arc::new(AtomicBool::new(false));
    let (flag, weak) = (failed.clone(), Arc::downgrade(board));
    let g = glass::Glass::open(panes, url, move |e| match e {
        // Le lien vient d'une page web : mêmes règles qu'à l'affichage.
        glass::Event::Link(raw) => if let Some((url, _)) = super::clean::link(&raw) { let _ = buadive_core::halt::by_hand(|| AppCatalog::open_url(&url)); },
        glass::Event::Moved(i, a) => dropped(i, a),
        glass::Event::Closed(i) => if let Some(b) = weak.upgrade() { b.shut(i); },
        glass::Event::Failed(why) => {
            tracing::warn!("Board window: {why}");
            flag.store(true, Ordering::SeqCst);
        }
    })?;
    *STAGE.lock() = Some(Stage { host: Host::Glass(g), board: board.clone(), work, home: spots.to_vec() });
    Ok(failed)
}

fn with_edge(board: &Arc<Board>, work: Area, spots: &[(usize, Area)]) -> Result<()> {
    let exe = ["ProgramFiles(x86)", "ProgramFiles"].iter().filter_map(|v| std::env::var_os(v)).map(|d| std::path::PathBuf::from(d).join(r"Microsoft\Edge\Application\msedge.exe"))
        .find(|p| p.exists()).context(say("Edge est introuvable", "Edge was not found"))?;
    let data = buadive_core::paths::local_data_root().unwrap_or_else(std::env::temp_dir).join(r"BUADive-Computer\panneaux\edge");
    for (i, (x, y, w, h)) in spots {
        buadive_core::halt::check("ouvrir")?;
        std::process::Command::new(&exe).arg(format!("--app={}?p={i}", board.url())).arg(format!("--user-data-dir={}", data.display()))
            .args([format!("--window-position={x},{y}"), format!("--window-size={w},{h}")])
            .args(["--no-first-run", "--no-default-browser-check", "--disable-extensions", "--disable-background-networking", "--disable-sync"]).spawn()?;
    }
    *STAGE.lock() = Some(Stage { host: Host::Edge, board: board.clone(), work, home: spots.to_vec() });
    Ok(())
}

/// Une case grandit, ou toutes reprennent leur carré.
pub fn focus(board: &Board, panel: Option<usize>) {
    let s = STAGE.lock();
    let Some(s) = s.as_ref().filter(|s| s.board.token == board.token) else { return };
    for (i, a) in &s.home { if Some(*i) != panel { s.place(*i, *a); } }
    if let Some((i, a)) = s.home.iter().find(|(i, _)| Some(*i) == panel) { s.place(*i, squares::large(s.work, *a)); }
}

pub fn raise() -> bool {
    match STAGE.lock().as_ref() {
        Some(Stage { host: Host::Glass(g), .. }) => { g.raise(); true }
        Some(s) => { for (i, _) in &s.home { if let Some(h) = edge_window(&s.board.title(*i)) { desk::raise(h); } } true }
        None => false,
    }
}

/// « Mets le tableau à gauche » : prend cette place, et l'échange avec la case qui l'occupait.
pub fn move_to(i: usize, place: &str) -> bool {
    let mut s = STAGE.lock();
    let Some(s) = s.as_mut() else { return false };
    let Some(to) = squares::spot(s.work, place) else { return false };
    settle(s, i, to);
    true
}

fn settle(s: &mut Stage, i: usize, to: Area) {
    let Some(from) = s.home.iter().find(|(k, _)| *k == i).map(|(_, a)| *a) else { return };
    let center = (to.0 + to.2 / 2, to.1 + to.3 / 2);
    let other = s.home.iter_mut().find(|(k, a)| *k != i && center.0 >= a.0 && center.0 < a.0 + a.2 && center.1 >= a.1 && center.1 < a.1 + a.3);
    let mut to = to;
    let mut swapped = None;
    if let Some((k, a)) = other {
        to = *a;
        *a = from;
        swapped = Some((*k, from));
    }
    if let Some((_, a)) = s.home.iter_mut().find(|(k, _)| *k == i) { *a = to; }
    s.place(i, to);
    if let Some((k, a)) = swapped { s.place(k, a); }
}

/// Lâchée à la souris : la case se range dans le carré où se trouve son milieu.
fn dropped(i: usize, a: Area) {
    let mut s = STAGE.lock();
    let Some(s) = s.as_mut() else { return };
    let (x, y) = (a.0 + a.2 / 2, a.1 + a.3 / 2);
    let to = squares::quads(s.work).into_iter().find(|q| x >= q.0 && x < q.0 + q.2 && y >= q.1 && y < q.1 + q.3);
    match to { Some(to) => settle(s, i, to), None => if let Some((_, home)) = s.home.iter().find(|(k, _)| *k == i) { s.place(i, *home) } }
}

pub fn shut(board: &Board, i: usize) {
    let mut s = STAGE.lock();
    let Some(s) = s.as_mut().filter(|s| s.board.token == board.token) else { return };
    match &s.host {
        Host::Glass(g) => g.close(i),
        Host::Edge => if let Some(h) = edge_window(&s.board.title(i)) { desk::ask_to_close(h); },
    }
    s.home.retain(|(k, _)| *k != i);
}

/// Ferme toutes les cases et libère le moteur.
pub fn clear() {
    let Some(s) = STAGE.lock().take() else { return };
    if matches!(s.host, Host::Edge) { for (i, _) in &s.home { if let Some(h) = edge_window(&s.board.title(*i)) { desk::ask_to_close(h); } } }
}
