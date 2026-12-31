//! Six temps par action, dans la trace locale : on n'accélère que ce qu'on mesure. (Idée reprise de Freefall, clock.py.)
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Instant;

pub struct Clock { before: Instant, sent: Instant, /// Premier mot du modèle, en ms depuis l'envoi. 0 : pas encore.
    first: Arc<AtomicU64>, count: usize }

impl Clock {
    pub fn new() -> Self { let now = Instant::now(); Self { before: now, sent: now, first: Default::default(), count: 0 } }
    /// La demande part au modèle.
    pub fn ask(&mut self) -> (Arc<AtomicU64>, Instant) { self.sent = Instant::now(); self.count = 0; self.first = Default::default(); (self.first.clone(), self.sent) }
    /// Une action vient de finir. `offset` : avant le vrai geste ; `watched` : à regarder l'écran après.
    pub fn done(&mut self, total: u64, offset: u64, watched: u64) -> String {
        let end = Instant::now();
        let began = end.checked_sub(std::time::Duration::from_millis(total)).unwrap_or(end);
        let ms = |a: Instant, b: Instant| b.saturating_duration_since(a).as_millis() as u64;
        // Seule la première action d'un tour attend le modèle.
        let (prepare, wait, write) = if self.count == 0 {
            let all = ms(self.sent, began);
            let wait = self.first.load(Relaxed).min(all);
            (ms(self.before, self.sent), wait, if wait == 0 { 0 } else { all - wait })
        } else { (0, 0, ms(self.before, began)) };
        self.count += 1;
        self.before = end;
        let gesture = total.saturating_sub(offset + watched);
        format!("[temps ms] préparer {prepare} · attendre {wait} · écrire {write} · viser {offset} · geste {gesture} · écran {watched}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn six_times_and_the_model_is_counted_once() {
        let mut c = Clock::new();
        c.ask().0.store(1, Relaxed);
        std::thread::sleep(std::time::Duration::from_millis(12));
        let a = c.done(5, 2, 1);
        assert!(a.contains("attendre 1 ") && a.contains("viser 2 · geste 2 · écran 1"), "{a}");
        assert!(c.done(0, 0, 0).contains("préparer 0 · attendre 0"));
    }
}
