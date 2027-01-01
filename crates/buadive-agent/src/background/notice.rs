//! Un message par événement, jamais deux pour la même chose, et rien pour ce qu'il a déjà sous les yeux.
use buadive_core::persona::say;
use buadive_core::sayf;
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What { Replied, Stopped, NeedsYou, /// Une fenêtre surveillée a fini, s'est fermée, ou l'installateur est parti.
    Finished, Closed, Installer, Downloaded(Vec<String>) }
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Open { Window(isize), File(PathBuf), Nothing }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice { pub name: String, pub what: What, pub open: Open }

const COOL: Duration = Duration::from_secs(30);

#[derive(Default)]
pub struct Queue { waiting: Vec<Notice>, told: Vec<(Notice, Instant)> }
impl Queue {
    /// `false` : déjà dit, ou déjà en attente.
    pub fn add(&mut self, n: Notice, now: Instant) -> bool {
        self.told.retain(|(_, at)| now.saturating_duration_since(*at) < Duration::from_secs(120));
        let same = |a: &Notice| a.name == n.name && a.what == n.what && a.open == n.open;
        if self.waiting.iter().any(same) || self.told.iter().any(|(a, at)| same(a) && now.saturating_duration_since(*at) < COOL) { return false; }
        // Il a fini : l'accord demandé avant ne l'est plus.
        self.waiting.retain(|a| a.open != n.open || a.open == Open::Nothing);
        self.waiting.push(n);
        true
    }
    pub fn any(&self) -> bool { !self.waiting.is_empty() }
    /// Tout ce qui attend, en une phrase.
    pub fn tell(&mut self, now: Instant) -> Option<String> {
        if self.waiting.is_empty() { return None; }
        let all = std::mem::take(&mut self.waiting);
        let text = sentence(&all);
        self.told.extend(all.into_iter().map(|n| (n, now)));
        Some(text)
    }
    /// « Montre » : le plus récent qui peut s'ouvrir.
    pub fn last(&self, now: Instant) -> Option<Notice> { self.told.iter().rev().find(|(n, at)| n.open != Open::Nothing && now.saturating_duration_since(*at) < Duration::from_secs(120)).map(|(n, _)| n.clone()) }
    /// Une fenêtre qu'il regarde maintenant n'a plus besoin de message.
    pub fn seen(&mut self, hwnd: isize) { self.waiting.retain(|n| n.open != Open::Window(hwnd)); }
}

fn list(names: &[String]) -> String {
    match names { [] => String::new(), [one] => one.clone(), [head @ .., last] => format!("{} {} {last}", head.join(", "), say("et", "and")) }
}
fn sentence(all: &[Notice]) -> String {
    let of = |w: &What| { let mut v: Vec<String> = all.iter().filter(|n| n.what == *w).map(|n| n.name.clone()).collect(); v.dedup(); v };
    let mut out = Vec::new();
    match &of(&What::NeedsYou)[..] { [] => {} [one] => out.push(sayf!("{one} attend ton accord.", "{one} is waiting for your approval.")), v => out.push(sayf!("{} attendent ton accord.", "{} are waiting for your approval.", list(v))) }
    match &of(&What::Replied)[..] { [] => {} [one] => out.push(sayf!("{one} t'a répondu.", "{one} replied.")), v => out.push(sayf!("{} t'ont répondu.", "{} replied.", list(v))) }
    // Pas « a répondu » : rien ne le prouve.
    for one in of(&What::Stopped) { out.push(sayf!("{one} ne travaille plus, mais je ne vois pas de nouvelle réponse.", "{one} stopped working, but I don't see a new answer.")); }
    for one in of(&What::Finished) { out.push(sayf!("C'est fini : {one}.", "Finished: {one}.")); }
    for one in of(&What::Closed) { out.push(sayf!("La fenêtre {one} s'est fermée.", "The {one} window closed.")); }
    for one in of(&What::Installer) { out.push(sayf!("L'installateur {one} s'est fermé.", "The {one} installer has closed.")); }
    for n in all { if let What::Downloaded(files) = &n.what { out.push(crate::alerts::sentence(files) + if files.len() == 1 { "." } else { "" }); } }
    let mut text = out.join(" ").replace("..", ".");
    if all.iter().any(|n| n.open != Open::Nothing) { text += say(" Dis « montre ».", " Say \"show me\"."); }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    fn n(name: &str, what: What, h: isize) -> Notice { Notice { name: name.into(), what, open: if h == 0 { Open::Nothing } else { Open::Window(h) } } }
    #[test]
    fn four_signals_make_one_message() {
        let (mut q, t) = (Queue::default(), Instant::now());
        assert!(q.add(n("ChatGPT", What::Replied, 1), t));
        for s in 1..4 { assert!(!q.add(n("ChatGPT", What::Replied, 1), t + Duration::from_secs(s))); }
        assert_eq!(q.tell(t).unwrap(), "ChatGPT t'a répondu. Dis « montre ».");
        assert!(!q.add(n("ChatGPT", What::Replied, 1), t + Duration::from_secs(20)) && q.tell(t).is_none());
        assert!(q.add(n("ChatGPT", What::Replied, 1), t + Duration::from_secs(40)));
    }
    #[test]
    fn several_ends_are_one_sentence_and_show_opens_the_last() {
        let (mut q, t) = (Queue::default(), Instant::now());
        q.add(n("ChatGPT", What::NeedsYou, 1), t);
        q.add(n("ChatGPT", What::Replied, 1), t);
        q.add(n("Claude", What::Replied, 2), t);
        q.add(n("Vlc", What::Installer, 0), t);
        assert_eq!(q.tell(t).unwrap(), "ChatGPT et Claude t'ont répondu. L'installateur Vlc s'est fermé. Dis « montre ».");
        assert_eq!(q.last(t).unwrap().open, Open::Window(2));
        assert_eq!(q.last(t + Duration::from_secs(130)), None);
        q.add(n("Claude", What::Replied, 2), t + Duration::from_secs(60));
        q.seen(2);
        assert!(!q.any());
    }
    #[test]
    fn nothing_is_called_a_reply_without_proof() {
        let (mut q, t) = (Queue::default(), Instant::now());
        q.add(n("Claude", What::Stopped, 1), t);
        assert!(q.tell(t).unwrap().contains("je ne vois pas de nouvelle réponse"));
    }
}
