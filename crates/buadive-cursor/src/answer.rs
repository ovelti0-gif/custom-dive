//! Ce que l'assistant répond, écrit sur l'écran : en silence, toujours au même endroit, déplaçable à la souris.
//! Il retient sa place, Échap ou la croix le ferme. Il ne suit jamais la souris et ne couvre pas ce qui est montré.
pub mod flow;
pub mod ink;
mod paint;
pub mod text;
pub mod tries;
pub mod view;
#[cfg(windows)]
mod window;

use buadive_core::config::AnswerStyle;
use parking_lot::Mutex;
use std::time::Duration;
pub use view::{Tone, View};
pub use tries::{hide_tries, show_tries};
#[cfg(windows)]
pub use window::{clear_caption, forget_place, show_caption, stream_caption};
#[cfg(windows)]
pub(crate) use window::{let_through, system_animates};
#[cfg(not(windows))]
pub(crate) fn system_animates() -> bool { true }

pub(crate) type Area = (i32, i32, i32, i32);

static STYLE: Mutex<AnswerStyle> = Mutex::new(AnswerStyle::Glass);
/// Appelé au démarrage et à chaque changement des réglages. La prochaine réponse le suit.
pub fn set_answer_style(style: AnswerStyle) { *STYLE.lock() = style; }
#[allow(dead_code)]
pub(crate) fn style() -> AnswerStyle { *STYLE.lock() }
/// Le style en place : celui qu'il a demandé, sinon l'un des trois d'origine.
#[allow(dead_code)]
pub(crate) fn bubble() -> buadive_core::style::Bubble { buadive_core::style::chosen().map_or_else(|| buadive_core::style::Bubble::of(style()), |l| l.bubble) }

/// Assez long pour lire, en comptant le temps de la remarquer.
pub fn reading_time(text: &str) -> Duration {
    Duration::from_millis((4500 + 380 * text.split_whitespace().count() as u64).clamp(6000, 60_000))
}

/// Ce qui est montré du doigt en ce moment (voir annotate.rs), et un compteur de changements.
static SHOWN: Mutex<(Vec<Area>, u64)> = Mutex::new((Vec::new(), 0));
pub(crate) fn avoid(areas: Vec<Area>) { let mut s = SHOWN.lock(); if s.0 != areas { *s = (areas, s.1 + 1); } }
#[allow(dead_code)]
pub(crate) fn avoided() -> (Vec<Area>, u64) { SHOWN.lock().clone() }

/// Milieu du haut de la réponse, d'après la place du style. Au centre sans choix.
#[allow(dead_code)]
fn home(at: Option<buadive_core::style::Place>, s: Area, w: i32, h: i32, air: i32) -> (i32, i32) {
    use buadive_core::style::Place::*;
    let (cx, cy) = ((s.0 + s.2) / 2, (s.1 + s.3 - h) / 2);
    match at { None | Some(Center) => (cx, cy), Some(Top) => (cx, s.1 + air), Some(Bottom) => (cx, s.3 - h - air), Some(Left) => (s.0 + w / 2 + air, cy), Some(Right) => (s.2 - w / 2 - air, cy) }
}

/// Garde toute la réponse dans l'écran (gauche, haut, droite, bas).
#[allow(dead_code)]
fn keep_inside((l, t, r, b): Area, (w, h): (i32, i32), (x, y): (i32, i32)) -> (i32, i32) { (x.min(r - w).max(l), y.min(b - h).max(t)) }

/// Sa place, sauf si elle couvre un élément montré : alors juste à côté, au plus près. `gap` : l'air à laisser.
#[allow(dead_code)]
fn place(screen: Area, size: (i32, i32), home: (i32, i32), shown: &[Area], gap: i32) -> (i32, i32) {
    let covers = |(x, y): (i32, i32)| shown.iter().map(|a| ((a.2 + gap).min(x + size.0) - (a.0 - gap).max(x)).max(0) as i64 * ((a.3 + gap).min(y + size.1) - (a.1 - gap).max(y)).max(0) as i64).sum::<i64>();
    let home = keep_inside(screen, size, home);
    if covers(home) == 0 { return home; }
    let sides = shown.iter().flat_map(|a| [(home.0, a.3 + gap), (home.0, a.1 - gap - size.1), (a.2 + gap, home.1), (a.0 - gap - size.0, home.1)]);
    sides.map(|p| keep_inside(screen, size, p)).min_by_key(|p| (covers(*p), (p.0 - home.0).abs() + (p.1 - home.1).abs())).unwrap_or(home)
}

#[test]
fn the_answer_keeps_its_place_and_steps_aside_for_what_is_shown() {
    let screen = (0, 0, 1920, 1080);
    assert_eq!(place(screen, (400, 100), (760, 490), &[], 16), (760, 490));
    assert_eq!(place(screen, (400, 100), (760, 490), &[(100, 100, 300, 140)], 16), (760, 490));
    let aside = place(screen, (400, 100), (760, 490), &[(800, 480, 1000, 520)], 16);
    assert_eq!(aside, (760, 536), "juste dessous");
    assert_eq!(keep_inside((-1920, 0, 0, 1080), (400, 100), (-2000, 1050)), (-1920, 980));
}
