//! Curseurs de couleur qui montrent ce que Sky range. Un décor : la vraie souris ne bouge pas.
use crate::panel::{pump_messages, Panel};
use crate::typography::{draw_text, inter, measure_text};
use std::time::{Duration, Instant};
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};

pub const NAMES: [&str; 4] = ["Azur", "Iris", "Jade", "Ambre"];
const COLOURS: [(u8, u8, u8); 4] = [(106, 166, 255), (177, 150, 255), (79, 211, 157), (255, 165, 98)];
const GLIDE: f32 = 0.55;
const STAY: f32 = 0.9;

fn hand(i: usize) -> Option<Pixmap> {
    let (r, g, b) = COLOURS[i % 4];
    let font = inter(true)?;
    let wide = measure_text(NAMES[i % 4], 13., Some(font));
    let mut pix = Pixmap::new((wide + 40.) as u32, 46)?;
    let mut paint = Paint { anti_alias: true, ..Default::default() };
    let mut arrow = PathBuilder::new();
    for (k, (x, y)) in [(2., 1.5), (20., 12.2), (12., 13.9), (7.7, 21.5)].into_iter().enumerate() { if k == 0 { arrow.move_to(x, y) } else { arrow.line_to(x, y) } }
    arrow.close();
    let arrow = arrow.finish()?;
    paint.set_color_rgba8(r, g, b, 255);
    pix.fill_path(&arrow, &paint, FillRule::Winding, Transform::identity(), None);
    let tag = PathBuilder::from_rect(tiny_skia::Rect::from_xywh(16., 20., wide + 18., 22.)?);
    pix.fill_path(&tag, &paint, FillRule::Winding, Transform::identity(), None);
    paint.set_color_rgba8(255, 255, 255, 255);
    pix.stroke_path(&arrow, &paint, &Stroke { width: 1.6, ..Default::default() }, Transform::identity(), None);
    draw_text(&mut pix, font, NAMES[i % 4], 13., 25, 36, (11, 12, 17));
    Some(pix)
}

/// Un curseur par place, du milieu de l'écran jusqu'à son carré. Ne bloque pas et ne prend pas le clavier.
pub fn show(from: (i32, i32), to: Vec<(i32, i32)>) {
    if to.is_empty() || to.len() > 4 { return; }
    let _ = std::thread::Builder::new().name("sky-hands".into()).stack_size(512 * 1024).spawn(move || {
        let hands: Vec<_> = to.iter().enumerate().filter_map(|(i, t)| Some((Panel::new("SkyHand", buadive_core::brand::NAME).ok()?, hand(i)?, *t))).collect();
        let start = Instant::now();
        for (p, ..) in &hands { p.set_visible(true); }
        loop {
            pump_messages();
            let t = start.elapsed().as_secs_f32();
            if t > GLIDE + STAY { break; }
            let k = 1. - (1. - (t / GLIDE).min(1.)).powi(3);
            let fade = ((GLIDE + STAY - t) / 0.25).clamp(0., 1.);
            for (p, pix, (x, y)) in &hands {
                p.present(from.0 + ((x - from.0) as f32 * k) as i32, from.1 + ((y - from.1) as f32 * k) as i32, pix, fade);
            }
            std::thread::sleep(Duration::from_millis(14));
        }
    });
}

/// Un curseur par fenêtre pendant un travail en parallèle. Chacun va là où sa branche agit, puis tous s'effacent.
pub struct Crew { tx: std::sync::mpsc::Sender<(usize, (i32, i32))> }

impl Crew {
    pub fn new(count: usize, from: (i32, i32)) -> Self {
        let (tx, rx) = std::sync::mpsc::channel::<(usize, (i32, i32))>();
        let count = count.min(4);
        let _ = std::thread::Builder::new().name("sky-crew".into()).stack_size(512 * 1024).spawn(move || {
            struct Hand { panel: Panel, pix: Pixmap, from: (f32, f32), to: (f32, f32), since: Option<Instant> }
            let mut hands: Vec<Hand> = (0..count).filter_map(|i| Some(Hand { panel: Panel::new("SkyHand", buadive_core::brand::NAME).ok()?, pix: hand(i)?, from: (from.0 as f32, from.1 as f32), to: (from.0 as f32, from.1 as f32), since: None })).collect();
            let mut open = true;
            let mut end: Option<Instant> = None;
            loop {
                pump_messages();
                let moving = hands.iter().any(|h| h.since.is_some_and(|s| s.elapsed().as_secs_f32() < CREW_GLIDE)) || end.is_some();
                // Rien ne bouge : le fil dort jusqu'au prochain déplacement.
                let next = rx.recv_timeout(Duration::from_millis(if moving { 14 } else { 120 }));
                match next {
                    Ok((i, to)) if open => if let Some(h) = hands.get_mut(i) {
                        let at = h.place();
                        if h.since.is_none() { h.panel.set_visible(true); }
                        (h.from, h.to, h.since) = (at, (to.0 as f32, to.1 as f32), Some(Instant::now()));
                    },
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) if open => { open = false; end = Some(Instant::now()); }
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => std::thread::sleep(Duration::from_millis(14)),
                    _ => {}
                }
                let fade = end.map_or(1., |e| 1. - (e.elapsed().as_secs_f32() - 0.5).max(0.) / 0.3);
                if fade <= 0. { return; }
                for h in hands.iter().filter(|h| h.since.is_some()) { let (x, y) = h.place(); h.panel.present(x as i32, y as i32, &h.pix, fade.min(1.)); }
            }
            impl Hand {
                fn place(&self) -> (f32, f32) {
                    let t = self.since.map_or(1., |s| (s.elapsed().as_secs_f32() / CREW_GLIDE).min(1.));
                    let k = 1. - (1. - t).powi(3);
                    (self.from.0 + (self.to.0 - self.from.0) * k, self.from.1 + (self.to.1 - self.from.1) * k)
                }
            }
        });
        Self { tx }
    }
    pub fn go(&self, hand: usize, to: (i32, i32)) { let _ = self.tx.send((hand, to)); }
}
const CREW_GLIDE: f32 = 0.28;
