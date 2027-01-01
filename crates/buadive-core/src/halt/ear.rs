//! L'écoute d'un arrêt pendant qu'il parle. Elle fige au premier mot, puis tranche : arrêt, pas un arrêt, ou sens à demander.
use super::words::{partial, uneasy, whole, Heard};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Un mot d'arrêt suivi de rien pendant ce temps : la phrase est « stop », pas « stop la musique ».
const ALONE: Duration = Duration::from_millis(260);
/// Au-delà, une phrase qui n'en finit pas ne retient plus l'action : on tranche avec ce qu'on a.
pub const HELD: Duration = Duration::from_secs(6);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Nothing,
    /// Tout retenir, sans rien perdre.
    Freeze,
    /// Arrêt. `listen` : une surprise, il attend la suite.
    Stop { listen: bool },
    /// Ce n'était pas un arrêt.
    GoOn,
    /// Les mots ne suffisent pas : demander le sens, en restant figé.
    Ask,
}
use Verdict::*;

/// Ce qui est vrai au moment où il parle.
#[derive(Debug, Clone, Copy, Default)]
pub struct Around {
    /// Une action, un travail en fond ou une mission tourne.
    pub busy: bool,
    /// Le micro n'est pas ouvert pour lui : seuls de vrais mots d'arrêt comptent, pas « non » dit à quelqu'un d'autre.
    pub strict: bool,
}

#[derive(Debug, Default)]
pub struct Ear { held: Option<Instant>, text: String, changed: Option<Instant>, done: bool }

/// Micro fermé : « non » peut s'adresser à n'importe qui. « Oh non pas là », pendant une action, à lui.
fn clear(text: &str) -> bool { match whole(text) { Heard::Stop => true, Heard::Listen => text.split_whitespace().count() >= 3, _ => false } }

impl Ear {
    /// Une nouvelle version de la phrase en cours.
    pub fn partial(&mut self, text: &str, around: Around, now: Instant) -> Verdict {
        if self.done || !around.busy && self.held.is_none() { return Nothing; }
        if text != self.text { self.text = text.into(); self.changed = Some(now); }
        let heard = match partial(text) { Heard::Unsure if around.strict && !clear(text) => Heard::Other, h => h };
        match (heard, self.held) {
            (Heard::Stop, _) => { self.done = true; self.held = None; Stop { listen: false } }
            (Heard::Unsure | Heard::Listen, None) => { self.held = Some(now); Freeze }
            // La suite montre que c'était un ordre : « arrête... la musique ».
            (Heard::Other, Some(_)) if whole(text) == Heard::Other && !uneasy(text) => { self.held = None; GoOn }
            _ => Nothing,
        }
    }
    /// À chaque trame de son : rien n'a suivi le mot d'arrêt.
    pub fn quiet(&mut self, now: Instant) -> Verdict {
        let Some(held) = self.held else { return Nothing };
        let still = self.changed.is_some_and(|c| now.saturating_duration_since(c) >= ALONE);
        if still && whole(&self.text) == Heard::Stop { self.done = true; self.held = None; return Stop { listen: false }; }
        if now.saturating_duration_since(held) >= HELD { self.done = true; self.held = None; return Stop { listen: true }; }
        Nothing
    }
    /// La phrase est finie. `true` dans `Around::busy` : une action tournait quand elle a commencé.
    pub fn end(&mut self, text: &str, around: Around) -> Verdict {
        let (held, done) = (self.held.is_some(), self.done);
        *self = Self::default();
        if done { return Nothing; }
        match whole(text) {
            Heard::Stop => Stop { listen: false },
            Heard::Listen if around.busy && (!around.strict || clear(text)) => Stop { listen: true },
            Heard::Unsure if around.busy && !around.strict => Ask,
            Heard::Other if around.busy && !around.strict && uneasy(text) => Ask,
            _ if held => GoOn,
            _ => Nothing,
        }
    }
    /// Un arrêt a déjà été fait pendant cette phrase.
    pub fn stopped(&self) -> bool { self.done }
    pub fn holding(&self) -> bool { self.held.is_some() }
}

/// Le micro est fermé pour l'instant (partie, réglage « couper pendant le travail »), mais une action tourne :
/// il reste ouvert pour les seuls mots d'arrêt.
static GUARD: AtomicBool = AtomicBool::new(false);
pub fn set_guard(on: bool) -> bool { GUARD.swap(on, Ordering::SeqCst) != on }
pub fn guarding() -> bool { GUARD.load(Ordering::SeqCst) }

#[cfg(test)]
mod tests {
    use super::*;
    const BUSY: Around = Around { busy: true, strict: false };

    /// Joue une phrase mot après mot, 120 ms par mot, et rend les verdicts utiles.
    fn play(text: &str, around: Around) -> Vec<Verdict> {
        let (mut ear, mut now, mut out) = (Ear::default(), Instant::now(), vec![]);
        let words: Vec<&str> = text.split_whitespace().collect();
        for n in 1..=words.len() {
            out.push(ear.partial(&words[..n].join(" "), around, now));
            for _ in 0..4 { now += Duration::from_millis(30); out.push(ear.quiet(now)); }
        }
        out.push(ear.end(text, around));
        out.retain(|v| *v != Nothing);
        out
    }

    #[test]
    fn it_freezes_on_the_first_word_then_decides() {
        assert_eq!(play("Stop", BUSY), [Freeze, Stop { listen: false }]);
        assert_eq!(play("Sky arrête-toi", BUSY), [Freeze, Stop { listen: false }]);
        assert_eq!(play("Stop stop stop", BUSY), [Freeze, Stop { listen: false }]);
        assert_eq!(play("arrête la musique", BUSY), [Freeze, GoOn]);
        assert_eq!(play("stop the video", BUSY), [Freeze, GoOn]);
        assert_eq!(play("Oh non pas là", BUSY), [Freeze, Stop { listen: true }]);
        assert_eq!(play("Attends que la page charge", BUSY), [Freeze, GoOn]);
        assert_eq!(play("ouvre Discord", BUSY), []);
        // Des mots jamais prévus : le sens décidera, tout reste figé d'ici là.
        assert_eq!(play("non c'est à ma sœur ça", BUSY), [Freeze, Ask]);
    }
    /// « Stop » suivi de silence : tranché sans attendre la fin de la phrase.
    #[test]
    fn a_lone_stop_does_not_wait_for_the_end_of_speech() {
        let (mut ear, t) = (Ear::default(), Instant::now());
        assert_eq!(ear.partial("stop", BUSY, t), Freeze);
        assert_eq!(ear.quiet(t + Duration::from_millis(100)), Nothing);
        assert_eq!(ear.quiet(t + Duration::from_millis(270)), Stop { listen: false });
        assert_eq!(ear.end("stop", BUSY), Nothing, "un seul arrêt par phrase");
    }
    #[test]
    fn a_closed_microphone_only_hears_real_stop_words() {
        let shut = Around { busy: true, strict: true };
        assert_eq!(play("Stop", shut), [Freeze, Stop { listen: false }]);
        assert_eq!(play("Non non", shut), []);
        assert_eq!(play("Attends", shut), []);
        assert_eq!(play("Oh non pas là", shut).last(), Some(&Stop { listen: true }));
    }
    #[test]
    fn nothing_is_frozen_when_nothing_runs() {
        assert_eq!(play("attends", Around::default()), []);
        assert_eq!(play("stop", Around::default()), [Stop { listen: false }]);
    }
    #[test]
    fn a_phrase_that_never_ends_does_not_hold_forever() {
        let (mut ear, t) = (Ear::default(), Instant::now());
        assert_eq!(ear.partial("attends attends", BUSY, t), Freeze);
        assert_eq!(ear.quiet(t + HELD), Stop { listen: true });
    }
}
