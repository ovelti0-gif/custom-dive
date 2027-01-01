//! Quelles fenêtres suivre, quand les relire, quoi annoncer. Pur : l'heure, les fenêtres et les lectures viennent de dehors.
use super::notice::{Notice, Open, What};
use super::rules::{self, Ai};
use super::state::{Event, Follow, Look};
use buadive_uia::Glance;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Win { pub hwnd: isize, pub program: String, pub title: String }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked { /// Trouvée toute seule.
    No, /// « Surveille ça ».
    Yes, /// Rien de mesurable dedans : seulement sa fermeture ou son titre.
    Edge }

struct Target { hwnd: isize, title: String, ai: Option<Ai>, page: String, follow: Follow, due: Instant, asked: Asked, read: bool, name: String }

const WORKING: Duration = Duration::from_secs(4);
const RESTING: Duration = Duration::from_secs(15);
/// Une page sans rien à suivre : on y revient quand son titre change, ou de loin en loin.
const DULL: Duration = Duration::from_secs(300);
/// Lire ne prend jamais plus d'un deux-centième du temps.
const SHARE: u32 = 200;

#[derive(Default)]
pub struct Registry { all: Vec<Target>, front: isize, pub choices: rules::Choices, /// Suivies par un échange lancé par l'assistant : jamais deux fois.
    pub held: Vec<isize> }

fn name_of(w: &Win) -> String {
    let t = w.title.rsplit_once(" - ").map_or(w.title.as_str(), |t| t.0).trim();
    let short: String = t.chars().take(40).collect();
    if short.is_empty() { w.program.clone() } else if t.chars().count() > 40 { format!("« {short}… »") } else { format!("« {short} »") }
}

fn worth(w: &Win) -> bool { rules::browser(&w.program) || Ai::app(&w.program).is_some() }

impl Registry {
    /// `probe` lit une fenêtre ; `None` : illisible. Rend ce qu'il faut annoncer.
    pub fn tick(&mut self, now: Instant, wins: &[Win], front: isize, probe: &mut dyn FnMut(isize) -> Option<Glance>) -> Vec<Notice> {
        let mut out = Vec::new();
        let left = std::mem::replace(&mut self.front, front);
        // Fermées.
        let gone: Vec<Target> = { let (stay, gone) = std::mem::take(&mut self.all).into_iter().partition(|t| wins.iter().any(|w| w.hwnd == t.hwnd)); self.all = stay; gone };
        out.extend(gone.into_iter().filter(|t| t.asked != Asked::No).map(|t| Notice { name: t.name, what: What::Closed, open: Open::Nothing }));
        let new: Vec<&Win> = wins.iter().filter(|w| !self.choices.eteint && worth(w) && !self.held.contains(&w.hwnd) && !self.all.iter().any(|t| t.hwnd == w.hwnd)).collect();
        for w in new {
            { self.all.push(Target { hwnd: w.hwnd, title: String::new(), ai: None, page: String::new(), follow: Follow::default(), due: now, asked: Asked::No, read: false, name: String::new() }); }
        }
        let held = &self.held;
        self.all.retain(|t| !held.contains(&t.hwnd));
        for t in &mut self.all {
            let Some(w) = wins.iter().find(|w| w.hwnd == t.hwnd) else { continue };
            if t.title != w.title {
                // Demandé explicitement et rien à mesurer : le changement de titre est le signal.
                if t.asked == Asked::Edge && !t.title.is_empty() { out.push(Notice { name: std::mem::take(&mut t.name), what: What::Finished, open: Open::Window(t.hwnd) }); t.asked = Asked::No; }
                t.title = w.title.clone();
                t.due = now;
            }
            // Il vient de quitter cette fenêtre : c'est souvent là que l'attente commence.
            if left == t.hwnd && front != left { t.due = now; }
            if now < t.due || t.asked == Asked::Edge { continue; }
            let began = Instant::now();
            let glance = probe(t.hwnd);
            let cost = began.elapsed();
            t.read = glance.is_some();
            let event = match &glance { None => t.follow.next(None), Some(g) => t.read(g, w) };
            let rest = if t.follow.is_busy() { WORKING } else if t.ai.is_some() || t.asked == Asked::Yes { RESTING } else { DULL };
            t.due = now + rest.max(cost * SHARE);
            let what = match event { Event::Nothing => continue, Event::Replied if t.ai.is_none() => What::Finished, Event::Replied => What::Replied, Event::Stopped => What::Stopped, Event::NeedsYou => What::NeedsYou };
            let asked = t.asked == Asked::Yes;
            if asked && what != What::NeedsYou { t.asked = Asked::No; }
            let name = t.ai.map_or_else(|| t.name.clone(), |a| a.name().to_string());
            // Sous ses yeux, ou coupé par lui : silence. Ce qu'il a demandé en toutes lettres passe avant.
            if front == t.hwnd || !asked && self.choices.silent(&name) { continue; }
            out.push(Notice { name, what, open: Open::Window(t.hwnd) });
        }
        // Surveillance éteinte : il ne reste que ce qu'il a demandé.
        if self.choices.eteint { self.all.retain(|t| t.asked != Asked::No); }
        out
    }

    /// Quand revenir. `None` : rien à suivre, on dort jusqu'au prochain signal de Windows.
    pub fn next(&self) -> Option<Instant> { self.all.iter().filter(|t| t.asked != Asked::Edge).map(|t| t.due).min() }
    pub fn idle(&self) -> bool { self.all.iter().all(|t| t.ai.is_none() && t.asked == Asked::No) }

    /// « Surveille ça ». Rend le nom et ce qui sera vraiment surveillé.
    pub fn watch(&mut self, now: Instant, w: &Win, glance: Option<&Glance>) -> String {
        use buadive_core::persona::say;
        use buadive_core::sayf;
        self.all.retain(|t| t.hwnd != w.hwnd);
        let mut t = Target { hwnd: w.hwnd, title: w.title.clone(), ai: None, page: String::new(), follow: Follow::default(), due: now + WORKING, asked: Asked::Yes, read: glance.is_some(), name: name_of(w) };
        let look = glance.map(|g| { t.read(g, w); rules::look(g) });
        let said = match (t.ai, look) {
            (Some(a), Some(l)) if l.stop => sayf!("OK, je te préviens quand {} a fini.", "OK, I'll tell you when {} is done.", a.name()),
            (Some(a), _) => sayf!("OK. {} ne travaille pas en ce moment : je te préviens à sa prochaine réponse.", "OK. {} isn't working right now: I'll tell you at its next answer.", a.name()),
            (None, Some(Look { progress: Some(p), .. })) => sayf!("OK, je suis la progression ({} %) et je te préviens à la fin.", "OK, I'm following the progress ({} %) and I'll tell you at the end.", p.round()),
            _ => { t.asked = Asked::Edge; say("OK. Je ne vois pas de progression ici : je te préviens si cette fenêtre se ferme ou change de titre.", "OK. I see no progress here: I'll tell you if this window closes or its title changes.").into() }
        };
        self.all.push(t);
        said
    }
    pub fn forget_asked(&mut self) -> usize { let n = self.all.iter().filter(|t| t.asked != Asked::No).count(); self.all.retain(|t| t.asked == Asked::No); n }
    /// Une IA nommée : sa fenêtre, si elle est ouverte et lisible.
    pub fn find(&self, name: &str) -> Option<isize> { self.all.iter().find(|t| t.ai.is_some_and(|a| a.name() == name)).map(|t| t.hwnd) }
    pub fn name_at(&self, hwnd: isize) -> Option<String> { self.all.iter().find(|t| t.hwnd == hwnd).and_then(|t| t.ai).map(|a| a.name().into()) }

    /// « Tu surveilles quoi ? » : la vérité, illisible compris.
    pub fn list(&self) -> String {
        use buadive_core::persona::say;
        let lines: Vec<String> = self.all.iter().filter(|t| t.ai.is_some() || t.asked != Asked::No).map(|t| {
            let state = if t.asked == Asked::Edge { say("sa fermeture ou son titre", "its closing or its title") } else if !t.read { say("je n'arrive pas à la lire en ce moment", "I can't read it right now") } else if t.follow.is_busy() { say("travaille", "working") } else { say("au repos", "resting") };
            format!("{} : {state}", t.ai.map_or_else(|| t.name.clone(), |a| a.name().into()))
        }).collect();
        if lines.is_empty() { say("Rien en ce moment.", "Nothing right now.").into() } else { lines.join("\n") }
    }
}
impl Target {
    fn read(&mut self, g: &Glance, w: &Win) -> Event {
        let ai = Ai::app(&w.program).or_else(|| Ai::at(&g.address));
        let page = g.address.split(['?', '#']).next().unwrap_or("").to_string();
        if ai != self.ai {
            // Un autre onglet est passé devant : ce qui travaillait derrière n'est ni fini ni perdu, il est illisible.
            if ai.is_none() && self.follow.is_busy() { return self.follow.next(None); }
            (self.ai, self.page, self.follow) = (ai, page.clone(), Follow::default());
        }
        // Une autre conversation. L'adresse d'une conversation neuve arrive après le premier envoi.
        if self.ai.is_some() && page != self.page && Ai::app(&w.program).is_none() {
            let fresh = !self.page.trim_end_matches('/').contains("/c/") && !self.page.contains("/chat/") && !self.page.contains("/app/");
            if self.follow.is_busy() && !fresh { return self.follow.next(None); }
            self.page = page;
            if !fresh { self.follow = Follow::default(); }
        }
        if self.ai.is_none() && self.asked == Asked::No { return Event::Nothing; }
        let mut l = rules::look(g);
        // Sur la page d'une IA, n'importe quel champ prouve qu'elle se lit : le nom de la zone d'écriture change souvent.
        l.composer |= self.ai.is_some() && !g.fields.is_empty();
        self.follow.next(Some(l))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    struct Pc { r: Registry, t: Instant, wins: Vec<Win>, pages: HashMap<isize, Option<Glance>>, reads: usize }
    fn win(h: isize, p: &str, t: &str) -> Win { Win { hwnd: h, program: p.into(), title: t.into() } }
    fn chat(address: &str, stop: bool, answers: usize) -> Option<Glance> {
        let mut b = vec!["copier".to_string(); answers];
        if stop { b.push("arrêter".into()); }
        Some(Glance { address: address.into(), writable: true, buttons: b, ..Default::default() })
    }
    impl Pc {
        fn new(wins: Vec<Win>) -> Self { Self { r: Registry::default(), t: Instant::now(), wins, pages: HashMap::new(), reads: 0 } }
        fn run(&mut self, secs: u64, front: isize) -> Vec<Notice> {
            let mut out = vec![];
            for _ in 0..secs { self.t += Duration::from_secs(1); let (pages, reads) = (&self.pages, &mut self.reads); out.extend(self.r.tick(self.t, &self.wins, front, &mut |h| { *reads += 1; pages.get(&h).cloned().flatten() })); }
            out
        }
    }
    const C: &str = "https://chatgpt.com/c/42";

    #[test]
    fn a_reply_behind_another_window_is_announced_once() {
        let mut pc = Pc::new(vec![win(1, "opera", "Gâteau - Opera"), win(2, "word", "Lettre")]);
        pc.pages.insert(1, chat(C, false, 1));
        assert!(pc.run(40, 1).is_empty());
        pc.pages.insert(1, chat(C, true, 1));
        assert!(pc.run(30, 2).is_empty());
        pc.pages.insert(1, chat(C, false, 2));
        let n = pc.run(120, 2);
        assert_eq!(n, [Notice { name: "ChatGPT".into(), what: What::Replied, open: Open::Window(1) }]);
    }
    #[test]
    fn nothing_when_it_is_in_front_muted_or_off() {
        for case in 0..3 {
            let mut pc = Pc::new(vec![win(1, "claude", "Claude"), win(2, "word", "Lettre")]);
            if case == 1 { pc.r.choices.mute("Claude", true); }
            if case == 2 { pc.r.choices.eteint = true; }
            pc.pages.insert(1, chat("", true, 0));
            pc.run(30, 2);
            pc.pages.insert(1, chat("", false, 1));
            assert!(pc.run(60, if case == 0 { 1 } else { 2 }).is_empty(), "{case}");
            if case == 2 { assert_eq!(pc.reads, 0); }
        }
    }
    #[test]
    fn a_hidden_tab_an_unreadable_window_or_another_chat_is_never_done() {
        for page in [chat("https://youtube.com/watch", false, 0), None, chat("https://chatgpt.com/c/99", false, 9)] {
            let mut pc = Pc::new(vec![win(1, "opera", "a"), win(2, "word", "b")]);
            pc.pages.insert(1, chat(C, true, 0));
            pc.run(20, 2);
            pc.pages.insert(1, page);
            assert!(pc.run(200, 2).is_empty());
            // De retour dessus : la fin se voit.
            pc.pages.insert(1, chat(C, false, 1));
            pc.wins[0].title = "c".into();
            assert_eq!(pc.run(60, 2).len(), 1);
        }
    }
    #[test]
    fn ordinary_pages_are_almost_never_read_and_others_never() {
        let mut pc = Pc::new(vec![win(1, "opera", "Recette"), win(2, "word", "Lettre"), win(3, "explorer", "Images")]);
        pc.pages.insert(1, chat("https://recettes.example/x", false, 3));
        pc.run(290, 2);
        assert_eq!(pc.reads, 1);
        assert!(pc.r.idle());
        // Une attente demandée par l'assistant lui-même est suivie ailleurs.
        pc.pages.insert(1, chat(C, true, 0));
        pc.r.held = vec![1];
        pc.wins[0].title = "ChatGPT".into();
        pc.run(60, 2);
        assert_eq!(pc.reads, 1);
    }
    #[test]
    fn a_slow_page_is_read_less_often() {
        let mut r = Registry::default();
        let t = Instant::now();
        let wins = [win(1, "claude", "Claude"), win(2, "word", "x")];
        r.tick(t, &wins, 2, &mut |_| { std::thread::sleep(Duration::from_millis(60)); chat("", true, 0) });
        assert!(r.next().unwrap() - t >= Duration::from_secs(12));
    }
    #[test]
    fn watch_this_follows_progress_or_says_what_it_can_do() {
        let mut pc = Pc::new(vec![win(1, "capcut", "Export - CapCut"), win(2, "word", "x")]);
        let bar = |p| Some(Glance { progress: Some(p), ..Default::default() });
        pc.pages.insert(1, bar(20.));
        let said = pc.r.watch(pc.t, &pc.wins[0].clone(), bar(20.).as_ref());
        assert!(said.contains("20 %"), "{said}");
        pc.run(30, 2);
        pc.pages.insert(1, Some(Glance::default()));
        let n = pc.run(120, 2);
        assert_eq!((n.len(), n[0].what.clone()), (1, What::Finished));
        assert!(pc.r.watch(pc.t, &pc.wins[0].clone(), Some(&Glance::default())).contains("se ferme"));
        assert!(pc.run(60, 2).is_empty());
        pc.wins.remove(0);
        assert_eq!(pc.run(5, 2)[0].what, What::Closed);
        assert!(pc.r.list().contains("Rien"));
    }
}
