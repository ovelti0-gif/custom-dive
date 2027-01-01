//! La fenêtre des réponses. Rien à l'écran : pas de fenêtre, pas un réveil.
use super::view::{Tone, View};
use super::{avoided, bubble, keep_inside, place, Area};
use crate::panel::{escape_down, monitor_at, scale_at, Panel};
use crate::screenshot::capture_exact;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{mpsc, OnceLock};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{BOOL, HWND};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, ReleaseCapture, SetCapture, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetWindowLongPtrW, LoadCursorW, PeekMessageW, SetCursor, SetWindowLongPtrW, SystemParametersInfoW, GWL_EXSTYLE, IDC_HAND, IDC_SIZEALL,
    MSG, PM_REMOVE, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEWHEEL, WS_EX_TRANSPARENT,
};

enum Message { Part(String), Whole(String, Duration), Clear }

const IN: f32 = 0.09;
const OUT: Duration = Duration::from_millis(130);
/// Le fond est relu de temps en temps : une page blanche a pu s'ouvrir derrière.
const RECHECK: Duration = Duration::from_millis(700);

pub fn show_caption(text: &str, stay: Duration) { send(Message::Whole(text.to_owned(), stay)); }
/// Tout le texte arrivé jusqu'ici, à chaque appel.
pub fn stream_caption(text: &str) { send(Message::Part(text.to_owned())); }
pub fn clear_caption() { send(Message::Clear); }

fn send(message: Message) {
    static ANSWER: OnceLock<mpsc::Sender<Message>> = OnceLock::new();
    let tx = ANSWER.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        if let Err(e) = std::thread::Builder::new().name("answer".into()).spawn(move || run(rx)) { tracing::warn!("Answers on screen could not start: {e}"); }
        tx
    });
    let _ = tx.send(message);
}

/// Les animations de Windows sont permises (Paramètres, Accessibilité, Effets visuels).
pub(crate) fn system_animates() -> bool {
    let mut on = BOOL(1);
    unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) }.is_err() || on.as_bool()
}

static WINDOW: AtomicIsize = AtomicIsize::new(0);
/// La fenêtre reçoit la souris : seulement quand le pointeur est vraiment sur la réponse.
static SOLID: AtomicBool = AtomicBool::new(false);
fn solid(on: bool) {
    let hwnd = WINDOW.load(Ordering::Acquire);
    if hwnd == 0 || SOLID.swap(on, Ordering::AcqRel) == on { return; }
    let hwnd = HWND(hwnd as *mut _);
    unsafe {
        let now = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let pass = WS_EX_TRANSPARENT.0 as isize;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, if on { now & !pass } else { now | pass });
    }
}
/// Appelé juste avant un clic de l'assistant : il ne tombe jamais sur sa propre réponse.
pub(crate) fn let_through() { solid(false); }

fn place_file() -> std::path::PathBuf {
    buadive_core::paths::config_root().join(buadive_core::brand::DATA_FOLDER).join("answer-position.txt")
}
/// Un style vient de choisir une place : elle remplace celle de la souris.
pub fn forget_place() { let _ = std::fs::remove_file(place_file()); }
/// Milieu du haut de la réponse, choisi par l'utilisateur.
fn saved_place() -> Option<(i32, i32)> {
    let text = std::fs::read_to_string(place_file()).ok()?;
    let (x, y) = text.trim().split_once(',')?;
    Some((x.parse().ok()?, y.parse().ok()?))
}

struct Shown {
    view: View,
    panel: Panel,
    screen: Area,
    k: f32,
    /// Milieu du haut, et haut, de ce qui se voit : sa place à lui, même quand il s'écarte un moment.
    home: (i32, i32),
    at: (i32, i32),
    end: Option<Instant>,
    leaving: Option<Instant>,
    since: Instant,
    /// Dernière opacité donnée à la fenêtre. Zéro : pas encore montrée.
    painted: f32,
    toned: Instant,
    /// Heure de la dernière image : tant qu'elle montre un mot à moitié arrivé, il en faut une autre.
    drawn: Instant,
    aside: u64,
}

impl Shown {
    fn new(text: &str, whole: bool, now: Instant) -> Option<Self> {
        let saved = saved_place();
        let near = saved.or_else(crate::cursor_pos).unwrap_or((0, 0));
        let screen = monitor_at(near.0, near.1)?;
        let k = scale_at((screen.0 + screen.2) / 2, (screen.1 + screen.3) / 2);
        let look = bubble();
        let view = View::new(&look, k, (screen.2 - screen.0, screen.3 - screen.1), Tone::DARK, text, whole, system_animates(), now)?;
        let panel = Panel::new("CustomDiveAnswer", concat!(buadive_core::product!(), " Answer")).ok()?;
        let tall = view.size().1 - 2 * view.margin();
        let home = saved.unwrap_or_else(|| super::home(look.place, screen, view.size().0 - 2 * view.margin(), tall, (48. * k) as i32));
        let mut s = Self { view, panel, screen, k, home, at: home, end: None, leaving: None, since: now, painted: 0., toned: now, drawn: now, aside: u64::MAX };
        s.settle();
        s.look_behind(None);
        Some(s)
    }
    /// La place de la fenêtre, d'après la taille du texte et ce qui est montré.
    fn settle(&mut self) {
        let (m, (w, h)) = (self.view.margin(), self.view.size());
        let (w, h) = (w - 2 * m, h - 2 * m);
        let (shown, seen) = avoided();
        self.aside = seen;
        let p = place(self.screen, (w, h), (self.home.0 - w / 2, self.home.1), &shown, (18. * self.k) as i32);
        self.at = (p.0 - m, p.1 - m);
    }
    /// Lit la clarté de l'écran sous la réponse. Rend vrai si les couleurs changent.
    fn look_behind(&mut self, was: Option<Tone>) -> bool {
        self.toned = Instant::now();
        let (m, (w, h)) = (self.view.margin(), self.view.size());
        let (l, t) = ((self.at.0 + m).max(self.screen.0), (self.at.1 + m).max(self.screen.1));
        let (r, b) = ((self.at.0 + w - m).min(self.screen.2), (self.at.1 + h - m).min(self.screen.3));
        if r - l < 8 || b - t < 8 { return false; }
        capture_exact(l, t, r - l, b - t).is_ok_and(|p| self.view.set_tone(Tone::read(&p, was)))
    }
    fn draw(&mut self, now: Instant, opacity: f32) {
        let Some(pix) = self.view.image(now) else { return };
        self.panel.present(self.at.0, self.at.1, &pix, opacity);
        if self.painted == 0. {
            WINDOW.store(self.panel.hwnd().0 as isize, Ordering::Release);
            SOLID.store(false, Ordering::Release);
            self.panel.own_cursor();
            self.panel.set_visible(true);
            self.panel.raise();
        }
        (self.painted, self.drawn) = (opacity, now);
    }
}
impl Drop for Shown { fn drop(&mut self) { WINDOW.store(0, Ordering::Release); } }

fn run(rx: mpsc::Receiver<Message>) {
    let mut shown: Option<Shown> = None;
    let mut drag: Option<((i32, i32), (i32, i32))> = None;
    // Fermée pendant qu'elle s'écrivait : la suite reste cachée.
    let mut dismissed = false;
    let mut pressed_cross = false;
    loop {
        let now = Instant::now();
        let message = match &shown {
            None => { (drag, pressed_cross) = (None, false); match rx.recv() { Ok(m) => Some(m), Err(_) => return } }
            Some(s) => {
                let lively = drag.is_some() || s.painted < 1. || s.leaving.is_some() || s.view.lively(now);
                match rx.recv_timeout(Duration::from_millis(if lively { 0 } else { 33 })) {
                    Ok(m) => Some(m),
                    Err(mpsc::RecvTimeoutError::Timeout) => { if lively && unsafe { DwmFlush() }.is_err() { std::thread::sleep(Duration::from_millis(12)); } None }
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                }
            }
        };
        let now = Instant::now();
        let mut dirty = false;
        let new = match message {
            // Le dernier mot est peut-être coupé.
            Some(Message::Part(t)) => t.rfind(char::is_whitespace).map(|end| (t[..end].to_owned(), None)),
            Some(Message::Whole(t, stay)) => Some((t, Some(stay))),
            Some(Message::Clear) => { dismissed = false; if let Some(s) = &mut shown { s.leaving.get_or_insert(now); } None }
            None => None,
        };
        if let Some((text, stay)) = new.filter(|(t, _)| !t.trim().is_empty()) {
            if dismissed { dismissed = stay.is_none(); } else {
                match &mut shown {
                    Some(s) if s.end.is_none() && s.leaving.is_none() => { s.view.write(&text, stay.is_some(), now); s.settle(); }
                    _ => { shown = Shown::new(&text, stay.is_some(), now); drag = None; }
                }
                if let (Some(s), Some(stay)) = (&mut shown, stay) { s.end = Some(now + stay); }
                dirty = true;
            }
        }
        let (mut down, mut up, mut wheel) = (false, false, 0f32);
        let mut msg = MSG::default();
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                match msg.message {
                    WM_LBUTTONDOWN => down = true,
                    WM_LBUTTONUP => up = true,
                    WM_MOUSEWHEEL => wheel += (msg.wParam.0 >> 16) as i16 as f32 / 120.,
                    _ => {}
                }
                DispatchMessageW(&msg);
            }
        }
        let Some(s) = &mut shown else { continue };
        let cursor = crate::cursor_pos().unwrap_or((i32::MIN / 2, i32::MIN / 2));
        let (x, y) = (cursor.0 - s.at.0, cursor.1 - s.at.1);
        let own = crate::input::is_synthetic_pointer_active();
        let over = !own && (drag.is_some() || s.view.over(x, y));
        let on_cross = over && drag.is_none() && s.view.over_cross(x, y);
        solid(over);
        if (over, on_cross) != (s.view.hovered, s.view.on_cross) { (s.view.hovered, s.view.on_cross) = (over, on_cross); dirty = true; }
        if over && s.painted > 0. { unsafe { if let Ok(c) = LoadCursorW(None, if on_cross || s.view.link_at(x, y).is_some() { IDC_HAND } else { IDC_SIZEALL }) { SetCursor(c); } } }
        if wheel != 0. && over { dirty |= s.view.scroll(wheel); }
        if down && over {
            if on_cross { pressed_cross = true; } else { drag = Some((cursor, s.at)); }
            unsafe { SetCapture(s.panel.hwnd()); }
        }
        // Ferme au relâchement, pour que le clic ne tombe pas sur la fenêtre derrière.
        let mut close = false;
        if pressed_cross && up { pressed_cross = false; close = on_cross; unsafe { let _ = ReleaseCapture(); } }
        if let Some((from, at)) = drag {
            let far = (cursor.0 - from.0).abs() + (cursor.1 - from.1).abs();
            if far > 4 || s.at != at {
                let next = (at.0 + cursor.0 - from.0, at.1 + cursor.1 - from.1);
                if next != s.at { s.at = next; s.panel.move_to(next.0, next.1); }
            }
            // Boutons physiques : l'un ou l'autre, selon que la souris est inversée ou non.
            let held = [VK_LBUTTON, VK_RBUTTON].iter().any(|k| unsafe { GetAsyncKeyState(k.0 as i32) } < 0);
            if up || !held {
                drag = None;
                unsafe { let _ = ReleaseCapture(); }
                if s.at == at {
                    if let Some(url) = s.view.link_at(x, y).map(str::to_owned) { if let Err(e) = buadive_core::halt::by_hand(|| crate::AppCatalog::open_url(&url)) { tracing::warn!("{e:#}"); } }
                } else {
                    let (m, (w, h)) = (s.view.margin(), s.view.size());
                    let middle = (s.at.0 + w / 2, s.at.1 + h / 2);
                    if let Some(screen) = monitor_at(middle.0, middle.1) {
                        let p = keep_inside(screen, (w - 2 * m, h - 2 * m), (s.at.0 + m, s.at.1 + m));
                        s.home = (p.0 + (w - 2 * m) / 2, p.1);
                        let _ = std::fs::write(place_file(), format!("{},{}", s.home.0, s.home.1));
                        s.screen = screen;
                        s.at = (p.0 - m, p.1 - m);
                        let was = s.view.tone();
                        s.look_behind(Some(was));
                    }
                    dirty = true;
                }
            }
        }
        // Tant que la souris est dessus, elle reste.
        if over && let Some(end) = &mut s.end { *end = (*end).max(now + Duration::from_secs(2)); }
        if !crate::input::is_synthetic_escape_active() && escape_down() { close = true; }
        if close { dismissed = s.end.is_none(); }
        if close || s.end.is_some_and(|end| now >= end) { s.leaving.get_or_insert(now); }
        // Un élément vient d'être montré dessous : elle s'écarte, puis revient.
        if drag.is_none() && s.leaving.is_none() && s.painted > 0. && avoided().1 != s.aside {
            let was = s.at;
            s.settle();
            if s.at != was { let tone = s.view.tone(); s.look_behind(Some(tone)); dirty = true; }
        }
        if drag.is_none() && s.leaving.is_none() && s.toned.elapsed() >= RECHECK && s.panel.hidden_from_capture() { let was = s.view.tone(); dirty |= s.look_behind(Some(was)); }
        let come = (now.saturating_duration_since(s.since).as_secs_f32() / IN).clamp(0.12, 1.);
        let opacity = s.leaving.map_or(come, |t| come * (1. - now.saturating_duration_since(t).as_secs_f32() / OUT.as_secs_f32()).max(0.));
        if opacity <= 0. { shown = None; continue; }
        if dirty || s.painted == 0. || s.view.lively(s.drawn) { s.draw(now, opacity); } else if opacity != s.painted { s.panel.fade(opacity); s.painted = opacity; }
    }
}
