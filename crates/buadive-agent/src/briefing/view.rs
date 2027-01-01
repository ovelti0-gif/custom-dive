//! Le point à l'écran : une petite page locale (127.0.0.1, adresse au hasard) dans une grande fenêtre sans bord.
use super::{Point, build};
use crate::board::server::{read, reply};
use anyhow::Result;
use parking_lot::Mutex;
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};

pub struct Live { pub point: Mutex<Point>, version: AtomicU64, pub closed: AtomicBool, /// (texte, avancement)
    progress: Mutex<(String, f32)>, pub stop: Mutex<Option<Arc<AtomicBool>>>, token: String, port: u16 }
static CURRENT: Mutex<Option<Arc<Live>>> = Mutex::new(None);
pub fn current() -> Option<Arc<Live>> { CURRENT.lock().clone().filter(|l| !l.closed.load(SeqCst)) }

impl Live {
    pub async fn open(point: Point) -> Result<Arc<Self>> {
        if let Some(old) = CURRENT.lock().take() { old.closed.store(true, SeqCst); }
        // 127.0.0.1 seulement : rien n'est visible depuis le réseau.
        let l = TcpListener::bind(("127.0.0.1", 0)).await?;
        let live = Arc::new(Self { point: Mutex::new(point), version: AtomicU64::new(1), closed: AtomicBool::new(false), progress: Mutex::new((String::new(), 0.)), stop: Mutex::new(None), token: uuid::Uuid::new_v4().simple().to_string(), port: l.local_addr()?.port() });
        *CURRENT.lock() = Some(live.clone());
        buadive_core::daily::work::set_point(true);
        buadive_core::halt::spawn(serve(l, live.clone()));
        Ok(live)
    }
    pub fn url(&self) -> String { format!("http://127.0.0.1:{}/{}/", self.port, self.token) }
    /// Change le point et fait redessiner la page.
    pub fn edit<T>(&self, f: impl FnOnce(&mut Point) -> T) -> T { let r = f(&mut self.point.lock()); self.version.fetch_add(1, SeqCst); r }
    pub fn say(&self, text: &str, part: f32) { *self.progress.lock() = (text.into(), part); }
    pub fn close(&self) {
        if self.closed.swap(true, SeqCst) { return; }
        if let Some(s) = self.stop.lock().as_ref() { s.store(true, SeqCst); }
        #[cfg(windows)]
        { *GLASS.lock() = None; }
        buadive_core::daily::work::set_point(false);
    }
}

async fn serve(l: TcpListener, live: Arc<Live>) {
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    loop {
        tokio::select! {
            got = l.accept() => match got { Ok((s, _)) => { buadive_core::halt::spawn(answer(s, live.clone())); } Err(_) => tokio::time::sleep(Duration::from_millis(100)).await },
            _ = tick.tick() => if live.closed.load(SeqCst) { return },
        }
    }
}

async fn answer(mut s: TcpStream, live: Arc<Live>) {
    let Ok(Some(r)) = tokio::time::timeout(Duration::from_secs(5), read(&mut s)).await else { return };
    let here = format!("127.0.0.1:{}", live.port);
    let known = r.host == here && r.origin.as_ref().is_none_or(|o| *o == format!("http://{here}"));
    let route = r.path.strip_prefix('/').and_then(|p| p.strip_prefix(live.token.as_str())).filter(|_| known);
    match (r.method.as_str(), route) {
        ("GET", Some("/")) => {
            let nonce = uuid::Uuid::new_v4().simple().to_string();
            let safe = format!("Content-Type: text/html; charset=utf-8\r\nContent-Security-Policy: default-src 'none'; script-src 'nonce-{nonce}'; style-src 'unsafe-inline'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\n");
            let v = live.version.load(SeqCst);
            let html = build::live(&live.point.lock(), v, &nonce);
            reply(&mut s, "200 OK", &safe, html.as_bytes()).await;
        }
        ("GET", Some("/etat")) => {
            let (text, part) = live.progress.lock().clone();
            let body = json!({ "v": live.version.load(SeqCst), "texte": text, "part": part, "fini": live.point.lock().fini }).to_string();
            reply(&mut s, "200 OK", "Content-Type: application/json\r\n", body.as_bytes()).await;
        }
        ("POST", Some("/do")) => {
            let v: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
            match v["do"].as_str() {
                Some("fermer") => live.close(),
                Some("arreter") => if let Some(f) = live.stop.lock().as_ref() { f.store(true, SeqCst); },
                _ => return reply(&mut s, "400 Bad Request", "", b"").await,
            }
            reply(&mut s, "204 No Content", "", b"").await;
        }
        _ => reply(&mut s, "404 Not Found", "", b"").await,
    }
}

#[cfg(windows)]
static GLASS: Mutex<Option<buadive_cursor::glass::Glass>> = Mutex::new(None);

/// Grande fenêtre centrée. Sans moteur d'affichage sur ce PC, la page s'ouvre dans le navigateur.
#[cfg(windows)]
pub fn show(live: &Arc<Live>) {
    use buadive_cursor::{AppCatalog, desk, glass};
    if let Some(g) = GLASS.lock().as_ref() { g.raise(); }
    let (x, y, w, h) = desk::work_area();
    let (pw, ph) = ((w * 84 / 100).min(1_700), h * 93 / 100);
    let area = (x + (w - pw) / 2, y + (h - ph) / 2, pw, ph);
    let weak = Arc::downgrade(live);
    let url = live.url();
    let pane = glass::Pane { id: 0, title: build::data(&live.point.lock())["nom"].as_str().unwrap_or("").into(), url: url.clone(), area };
    let fallback = url.clone();
    let made = glass::Glass::open_light(vec![pane], url.clone(), move |e| match e {
        // Le lien vient d'une page web : mêmes règles qu'à l'affichage.
        glass::Event::Link(raw) => if let Some((url, _)) = crate::board::clean::link(&raw) { let _ = buadive_core::halt::by_hand(|| AppCatalog::open_url(&url)); },
        glass::Event::Closed(_) => if let Some(l) = weak.upgrade() { l.close(); },
        glass::Event::Failed(why) => { tracing::warn!("Briefing window: {why}"); let _ = AppCatalog::open_url(&fallback); }
        glass::Event::Moved(..) => {}
    });
    match made { Ok(g) => *GLASS.lock() = Some(g), Err(e) => { tracing::warn!("Briefing window: {e:#}"); let _ = AppCatalog::open_url(&url); } }
}
#[cfg(not(windows))]
pub fn show(live: &Arc<Live>) { if !cfg!(test) { let _ = buadive_cursor::AppCatalog::open_url(&live.url()); } }
