//! Déplacer l'encoche à la souris : on la prend, on la pose. Un clic sans bouger reste un clic.
use super::NotchWindowState;
use buadive_core::place::{self, Bounds, Spot};

/// En dessous, la main a tremblé pendant un clic.
const SLACK: i32 = 7;
#[derive(Debug, Clone, Copy)]
pub struct Drag { /// La souris au moment de l'appui, à l'écran.
    from: (i32, i32), /// Le coin de l'encoche à ce moment-là.
    corner: (i32, i32), pub moving: bool }
impl Drag {
    pub fn new(mouse: (i32, i32), corner: (i32, i32)) -> Self { Self { from: mouse, corner, moving: false } }
    /// Le nouveau coin, dès que c'est un vrai déplacement.
    pub fn to(&mut self, mouse: (i32, i32)) -> Option<(i32, i32)> {
        let d = (mouse.0 - self.from.0, mouse.1 - self.from.1);
        self.moving |= d.0.abs().max(d.1.abs()) >= SLACK;
        self.moving.then_some((self.corner.0 + d.0, self.corner.1 + d.1))
    }
}
/// La place choisie pour cet écran.
pub fn spot(st: &NotchWindowState, b: Bounds) -> Option<Spot> { st.moving.or_else(|| st.shared.config.read().notch_spots.get(&place::key(b)).copied()) }
/// Retient la place, ou l'oublie quand elle est revenue en haut au milieu.
pub fn keep(st: &NotchWindowState, b: Bounds, spot: Option<Spot>) {
    let saved = {
        let mut cfg = st.shared.config.write();
        match spot { Some(s) => { cfg.notch_spots.insert(place::key(b), s); } None => { cfg.notch_spots.remove(&place::key(b)); } }
        cfg.save()
    };
    if let Err(e) = saved { tracing::warn!("Notch place not saved: {e:#}"); }
}

#[test]
fn a_shaky_click_does_not_move_the_notch() {
    let mut d = Drag::new((100, 10), (80, 0));
    assert_eq!(d.to((104, 12)), None);
    assert_eq!(d.to((140, 60)), Some((120, 50)));
    // Une fois partie, elle suit même les petits gestes.
    assert_eq!(d.to((101, 10)), Some((81, 0)));
}
