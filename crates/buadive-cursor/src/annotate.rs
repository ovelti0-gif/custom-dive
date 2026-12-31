//! Ce qui est montré à l'écran : surligneur jaune derrière les lettres, cadre et flèche bleus, étapes numérotées,
//! reste de la fenêtre assombri. Les clics passent au travers. La marque suit son élément ou s'efface.
mod draw;
mod follow;
mod ink;
mod labels;
mod lines;
pub use ink::Ink;
pub use lines::Letters;
use crate::panel::{monitor_at, pump_messages, scale_at, Panel};
use anyhow::{anyhow, Result};
use draw::Scene;
use serde::{Deserialize, Serialize};
use std::sync::{mpsc, OnceLock};
use std::time::{Duration, Instant};
use tiny_skia::{PathBuilder, Pixmap};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum AnnotationItem {
    #[serde(alias = "rect")]
    Box {
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        #[serde(default)]
        color: Option<String>,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        fill_alpha: Option<u8>,
    },
    #[serde(alias = "oval", alias = "ellipse")]
    Circle {
        cx: i32,
        cy: i32,
        rx: i32,
        #[serde(default)]
        ry: Option<i32>,
        #[serde(default)]
        color: Option<String>,
        #[serde(default)]
        label: Option<String>,
    },
    Arrow {
        from_x: i32,
        from_y: i32,
        to_x: i32,
        to_y: i32,
        #[serde(default)]
        color: Option<String>,
        #[serde(default)]
        label: Option<String>,
    },
    #[serde(alias = "polyline", alias = "stroke", alias = "freehand")]
    Line {
        points: Vec<(i32, i32)>,
        #[serde(default)]
        color: Option<String>,
        #[serde(default)]
        width: Option<f32>,
    },
    #[serde(alias = "text", alias = "callout")]
    Label {
        x: i32,
        y: i32,
        text: String,
        #[serde(default)]
        color: Option<String>,
    },
    /// Coup de surligneur jaune sur un texte. `lines` : une bande par ligne, trouvée toute seule si elle manque.
    #[serde(alias = "highlight", alias = "highlighter")]
    Marker {
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        #[serde(default)]
        color: Option<String>,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        lines: Vec<(i32, i32, i32, i32)>,
        /// Posé sur un fond sombre.
        #[serde(default)]
        dark: bool,
        /// Les lettres dessous, lues à l'écran, jamais enregistrées.
        #[serde(skip)]
        letters: Option<std::sync::Arc<Letters>>,
    },
    /// Étape numérotée. `number` à 0 : la place dans la liste.
    Step {
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        #[serde(default)]
        number: u32,
        #[serde(default)]
        label: Option<String>,
    },
    /// Le reste de la fenêtre s'assombrit autour de cette zone.
    #[serde(alias = "dim", alias = "focus")]
    Spotlight {
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        #[serde(default)]
        label: Option<String>,
    },
}

pub(crate) type Area = (i32, i32, i32, i32);

impl AnnotationItem {
    /// Une boîte prend le style demandé : surligneur, étape, projecteur, cercle. Le reste ne change pas.
    pub fn styled(self, kind: &str) -> Self {
        let Self::Box { x, y, width, height, color, label, fill_alpha } = self else { return self };
        match kind.trim().to_ascii_lowercase().as_str() {
            "marker" | "highlight" | "highlighter" | "underline" => Self::Marker { x, y, width, height, color, label, lines: Vec::new(), dark: false, letters: None },
            "step" | "steps" | "number" => Self::Step { x, y, width, height, number: 0, label },
            "spotlight" | "dim" | "focus" => Self::Spotlight { x, y, width, height, label },
            _ => Self::Box { x, y, width, height, color, label, fill_alpha },
        }
    }

    /// Ce qui est montré, à ne jamais recouvrir : gauche, haut, droite, bas.
    pub(crate) fn area(&self) -> Option<Area> {
        match self {
            Self::Box { x, y, width, height, .. } | Self::Marker { x, y, width, height, .. }
            | Self::Step { x, y, width, height, .. } | Self::Spotlight { x, y, width, height, .. } => Some((*x, *y, x + (*width).max(6), y + (*height).max(6))),
            Self::Circle { cx, cy, rx, ry, .. } => { let (a, b) = (rx.abs().max(6), ry.unwrap_or(*rx).abs().max(6)); Some((cx - a, cy - b, cx + a, cy + b)) }
            Self::Arrow { to_x, to_y, .. } => Some((to_x - 24, to_y - 14, to_x + 24, to_y + 14)),
            Self::Line { .. } | Self::Label { .. } => None,
        }
    }

    pub fn shift(&mut self, dx: i32, dy: i32) {
        match self {
            Self::Marker { x, y, lines, letters, .. } => { if let Some(l) = letters { *l = l.moved(dx, dy).into(); } *x += dx; *y += dy; for l in lines { l.0 += dx; l.1 += dy; } }
            Self::Box { x, y, .. } | Self::Step { x, y, .. } | Self::Spotlight { x, y, .. } | Self::Label { x, y, .. } => { *x += dx; *y += dy; }
            Self::Circle { cx, cy, .. } => { *cx += dx; *cy += dy; }
            Self::Arrow { from_x, from_y, to_x, to_y, .. } => { *from_x += dx; *to_x += dx; *from_y += dy; *to_y += dy; }
            Self::Line { points, .. } => for p in points { p.0 += dx; p.1 += dy; },
        }
    }
}

enum Order {
    Show { items: Vec<AnnotationItem>, duration_ms: u64, append: bool, ink: Vec<Ink> },
    Clear,
}

static OVERLAY: OnceLock<mpsc::Sender<Order>> = OnceLock::new();
const FADE: Duration = Duration::from_millis(180);

fn overlay_tx() -> Result<&'static mpsc::Sender<Order>> {
    if let Some(tx) = OVERLAY.get() { return Ok(tx); }
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new().name("marks".into()).spawn(move || run(rx))?;
    let _ = OVERLAY.set(tx);
    OVERLAY.get().ok_or_else(|| anyhow!("failed to initialize screen annotation overlay"))
}

/// Draws click-through marks over the user's screen without stealing focus or blocking input.
/// `duration_ms == 0` persists until `clear_screen_annotations()` or until the target leaves.
pub fn show_screen_annotations(items: Vec<AnnotationItem>, duration_ms: u64, append: bool) -> Result<usize> {
    show_with_pointer(items, duration_ms, append, None, 0)
}

/// With a pointer, its tip traces the marks in order. Without one they draw themselves.
/// Numbered controls and large groups appear at once so they remain usable.
pub fn show_with_pointer(
    mut items: Vec<AnnotationItem>, duration_ms: u64, append: bool,
    cursor: Option<&crate::CursorAnimator>, glide_ms: u64,
) -> Result<usize> {
    if items.is_empty() { return Err(anyhow!("annotate_screen requires at least one annotation item")); }
    let count = items.len();
    let tx = overlay_tx()?;
    fit_markers(&mut items);
    let now = Instant::now();
    let moving = crate::answer::system_animates();
    // Une marque : la pointe la trace. Plusieurs : elles se tracent ensemble, la pointe suit la première.
    let mut ink = Vec::new();
    if let Some(c) = cursor {
        match Ink::new(&items[0], now, glide_ms).filter(|_| count <= labels::CROWD && moving) {
            Some(first) => { c.trace(vec![first.clone()]); if count == 1 { ink = vec![first]; } }
            None => c.hide(),
        }
    }
    if ink.is_empty() && moving && count <= labels::CROWD { ink = Ink::chorus(&items, now); }
    tx.send(Order::Show { ink, items, duration_ms, append }).map_err(|_| anyhow!("screen annotation overlay channel closed"))?;
    Ok(count)
}

/// Le surligneur suit les vraies lignes de texte.
fn fit_markers(items: &mut [AnnotationItem]) {
    for item in items.iter_mut().take(6) {
        let AnnotationItem::Marker { x, y, width, height, lines, dark, letters, .. } = item else { continue };
        if !lines.is_empty() || *width < 8 || *height < 6 || *width > 4000 || *height > 1600 { continue; }
        let k = scale_at(*x + *width / 2, *y + *height / 2);
        if cfg!(windows) && let Ok(p) = crate::screenshot::capture_exact(*x, *y, *width, *height) {
            *dark = lines::dark(&p);
            *letters = Letters::read(&p, (*x, *y, *width, *height)).map(Into::into);
            *lines = lines::find(&p, *width as usize, *height as usize, k).into_iter().map(|l| (l.0 + *x, l.1 + *y, l.2, l.3)).collect();
        }
        if lines.is_empty() { *lines = lines::guess(*x, *y, *width, *height, k); }
    }
}

/// Immediately fades and clears all active on-screen annotations.
pub fn clear_screen_annotations() -> Result<()> {
    if let Some(tx) = OVERLAY.get() { let _ = tx.send(Order::Clear); }
    Ok(())
}

fn scene(items: &[AnnotationItem]) -> Scene {
    let k = items.iter().find_map(AnnotationItem::area).map_or(1., |a| scale_at((a.0 + a.2) / 2, (a.1 + a.3) / 2));
    // Les étiquettes évitent ce qui est écrit autour.
    let paper = if cfg!(windows) { labels::around(items, k).and_then(|a| Some(labels::Paper::read(&crate::screenshot::capture_exact(a.0, a.1, a.2, a.3).ok()?, a))) } else { None };
    Scene::new(items.to_vec(), k, paper.as_ref())
}

/// Reveal the current stroke while retaining completed marks, including earlier appends.
pub fn annotation_frame(items: &[AnnotationItem], strokes: &[Ink], now: Instant) -> Option<(i32, i32, Pixmap)> {
    scene(items).frame(strokes, now)
}

/// Ce qui est à l'écran en ce moment.
struct Shown {
    scene: Scene,
    strokes: Vec<Ink>,
    /// Image finie, et de combien elle a glissé depuis.
    still: Option<(i32, i32, Pixmap)>,
    slide: (i32, i32),
    ends: Option<Instant>,
    leaving: Option<Instant>,
    #[cfg(windows)]
    follow: Vec<Option<follow::Follow>>,
    veil: Option<(Instant, Area)>,
    /// Dernière opacité donnée au voile.
    veiled: f32,
    looked: Instant,
    hurry: Instant,
}

struct Windows { marks: Panel, veil: Option<Panel>, visible: bool }

/// Une petite pause au rythme de l'écran.
fn next_frame() {
    #[cfg(windows)]
    unsafe { if windows::Win32::Graphics::Dwm::DwmFlush().is_ok() { return; } }
    std::thread::sleep(Duration::from_millis(14));
}

fn run(rx: mpsc::Receiver<Order>) {
    let mut windows: Option<Windows> = None;
    let mut shown: Option<Shown> = None;
    loop {
        let now = Instant::now();
        let order = if shown.is_none() {
            // Rien à montrer : aucune fenêtre sous Windows, aucun réveil.
            if cfg!(windows) { windows = None; }
            match rx.recv() { Ok(o) => Some(o), Err(_) => return }
        } else {
            let s = shown.as_ref().unwrap();
            let lively = !s.strokes.is_empty() || s.leaving.is_some() || s.ends.is_some_and(|e| now >= e) || s.veil.is_some_and(|(t, _)| now < t + FADE);
            let wait = if lively { 0 } else if now < s.hurry { 12 } else { 66 };
            match rx.recv_timeout(Duration::from_millis(wait)) { Ok(o) => Some(o), Err(mpsc::RecvTimeoutError::Timeout) => { if lively { next_frame(); } None } Err(_) => return }
        };
        pump_messages();
        let now = Instant::now();
        match order {
            Some(Order::Show { items: added, duration_ms, append, ink }) => {
                let mut all = match shown.take() { Some(s) if append && s.leaving.is_none() => s.items(), _ => Vec::new() };
                all.extend(added);
                if windows.is_none() {
                    match Panel::new("CustomDiveMarks", concat!(buadive_core::product!(), " Screen Annotations")) {
                        Ok(marks) => windows = Some(Windows { marks, veil: None, visible: false }),
                        Err(e) => { tracing::warn!("Marques indisponibles : {e:#}"); continue; }
                    }
                }
                let w = windows.as_mut().unwrap();
                let scene = scene(&all);
                // Éviter d'envoyer sans cesse une image de tout le bureau.
                let strokes = if scene.size() > 2_400_000 { Vec::new() } else { ink };
                let end = strokes.iter().map(Ink::end).max().unwrap_or(now);
                #[cfg(windows)]
                let follow = {
                    let pixels = w.marks.hidden_from_capture();
                    // Beaucoup de repères : un seul suivi, pour la fenêtre entière.
                    let mut one = false;
                    all.iter().map(|i| { if one { return None; } one = all.len() > labels::CROWD; i.area().and_then(|a| follow::Follow::new(a, pixels)) }).collect::<Vec<_>>()
                };
                let veil = scene.has_spotlight().then(|| veil_area(&all)).flatten().map(|a| (now, a));
                if let Some((_, a)) = veil {
                    if w.veil.is_none() { w.veil = Panel::new("CustomDiveVeil", concat!(buadive_core::product!(), " Screen Annotations")).ok(); }
                    if let (Some(p), Some((x, y, pix))) = (&w.veil, scene.veil(a)) { p.present(x, y, &pix, if cfg!(windows) { 0. } else { 1. }); p.raise(); p.set_visible(true); }
                    // Les marques repassent devant le voile.
                    w.visible = false;
                } else { w.veil = None; }
                let s = Shown {
                    strokes, still: None, slide: (0, 0), leaving: None, veil, veiled: 0., looked: now, hurry: now, scene,
                    ends: (duration_ms != 0).then(|| end + Duration::from_millis(duration_ms.clamp(500, 120_000))),
                    #[cfg(windows)] follow,
                };
                s.reserve();
                shown = Some(s);
            }
            Some(Order::Clear) => if let Some(s) = &mut shown { s.leaving.get_or_insert(now); },
            None => {}
        }
        let (Some(s), Some(w)) = (&mut shown, &mut windows) else { continue };
        if s.ends.is_some_and(|e| now >= e) { s.leaving.get_or_insert(now); }
        #[cfg(windows)]
        s.watch(now);
        let opacity = s.leaving.map_or(1., |t| 1. - now.saturating_duration_since(t).as_secs_f32() / FADE.as_secs_f32()).clamp(0., 1.);
        if opacity <= 0. {
            w.marks.set_visible(false);
            if let Some(v) = &w.veil { v.set_visible(false); }
            w.visible = false;
            crate::answer::avoid(Vec::new());
            shown = None;
            continue;
        }
        if let (Some((born, _)), Some(v)) = (s.veil, &w.veil) {
            let come = (now.saturating_duration_since(born).as_secs_f32() / FADE.as_secs_f32()).min(1.);
            #[cfg(windows)]
            if come * opacity != s.veiled { s.veiled = come * opacity; v.fade(s.veiled); }
            #[cfg(not(windows))]
            let _ = (come, v);
        }
        let drawing = !s.strokes.is_empty();
        if drawing || s.still.is_none() {
            let frame = s.scene.frame(&s.strokes, now);
            if s.strokes.iter().map(Ink::end).max().is_none_or(|e| now >= e + draw::LABEL_IN) { s.strokes.clear(); }
            let Some((x, y, pix)) = frame else { shown = None; continue };
            w.marks.present(x, y, &pix, opacity);
            s.still = Some((x, y, pix));
            s.slide = (0, 0);
        } else if let Some((x, y, _pix)) = &s.still {
            #[cfg(windows)]
            { if opacity < 1. { w.marks.fade(opacity); } else if s.slide != (0, 0) { w.marks.move_to(x + s.slide.0, y + s.slide.1); } }
            #[cfg(not(windows))]
            if opacity < 1. { w.marks.present(*x, *y, _pix, opacity); }
        }
        if !w.visible { w.marks.raise(); w.marks.set_visible(true); w.visible = true; }
    }
}

/// La fenêtre qui contient ce qui est montré, sinon l'écran.
fn veil_area(items: &[AnnotationItem]) -> Option<Area> {
    let a = items.iter().find(|i| matches!(i, AnnotationItem::Spotlight { .. }))?.area()?;
    let (x, y) = ((a.0 + a.2) / 2, (a.1 + a.3) / 2);
    let screen = monitor_at(x, y)?;
    #[cfg(windows)]
    if let Some((l, t, w, h)) = crate::lens::root_at(x, y).and_then(crate::desk::area_of) {
        let cut = (l.max(screen.0), t.max(screen.1), (l + w).min(screen.2), (t + h).min(screen.3));
        if cut.2 - cut.0 > 200 && cut.3 - cut.1 > 120 { return Some(cut); }
    }
    Some(screen)
}

impl Shown {
    /// Les marques, là où elles sont vraiment après un glissement.
    fn items(mut self) -> Vec<AnnotationItem> {
        for i in &mut self.scene.items { i.shift(self.slide.0, self.slide.1); }
        self.scene.items
    }

    /// La réponse à l'écran s'écarte de ce qui est montré et de son étiquette.
    fn reserve(&self) {
        let areas = self.scene.items.iter().filter_map(AnnotationItem::area).chain(self.scene.labels.iter().flatten().map(|l| l.area())).take(16).map(|a| (a.0 + self.slide.0, a.1 + self.slide.1, a.2 + self.slide.0, a.3 + self.slide.1)).collect();
        crate::answer::avoid(areas);
    }

    #[cfg(windows)]
    fn watch(&mut self, now: Instant) {
        // Pendant le tracé et l'effacement, rien ne bouge.
        if self.leaving.is_some() || !self.strokes.is_empty() { return; }
        let pace = if now < self.hurry { 10 } else { 60 };
        if now.saturating_duration_since(self.looked) < Duration::from_millis(pace) { return; }
        self.looked = now;
        let seen: Vec<Option<follow::Seen>> = self.follow.iter_mut().map(|f| f.as_mut().map(follow::Follow::look)).collect();
        if seen.iter().flatten().any(|s| *s == follow::Seen::Lost) { self.leaving = Some(now); return; }
        let moves: Vec<(i32, i32)> = seen.iter().flatten().map(|s| if let follow::Seen::Moved(x, y) = s { (*x, *y) } else { (0, 0) }).collect();
        if moves.iter().all(|m| *m == (0, 0)) { return; }
        self.hurry = now + Duration::from_millis(500);
        // Un voile suit mal : il s'efface.
        if self.veil.is_some() { self.leaving = Some(now); return; }
        let first = moves[0];
        if moves.iter().all(|m| *m == first) {
            self.slide.0 += first.0; self.slide.1 += first.1;
        } else {
            // Chacune de son côté. Une étiquette ou une flèche sans suivi va avec la marque d'avant.
            let mut last = first;
            let slide = self.slide;
            let mut items = std::mem::take(&mut self.scene.items);
            for (item, s) in items.iter_mut().zip(&seen) {
                if let Some(s) = s { last = if let follow::Seen::Moved(x, y) = s { (*x, *y) } else { (0, 0) }; }
                item.shift(slide.0 + last.0, slide.1 + last.1);
            }
            self.scene = scene(&items);
            self.still = None;
        }
        self.reserve();
    }
}

/// Image de contrôle : une page d'essai avec toutes les marques.
pub fn preview(path: &str) -> Result<()> {
    let item = AnnotationItem::Box { x: 150, y: 180, width: 268, height: 36, label: Some("Quarterly report.pdf".into()), color: None, fill_alpha: None };
    let (_, _, pm) = annotation_frame(&[item], &[], Instant::now()).ok_or_else(|| anyhow!("No annotation"))?;
    pm.save_png(path)?;
    Ok(())
}

/// Pour les images de contrôle : marques et voile posés sur `back`, `at` secondes après le début.
pub fn compose(back: &mut Pixmap, items: &[AnnotationItem], k: f32, at: f32) {
    let start = Instant::now();
    let mut items = items.to_vec();
    for i in &mut items {
        let AnnotationItem::Marker { x, y, width, height, lines, dark, letters, .. } = i else { continue };
        let (bw, bgra) = (back.width() as usize, back.data());
        let mut cut = Vec::with_capacity((*width * *height * 4) as usize);
        for row in *y as usize..(*y + *height) as usize { cut.extend_from_slice(&bgra[(row * bw + *x as usize) * 4..(row * bw + (*x + *width) as usize) * 4]); }
        *dark = lines::dark(&cut);
        *letters = Letters::read(&cut, (*x, *y, *width, *height)).map(Into::into);
        *lines = lines::find(&cut, *width as usize, *height as usize, k).into_iter().map(|l| (l.0 + *x, l.1 + *y, l.2, l.3)).collect();
    }
    let strokes = Ink::chorus(&items, start);
    let paper = labels::Paper::read(&back.data().chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], p[3]]).collect::<Vec<_>>(), (0, 0, back.width() as i32, back.height() as i32));
    let mut scene = Scene::new(items, k, Some(&paper));
    let paint = |o| tiny_skia::PixmapPaint { opacity: o, ..Default::default() };
    if scene.has_spotlight() && let Some((x, y, p)) = scene.veil((0, 0, back.width() as i32, back.height() as i32)) { back.draw_pixmap(x, y, p.as_ref(), &paint((at / 0.18).min(1.)), Default::default(), None); }
    if let Some((x, y, p)) = scene.frame(&strokes, start + Duration::from_secs_f32(at)) { back.draw_pixmap(x, y, p.as_ref(), &paint(1.), Default::default(), None); }
}

pub fn compute_bounds(items: &[AnnotationItem]) -> Option<(i32, i32, i32, i32)> {
    scene(items).bounds().map(|b| (b.0, b.1, b.2 - b.0, b.3 - b.1))
}

/// La couleur demandée, sinon `usual`. Le jaune est celui du surligneur, le bleu celui du logo.
pub fn parse_color(name: Option<&str>, usual: (u8, u8, u8)) -> (u8, u8, u8) {
    let Some(raw) = name.map(str::trim).filter(|s| !s.is_empty()) else {
        return usual;
    };
    if let Some(hex) = raw.strip_prefix('#') {
        if hex.len() == 6 && hex.is_ascii() {
            if let (Ok(r), Ok(g), Ok(b)) = (
                u8::from_str_radix(&hex[0..2], 16),
                u8::from_str_radix(&hex[2..4], 16),
                u8::from_str_radix(&hex[4..6], 16),
            ) {
                return (r, g, b);
            }
        }
    }
    match raw.to_ascii_lowercase().as_str() {
        "green" | "lime" | "emerald" => (34, 197, 94),
        "yellow" | "amber" | "gold" => draw::MARKER,
        "orange" => (0xFF, 0x8A, 0x1F),
        "red" | "crimson" => (239, 68, 68),
        "pink" | "magenta" | "rose" => (236, 72, 153),
        "purple" | "violet" => (140, 76, 245),
        "white" => (248, 250, 252),
        "blue" => draw::ACCENT,
        "cyan" | "sky" => (56, 189, 248),
        _ => usual,
    }
}

fn rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let r = r.min(w * 0.5).min(h * 0.5);
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.quad_to(x + w, y, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.quad_to(x + w, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.quad_to(x, y + h, x, y + h - r);
    pb.line_to(x, y + r);
    pb.quad_to(x, y, x + r, y);
    pb.close();
    pb.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_kinds() -> Vec<AnnotationItem> {
        serde_json::from_str(r##"[
            {"type":"box","x":400,"y":300,"width":240,"height":36,"label":"setup.exe est ici"},
            {"type":"arrow","from_x":320,"from_y":250,"to_x":400,"to_y":315,"color":"#FF6B6B"},
            {"type":"circle","cx":520,"cy":418,"rx":40,"ry":22,"color":"yellow"},
            {"type":"highlight","x":400,"y":500,"width":300,"height":30},
            {"type":"step","x":700,"y":300,"width":90,"height":30,"label":"Puis ici"},
            {"type":"spotlight","x":700,"y":500,"width":90,"height":30},
            {"type":"label","x":10,"y":10,"text":"Bonjour"}]"##).unwrap()
    }

    #[test]
    fn every_mark_is_read_drawn_and_inside_its_surface() {
        let items = all_kinds();
        assert!(matches!(items[3], AnnotationItem::Marker { .. }));
        let (x, y, w, h) = compute_bounds(&items).unwrap();
        assert!(x < 10 && y < 10 && x + w > 790 && y + h > 530);
        let (_, _, pix) = annotation_frame(&items, &[], Instant::now()).unwrap();
        let (pw, ph) = (pix.width() as usize, pix.height() as usize);
        assert!(pix.data().iter().any(|b| *b > 0));
        // Rien n'est coupé au bord.
        let clear = |x: usize, y: usize| pix.data()[(y * pw + x) * 4 + 3] < 12;
        assert!((0..pw).all(|x| clear(x, 0) && clear(x, ph - 1)) && (0..ph).all(|y| clear(0, y) && clear(pw - 1, y)));
        assert_eq!(parse_color(Some("#FF6B6B"), (0, 0, 0)), (255, 107, 107));
        assert_eq!(parse_color(None, draw::ACCENT), draw::ACCENT);
    }

    #[test]
    fn the_marker_grows_from_left_to_right_and_stops_exactly() {
        let items = [AnnotationItem::Marker { x: 100, y: 100, width: 200, height: 24, color: None, label: None, lines: Vec::new(), dark: false, letters: None }];
        let now = Instant::now();
        let ink = Ink::chorus(&items, now);
        let right = |at: Instant| {
            let (x, _, p) = annotation_frame(&items, &ink, at).unwrap();
            let w = p.width() as usize;
            p.data().chunks_exact(4).enumerate().filter(|(_, c)| c[3] > 40).map(|(i, _)| (i % w) as i32 + x).max().unwrap_or(0)
        };
        let (a, b, end) = (right(now + ink[0].duration / 4), right(now + ink[0].duration / 2), right(ink[0].end()));
        assert!(a > 100 && a < b && b < end && (298..=306).contains(&end), "{a} {b} {end}");
        let last = annotation_frame(&items, &ink, ink[0].end() + draw::LABEL_IN).unwrap().2;
        assert!(last.data() == annotation_frame(&items, &[], now).unwrap().2.data());
    }

    #[test]
    fn the_text_under_the_marker_stays_readable() {
        let items = [AnnotationItem::Marker { x: 20, y: 20, width: 200, height: 24, color: None, label: None, lines: Vec::new(), dark: false, letters: None }];
        for (page, ink) in [([255u8; 4], [30u8, 30, 30, 255]), ([28, 28, 30, 255], [235, 235, 235, 255])] {
            let mut back = Pixmap::new(260, 70).unwrap();
            for (i, p) in back.data_mut().chunks_exact_mut(4).enumerate() { p.copy_from_slice(if i % 260 % 9 < 3 { &ink } else { &page }); }
            // Avec les lettres lues à l'écran, puis sans.
            for known in [true, false] {
            let mut back = back.clone();
            if known { compose(&mut back, &items, 1., 5.); } else {
                let mut plain = items.to_vec();
                if let AnnotationItem::Marker { dark, .. } = &mut plain[0] { *dark = page[0] < 100; }
                let (x, y, p) = annotation_frame(&plain, &[], Instant::now()).unwrap();
                back.draw_pixmap(x, y, p.as_ref(), &Default::default(), Default::default(), None);
            }
            let lum = |x: usize| { let p = &back.data()[(30 * 260 + x) * 4..]; let f = |v: u8| (v as f32 / 255.).powf(2.2); 0.2126 * f(p[0]) + 0.7152 * f(p[1]) + 0.0722 * f(p[2]) };
            let (a, b) = (lum(9 * 9 + 1), lum(9 * 9 + 6));
            let contrast = (a.max(b) + 0.05) / (a.min(b) + 0.05);
            assert!(contrast > if known && page[0] > 100 { 9. } else { 4.5 }, "{contrast}");
            }
        }
    }

    #[test]
    fn the_veil_leaves_the_target_untouched() {
        let s = Scene::new(vec![AnnotationItem::Spotlight { x: 300, y: 200, width: 100, height: 40, label: None }], 1., None);
        let (_, _, p) = s.veil((100, 100, 900, 700)).unwrap();
        let a = |x: usize, y: usize| p.data()[(y * 800 + x) * 4 + 3];
        assert_eq!((a(200, 100), a(250, 120)), (0, 0));
        assert!(a(5, 5) > 100 && a(700, 500) > 100);
    }

    #[test]
    fn a_box_takes_the_style_asked_for_and_moves_whole() {
        let b = || AnnotationItem::Box { x: 1, y: 2, width: 30, height: 40, color: None, label: Some("a".into()), fill_alpha: None };
        assert!(matches!(b().styled("highlight"), AnnotationItem::Marker { .. }) && matches!(b().styled("step"), AnnotationItem::Step { .. }) && matches!(b().styled("dim"), AnnotationItem::Spotlight { .. }) && matches!(b().styled("box"), AnnotationItem::Box { .. }));
        for mut i in all_kinds() { let was = i.area(); i.shift(5, -7); assert_eq!(i.area(), was.map(|a| (a.0 + 5, a.1 - 7, a.2 + 5, a.3 - 7))); }
    }
}
