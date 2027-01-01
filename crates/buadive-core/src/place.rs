//! La place de l'encoche : une par écran, choisie à la souris ou à la voix. En parts de l'espace libre, pour rester
//! juste si la taille de l'écran ou de l'encoche change : 0 à gauche ou en haut, 1 à droite ou en bas.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Ce qu'on peut dire : « mets-toi en bas à droite ».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Corner { TopLeft, Top, TopRight, Left, Right, BottomLeft, Bottom, BottomRight }
impl Corner {
    /// `None` : la place d'origine, collée en haut au milieu.
    pub fn spot(self) -> Option<Spot> {
        let s = |x, y| Some(Spot { x, y });
        match self { Corner::TopLeft => s(0.01, 0.015), Corner::Top => None, Corner::TopRight => s(0.99, 0.015), Corner::Left => s(0.01, 0.5), Corner::Right => s(0.99, 0.5), Corner::BottomLeft => s(0.01, 0.985), Corner::Bottom => s(0.5, 0.985), Corner::BottomRight => s(0.99, 0.985) }
    }
}
/// Verbes, lieux, place. Sans apostrophe ni accent, comme `app_command`.
pub const VERBS: &[&str] = &["mets toi", "met toi", "te mettre", "place toi", "deplace toi", "decale toi", "bouge toi", "range toi", "va te mettre", "remets toi", "move yourself", "put yourself", "move", "go", "sit", "go sit", "move the notch", "put the notch", "deplace lencoche", "mets lencoche", "mets le rond", "deplace le rond"];
pub const PLACES: &[(&str, Corner)] = &[
    ("en haut a gauche", Corner::TopLeft), ("en haut", Corner::Top), ("en haut au milieu", Corner::Top), ("a ta place", Corner::Top), ("a sa place", Corner::Top), ("au milieu en haut", Corner::Top), ("en haut a droite", Corner::TopRight), ("a gauche", Corner::Left), ("sur la gauche", Corner::Left), ("a droite", Corner::Right), ("sur la droite", Corner::Right),
    ("en bas a gauche", Corner::BottomLeft), ("en bas", Corner::Bottom), ("en bas au milieu", Corner::Bottom), ("en bas a droite", Corner::BottomRight),
    ("to the top left", Corner::TopLeft), ("in the top left", Corner::TopLeft), ("to the top", Corner::Top), ("at the top", Corner::Top), ("back where you were", Corner::Top), ("to the top right", Corner::TopRight), ("in the top right", Corner::TopRight), ("to the left", Corner::Left), ("on the left", Corner::Left), ("to the right", Corner::Right), ("on the right", Corner::Right),
    ("to the bottom left", Corner::BottomLeft), ("in the bottom left", Corner::BottomLeft), ("to the bottom", Corner::Bottom), ("at the bottom", Corner::Bottom), ("to the bottom right", Corner::BottomRight), ("in the bottom right", Corner::BottomRight),
];

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Spot { pub x: f32, pub y: f32 }
/// Gauche, haut, droite, bas.
pub type Bounds = (i32, i32, i32, i32);

/// Où poser une encoche de `w` sur `h`. Entière à l'écran quoi qu'il arrive ; en bas, elle s'ouvre vers le haut.
pub fn origin(b: Bounds, w: i32, h: i32, spot: Spot) -> (i32, i32) {
    let along = |from: i32, to: i32, size: i32, part: f32| from + ((to - from - size).max(0) as f32 * if part.is_finite() { part.clamp(0., 1.) } else { 0.5 }).round() as i32;
    (along(b.0, b.2, w, spot.x), along(b.1, b.3, h, spot.y))
}
/// La place pour ce coin haut gauche. Lâchée près du milieu en haut, elle se recolle à sa place d'origine.
pub fn dropped(b: Bounds, w: i32, h: i32, at: (i32, i32)) -> Option<Spot> {
    let part = |from: i32, to: i32, size: i32, v: i32| { let free = (to - from - size).max(1) as f32; ((v - from) as f32 / free).clamp(0., 1.) };
    let home = b.0 + (b.2 - b.0 - w) / 2;
    ((at.0 - home).abs() > 36 || at.1 - b.1 > 24).then(|| Spot { x: part(b.0, b.2, w, at.0), y: part(b.1, b.3, h, at.1) })
}
/// Un écran se reconnaît à sa taille et à sa place dans le bureau.
pub fn key(b: Bounds) -> String { format!("{}x{}@{},{}", b.2 - b.0, b.3 - b.1, b.0, b.1) }
pub type Spots = BTreeMap<String, Spot>;

#[cfg(test)]
mod tests {
    use super::*;
    const HD: Bounds = (0, 0, 1920, 1080);

    #[test]
    fn it_stays_whole_on_every_screen() {
        for b in [HD, (-1280, -200, 0, 824), (1920, 0, 5760, 2160), (0, 0, 300, 60)] {
            for (w, h) in [(166, 32), (900, 400)] {
                for c in [Corner::TopLeft, Corner::TopRight, Corner::Left, Corner::Right, Corner::BottomLeft, Corner::Bottom, Corner::BottomRight] {
                    let (x, y) = origin(b, w, h, c.spot().unwrap());
                    assert!(x >= b.0 && y >= b.1 && (x + w <= b.2 || w > b.2 - b.0) && (y + h <= b.3 || h > b.3 - b.1), "{b:?} {c:?} {w}x{h}: {x},{y}");
                }
            }
        }
        // En bas, elle grandit vers le haut : le bord bas ne bouge pas.
        let (small, big) = (origin(HD, 166, 32, Spot { x: 0.5, y: 1. }), origin(HD, 700, 300, Spot { x: 0.5, y: 1. }));
        assert_eq!((small.1 + 32, big.1 + 300), (1080, 1080));
        assert_eq!(origin(HD, 100, 100, Spot { x: f32::NAN, y: 9. }), (910, 980), "une valeur abîmée ne la perd pas");
    }
    #[test]
    fn a_drop_is_kept_exactly_and_the_top_centre_is_home() {
        let s = dropped(HD, 166, 32, (1500, 700)).unwrap();
        let (x, y) = origin(HD, 166, 32, s);
        assert!((x - 1500).abs() <= 1 && (y - 700).abs() <= 1);
        assert_eq!(dropped(HD, 166, 32, (877 + 20, 10)), None);
        assert_ne!(key(HD), key((1920, 0, 3840, 1080)));
    }
}
