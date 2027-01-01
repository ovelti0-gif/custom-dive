//! Fini ou pas ? Décidé d'après ce qui se voit, sans horloge cachée ni modèle. Illisible ne veut jamais dire fini.

/// Une lecture de la fenêtre. Que des présences et des nombres : aucun texte de la page.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Look {
    /// Le bouton qui arrête la réponse est là.
    pub stop: bool,
    /// La zone où l'on écrit est là : la page est la bonne, et elle se lit.
    pub composer: bool,
    /// Boutons posés sous chaque réponse finie (« Copier »).
    pub answers: usize,
    /// Une autorisation est demandée à l'utilisateur.
    pub asks: bool,
    /// Barre de progression ou pourcentage du titre, de 0 à 100.
    pub progress: Option<f32>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event { Nothing, /// Une nouvelle réponse est là.
    Replied, /// Il ne travaille plus, sans preuve d'une nouvelle réponse : erreur, limite, ou page inconnue.
    Stopped, /// Il attend un accord.
    NeedsYou }

/// Lectures calmes de suite avant de conclure. Le bouton d'arrêt clignote entre deux étapes d'une longue réponse.
const CALM: u8 = 3;

#[derive(Debug, Clone, Default)]
pub struct Follow { busy: bool, calm: u8, before: usize, last: usize, asked: bool, /// Nous avons envoyé la demande nous-mêmes.
    sent: bool, progress: bool }

impl Follow {
    /// `before` : réponses déjà là au moment de l'envoi.
    pub fn sent(before: usize) -> Self { Self { sent: true, before, last: before, ..Self::default() } }
    pub fn is_busy(&self) -> bool { self.busy }

    pub fn next(&mut self, look: Option<Look>) -> Event {
        let Some(l) = look else { self.calm = 0; return Event::Nothing };
        if l.asks {
            self.calm = 0;
            if (self.busy || self.sent || l.stop) && !std::mem::replace(&mut self.asked, true) { self.busy = true; return Event::NeedsYou; }
            return Event::Nothing;
        }
        if let Some(p) = l.progress && p < 99.5 { (self.busy, self.progress, self.calm) = (true, true, 0); return Event::Nothing; }
        if l.stop {
            if !self.busy { self.before = if self.sent { self.before } else { l.answers }; }
            (self.busy, self.calm, self.asked, self.last) = (true, 0, false, l.answers);
            return Event::Nothing;
        }
        // Ni bouton d'arrêt, ni zone d'écriture : la page charge, est cachée, ou n'est plus la même.
        if !l.composer && !self.progress { self.calm = 0; return Event::Nothing; }
        self.asked = false;
        // Une réponse qui grandit encore n'est pas calme.
        self.calm = if l.answers == self.last { self.calm.saturating_add(1) } else { 1 };
        self.last = l.answers;
        let new = l.answers > self.before;
        if self.calm < CALM || !(self.busy || self.sent && new) { return Event::Nothing; }
        let told = if new || self.progress { Event::Replied } else { Event::Stopped };
        *self = Self { before: l.answers, last: l.answers, ..Self::default() };
        told
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn busy(n: usize) -> Option<Look> { Some(Look { stop: true, composer: true, answers: n, ..Look::default() }) }
    fn idle(n: usize) -> Option<Look> { Some(Look { composer: true, answers: n, ..Look::default() }) }
    fn run(f: &mut Follow, all: &[Option<Look>]) -> Vec<Event> { all.iter().map(|l| f.next(*l)).filter(|e| *e != Event::Nothing).collect() }

    #[test]
    fn a_reply_is_announced_once_when_it_is_really_there() {
        let mut f = Follow::default();
        assert_eq!(run(&mut f, &[idle(2), idle(2), idle(2), idle(2), busy(2), busy(2), idle(3), idle(3)]), []);
        assert_eq!(run(&mut f, &[idle(3), idle(3), idle(3), idle(3), idle(3)]), [Event::Replied]);
        // L'épisode suivant compte à nouveau.
        assert_eq!(run(&mut f, &[busy(3), idle(4), idle(4), idle(4)]), [Event::Replied]);
    }
    #[test]
    fn a_flicker_an_unreadable_page_or_a_guess_is_never_an_end() {
        let mut f = Follow::default();
        assert_eq!(run(&mut f, &[busy(0), idle(0), busy(0), idle(0), idle(0), busy(0), None, None, None, None, None, None, None, None]), []);
        // Page visible sans zone d'écriture : elle charge.
        assert_eq!(run(&mut f, &[Some(Look::default()); 20]), []);
        // Jamais vu au travail : rien à annoncer, même après cent lectures calmes.
        assert_eq!(run(&mut Follow::default(), &[idle(5); 100]), []);
        // Envoyé par nous, jamais vu au travail et aucune réponse nouvelle : on ne sait pas, donc on se tait.
        assert_eq!(run(&mut Follow::sent(1), &[idle(1); 100]), []);
        assert_eq!(run(&mut Follow::sent(1), &[idle(1), idle(2), idle(2), idle(2)]), [Event::Replied]);
    }
    #[test]
    fn an_error_is_not_called_a_reply() {
        assert_eq!(run(&mut Follow::default(), &[busy(2), busy(2), idle(2), idle(2), idle(2), idle(2)]), [Event::Stopped]);
    }
    #[test]
    fn a_permission_request_is_told_once() {
        let ask = Some(Look { stop: true, asks: true, ..Look::default() });
        assert_eq!(run(&mut Follow::default(), &[busy(0), ask, ask, ask, busy(0), idle(1), idle(1), idle(1)]), [Event::NeedsYou, Event::Replied]);
    }
    #[test]
    fn a_progress_bar_ends_when_it_is_full_or_gone() {
        let at = |p| Some(Look { progress: p, ..Look::default() });
        assert_eq!(run(&mut Follow::default(), &[at(Some(10.)), at(Some(60.)), None, None, None, None, at(Some(97.)), at(Some(100.)), at(None), at(None), at(None)]), [Event::Replied]);
        assert_eq!(run(&mut Follow::default(), &[at(None); 10]), []);
    }
}
