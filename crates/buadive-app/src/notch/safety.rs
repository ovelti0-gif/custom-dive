//! Pendant une action : l'oreille reste ouverte aux mots d'arrêt, la main de l'utilisateur est surveillée,
//! et si le micro ne peut rien entendre, c'est dit à l'écran, avec l'autre moyen d'arrêter.
use buadive_core::halt::Why;
use crate::lang::tr;
use buadive_core::{AppConfig, SteeringHub};
use buadive_cursor::sentinel::{self, Sign};
use parking_lot::RwLock;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub fn start(hub: SteeringHub, config: Arc<RwLock<AppConfig>>) {
    sentinel::start(move |sign| match sign {
        Sign::EscapeTwice => if hub.busy() { hub.stop_everything(Why::Keyboard); },
        Sign::Mouse => if hub.task_active() && config.read().pause_on_mouse { hub.stop_everything(Why::Mouse); },
    });
}

/// Ce que l'encoche sait du micro.
#[derive(Clone, Copy)]
pub struct Ears { pub listening: bool, pub monitoring: bool, pub muted_by_us: bool, pub broken: bool }
#[derive(Default)]
pub struct Watch { busy_since: Option<Instant>, told: bool, watching: bool }
#[derive(Debug, PartialEq, Eq)]
pub enum Do { Nothing, /// Le micro n'entend rien : le dire une fois.
    Tell { broken: bool } }
impl Watch {
    pub fn tick(&mut self, busy: bool, ears: Ears, now: Instant) -> Do {
        if busy != self.watching { self.watching = busy; sentinel::watch(busy); }
        if !busy { (self.busy_since, self.told) = (None, false); return Do::Nothing; }
        let since = *self.busy_since.get_or_insert(now);
        // Le temps que l'oreille de garde s'ouvre.
        if self.told || ears.listening || ears.monitoring || now.saturating_duration_since(since) < Duration::from_secs(4) { return Do::Nothing; }
        self.told = true;
        Do::Tell { broken: ears.broken }
    }
}
pub fn warning(broken: bool) -> String {
    tr(if broken { "I can't hear the microphone. To stop me: press Esc twice." } else { "Microphone off. To stop me: press Esc twice." }).into()
}

#[test]
fn a_deaf_microphone_is_told_once_per_task() {
    let (mut w, t) = (Watch::default(), Instant::now());
    let deaf = Ears { listening: false, monitoring: false, muted_by_us: false, broken: false };
    let s = Duration::from_secs;
    assert_eq!(w.tick(true, deaf, t), Do::Nothing);
    assert_eq!(w.tick(true, deaf, t + s(5)), Do::Tell { broken: false });
    assert_eq!(w.tick(true, deaf, t + s(9)), Do::Nothing);
    assert_eq!(w.tick(false, deaf, t + s(10)), Do::Nothing);
    assert_eq!(w.tick(true, Ears { broken: true, ..deaf }, t + s(11)), Do::Nothing);
    assert_eq!(w.tick(true, Ears { broken: true, ..deaf }, t + s(16)), Do::Tell { broken: true });
    let mut w = Watch::default();
    assert_eq!(w.tick(true, Ears { monitoring: true, ..deaf }, t), Do::Nothing);
    assert_eq!(w.tick(true, Ears { monitoring: true, ..deaf }, t + s(60)), Do::Nothing);
}
