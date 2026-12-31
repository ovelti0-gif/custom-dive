//! Une demande = un dessin. Sky n'efface jamais un dessin qu'on ne lui a pas demandé de refaire.
use buadive_core::SteerEvent;
use buadive_core::french::fold;

/// Ce que l'utilisateur a demandé, tel que la tâche en cours le connaît.
#[derive(Debug, Clone, Default, PartialEq)]
struct Ask { run: u64, voice: Option<(Option<u64>, u64)>, text: String }

#[derive(Debug, Default)]
pub struct OneDrawing { run: u64, now: Option<Ask>, drawn: Vec<Ask>, /// Sky vient de proposer de dessiner ou de refaire.
    offered: bool, answers_offer: bool }

/// La dernière phrase de Sky propose-t-elle un dessin ? « Je le refais avec un fond contrasté ? »
fn offers(text: &str) -> bool {
    let t = fold(text);
    text.contains('?') && ["refai", "redessin", "dessin", "recommenc", "reessa", "j ajoute", "j'ajoute", "je l'ajoute", "je le fais", "je la fais", "je corrige", "je change", "j'essaie", "je repars", "je l'efface", "j'efface"].iter().any(|w| t.contains(w))
}

/// Toute forme d'accord : « Bah écoute, vas-y, impressionne-moi », « ouais, faut le refaire ».
fn agrees(text: &str) -> bool {
    let w = words(text);
    let has = |l: &[&str]| w.iter().any(|x| l.contains(&x.as_str()));
    let joined = format!(" {} ", w.join(" "));
    if ["pas la peine", "laisse tomber", "c est bon laisse", "ca ira", "plus tard", "surtout pas"].iter().any(|p| joined.contains(&format!(" {p} "))) || has(&["non", "nan", "no", "arrete", "stop", "jamais", "annule", "laisse"]) { return false; }
    // « Pourquoi pas » accepte. « Oui mais pas maintenant » non.
    if has(&["pas", "ne"]) && !joined.contains(" pourquoi pas ") && !joined.contains(" pas de souci ") && !joined.contains(" pas de probleme ") { return false; }
    has(&["oui", "ouais", "ouaip", "ouep", "yes", "yep", "ok", "okay", "vas", "allez", "go", "carrement", "grave", "volontiers", "bien", "parfait", "impressionne", "fonce", "faut", "refais", "refaire", "fais", "stp", "d", "accord", "pourquoi", "exact", "exactement", "voila", "banco", "essaie", "tente", "chaud"])
}

pub const REFUSED: &str = "NOT DONE, nothing was erased: this request already has its drawing, and only the user may ask for it to be erased or redrawn. Do not draw, erase or patch anything. Finish now with done: say in one short sentence what is wrong with the drawing, if anything, and ask whether to redo it.";

fn words(text: &str) -> Vec<String> {
    fold(text).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

/// Ce que `now` ajoute à `before`, avec sa ponctuation, ou `None` si ce n'est pas la même phrase.
fn added<'a>(now: &'a str, before: &str) -> Option<&'a str> {
    let mut rest = now;
    for word in words(before) {
        rest = rest.trim_start_matches(|c: char| !c.is_alphanumeric());
        let end = rest.find(|c: char| !c.is_alphanumeric()).unwrap_or(rest.len());
        if fold(&rest[..end]) != word { return None; }
        rest = &rest[end..];
    }
    Some(rest)
}

/// La phrase demande-t-elle vraiment un dessin, ou d'en refaire un ? Un reproche ou une question ne compte pas.
pub fn asks_for_drawing(text: &str) -> bool {
    const WISH: &[&str] = &["dessin", "redessin", "peins", "peindr", "repein", "esquiss", "croqu", "refai", "recommenc", "reessa", "essaie", "essay",
        "retent", "remplac", "chang", "modifi", "amelior", "corrig", "ajout", "rajout", "effac", "gomm", "vide", "supprim", "enlev", "retir", "cree", "illustr",
        "draw", "redraw", "sketch", "paint", "redo", "retry", "again", "erase", "clear", "deseneaz", "desena"];
    const EXACT: &[&str] = &["fais", "faire", "faites", "fait", "mets", "met", "mettre", "autre", "nouveau", "nouvelle", "veux", "voudrais", "make", "add", "another", "new"];
    const NO: &[&str] = &["ne", "n", "pas", "jamais", "arrete", "arreter", "stop", "pourquoi", "trop", "not", "dont", "don", "never", "why", "sans"];
    // « Tu as dessiné », « le dessin est raté » : un constat, pas un ordre.
    // « Le refaire », « la changer » : ici « le » remplace le dessin, c'est bien un ordre.
    const AGAIN: &[&str] = &["refai", "redessin", "recommenc", "chang", "modifi", "corrig", "effac", "amelior", "remplac", "repein"];
    const PAST: &[&str] = &["as", "a", "ai", "avez", "avais", "avait", "ete", "deja", "bien", "mal", "ton", "le", "ce", "du", "quel", "have", "has", "you"];
    let short = words(text);
    let has = |list: &[&str]| short.iter().any(|w| list.contains(&w.as_str()));
    if short.len() <= 4 && short.first().is_some_and(|w| ["oui", "ouais", "vas", "ok", "okay", "yes", "go", "allez", "carrement"].contains(&w.as_str()))
        && !has(&["pas", "merci", "stop", "arrete", "cool", "super", "bien", "parfait", "non"]) { return true; }
    let folded = fold(text);
    folded.split([',', '.', ';', '!', '?', ':', '\n']).flat_map(|c| c.split(" mais ")).flat_map(|c| c.split(" et ")).any(|clause| {
        let w = words(clause);
        !w.iter().any(|w| NO.contains(&w.as_str())) && w.iter().enumerate().any(|(i, word)| {
            (EXACT.contains(&word.as_str()) || WISH.iter().any(|p| word.starts_with(p))) && !(i > 0 && PAST.contains(&w[i - 1].as_str())
                    && !(matches!(w[i - 1].as_str(), "le" | "la" | "les" | "l") && AGAIN.iter().any(|p| word.starts_with(p)) && (word.ends_with('r') || word.ends_with("re"))))
        })
    })
}

impl OneDrawing {
    /// Nouvelle tâche, donc nouvelle phrase de l'utilisateur.
    pub fn begin(&mut self) { self.run += 1; self.now = None; self.answers_offer = std::mem::take(&mut self.offered); }

    /// Ce que Sky a répondu à la fin d'une tâche.
    pub fn told(&mut self, reply: &str) { self.offered = offers(reply); }

    fn wants(&self, text: &str) -> bool { asks_for_drawing(text) || (self.answers_offer && agrees(text)) }

    pub fn request(&self) -> &str { self.now.as_ref().map_or("", |a| &a.text) }

    pub fn hear(&mut self, input: &SteerEvent) {
        self.now = Some(Ask { run: self.run, voice: input.utterance.map(|u| (input.session, u)), text: input.text.clone() });
    }

    /// Peut-on vider la toile ? Sans demande connue (outil appelé de l'extérieur), rien ne change.
    pub fn allowed(&self) -> bool {
        let Some(now) = &self.now else { return true };
        let spoken = |d: &Ask| d.voice.is_some() && d.voice == now.voice;
        let same: Vec<&Ask> = self.drawn.iter().filter(|d| d.run == now.run || spoken(d)).collect();
        if same.is_empty() { return self.drawn.is_empty() || self.wants(&now.text); }
        same.iter().all(|d| match added(&now.text, &d.text) {
            // Ce que l'utilisateur a ajouté depuis le dessin.
            Some(more) => asks_for_drawing(more),
            // Même phrase mieux entendue : rien de neuf. Autre phrase pendant la même tâche : à elle de le demander.
            None => !spoken(d) && asks_for_drawing(&now.text),
        })
    }

    /// Le premier trait est posé : cette demande a eu son dessin.
    pub fn drew(&mut self) {
        if let Some(now) = &self.now && self.drawn.last() != Some(now) {
            if self.drawn.len() > 11 { self.drawn.remove(0); }
            self.drawn.push(now.clone());
        }
    }

    pub fn done_now(&self) -> bool { self.drawn.iter().any(|d| d.run == self.run) }
}

/// Un seul dessin à la fois sur la toile : le nouveau fait poser le crayon à l'ancien, puis attend qu'il l'ait fait.
pub struct Turn { over: std::sync::Arc<std::sync::atomic::AtomicBool>, _pencil: parking_lot::MutexGuard<'static, ()> }
static PENCIL: parking_lot::Mutex<()> = parking_lot::Mutex::new(());
static LAST: parking_lot::Mutex<Option<std::sync::Arc<std::sync::atomic::AtomicBool>>> = parking_lot::Mutex::new(None);
impl Turn {
    pub fn take() -> Self {
        let over = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        if let Some(old) = LAST.lock().replace(over.clone()) { old.store(true, std::sync::atomic::Ordering::SeqCst); }
        Self { over, _pencil: PENCIL.lock() }
    }
    pub fn over(&self) -> bool { self.over.load(std::sync::atomic::Ordering::SeqCst) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_drawing_waits_for_the_old_one_to_stop() {
        let first = std::thread::spawn(|| {
            let turn = Turn::take();
            let t = std::time::Instant::now();
            while !turn.over() { assert!(t.elapsed().as_secs() < 5, "never told to stop"); std::thread::sleep(std::time::Duration::from_millis(2)); }
        });
        std::thread::sleep(std::time::Duration::from_millis(60));
        let second = Turn::take();
        assert!(!second.over());
        first.join().unwrap();
    }

    fn say(o: &mut OneDrawing, text: &str, utterance: u64) { o.hear(&SteerEvent::voice_final(text, 1).in_session(1).in_utterance(utterance)); }

    #[test]
    fn one_request_gets_one_drawing() {
        let mut o = OneDrawing::default();
        assert!(o.allowed(), "no known request: an outside tool call");
        o.begin();
        say(&mut o, "Dessine un pion", 1);
        assert!(o.allowed());
        assert!(o.allowed(), "a call that failed before the first stroke may be tried again");
        o.drew();
        for _ in 0..5 { assert!(!o.allowed()); }
        // La même phrase, réentendue ou complétée par un commentaire.
        say(&mut o, "Dessine un pion noir.", 1);
        assert!(!o.allowed());
        say(&mut o, "Dessine un pion. Oui, tu as raté la tête", 2);
        assert!(!o.allowed());
        // Une vraie demande pendant la tâche : un dessin, pas deux.
        say(&mut o, "Dessine un pion. Refais-le en plus gros", 3);
        assert!(o.allowed());
        o.drew();
        assert!(!o.allowed());
        // Retour à la première tâche après une interruption.
        say(&mut o, "Dessine un pion", 1);
        assert!(!o.allowed());
    }

    #[test]
    fn the_end_of_a_sentence_does_not_draw_again() {
        let mut o = OneDrawing::default();
        o.begin();
        say(&mut o, "Dessine un pion", 7);
        o.drew();
        // Fin de la même phrase, arrivée après la tâche.
        o.begin();
        say(&mut o, "Dessine un pion.", 7);
        assert!(!o.allowed());
        say(&mut o, "Dessine un pion, et dessine un cavalier", 7);
        assert!(o.allowed());
    }

    #[test]
    fn an_offer_from_sky_accepts_any_agreement() {
        let after = |offer: &str, said: &str| {
            let mut o = OneDrawing::default();
            o.begin(); say(&mut o, "Dessine un échiquier", 1); o.drew();
            o.told(offer);
            o.begin(); say(&mut o, said, 2);
            o.allowed()
        };
        // Ses phrases exactes.
        assert!(after("Je le refais avec un fond contrasté et l'échiquier à gauche ?", "Bah écoute, vas-y, impressionne-moi"));
        assert!(after("Le smiley est raté. Je le refais ?", "Ouais, l'échec y est, faut le refaire, ouais"));
        for yes in ["Oui", "Ouais grave", "Pourquoi pas", "Carrément", "Allez fonce", "Ok ça marche", "Bah oui évidemment vas-y fais-toi plaisir", "D'accord", "Exactement"] { assert!(after("Je le refais ?", yes), "{yes}"); }
        for no in ["Non", "Non merci", "Laisse tomber", "Pas maintenant", "Oui mais pas tout de suite", "C'est bon laisse", "Ouvre YouTube"] { assert!(!after("Je le refais ?", no), "{no}"); }
        // Sans proposition, un « ouais » perdu au milieu d'une phrase ne redessine rien.
        assert!(!after("Échiquier dessiné.", "Ouais c'est pas mal je trouve ça bien"));
        assert!(after("Échiquier dessiné.", "Faut le refaire"));
        // La proposition ne vaut que pour la réponse suivante.
        let mut o = OneDrawing::default();
        o.begin(); say(&mut o, "Dessine un pion", 1); o.drew(); o.told("Je le refais ?");
        o.begin(); say(&mut o, "Il est quelle heure en ce moment à Tokyo", 2); o.told("Il est 3 h.");
        o.begin(); say(&mut o, "Ah ouais c'est bien tard dis donc", 3);
        assert!(!o.allowed());
    }

    #[test]
    fn later_requests_decide() {
        for (said, want) in [
            ("Dessine un pion", true), ("Dessine autre chose", true), ("Refais-le", true), ("C'est raté, recommence", true), ("Tu as raté le pion, refais-le", true),
            ("Fais-moi un château", true), ("Mets un chat à la place", true), ("Oui", true), ("Oui vas-y", true), ("Efface tout", true), ("Tu peux redessiner le pion ?", true), ("Je veux un truc plus beau", true),
            ("C'est moche", false), ("Tu as mal dessiné la tête", false), ("Pourquoi tu redessines ?", false), ("Ne refais pas le dessin", false), ("Arrête de redessiner", false),
            ("Tu redessines trop", false), ("Oui, merci", false), ("Ouvre YouTube", false), ("Le dessin est raté", false), ("Super", false),
        ] {
            let mut o = OneDrawing::default();
            o.begin(); say(&mut o, "Dessine un pion", 1); o.drew();
            o.begin(); say(&mut o, said, 2);
            assert_eq!(o.allowed(), want, "{said}");
        }
    }
}
