//! « Stop », « arrête tout », « oh non pas là » : compris ici, sans modèle, dès les premiers mots.
//! Pendant une action, on fige d'abord et on comprend ensuite : `partial` dit quand figer, `whole` décide à la fin de la phrase.
use crate::french::fold;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heard {
    /// Un arrêt, sans doute possible.
    Stop,
    /// Une surprise ou une question inquiète : s'arrêter et écouter.
    Listen,
    /// Peut-être un arrêt. Figer, et regarder la suite ou le sens.
    Unsure,
    /// Autre chose : l'action continue.
    Other,
}
use Heard::*;

const CORE: &[&str] = &["stop", "stoppe", "stoppes", "stopper", "stoppez", "stope", "stopp", "stops", "arrete", "arretes", "arretez", "arreter", "arret", "arette", "arrette", "halte", "freeze", "abort", "cancel", "annule", "annules", "annulez", "basta"];
/// Mots qui entourent un arrêt sans rien demander d'autre.
const AROUND: &[&str] = &["sky", "skai", "skye", "hey", "he", "eh", "oh", "ah", "ho", "hop", "non", "no", "nan", "nope", "mais", "bon", "ben", "bah", "ok", "okay", "allez", "euh", "tout", "tous", "toi", "vous", "ca", "cela", "la", "ici", "maintenant", "de", "suite", "vite", "immediatement", "net", "direct", "stp", "svp", "s", "il", "te", "plait", "please", "now", "it", "this", "that", "everything", "all", "right", "there", "wesh", "putain", "merde", "puree", "mec", "frere", "frerot", "bro", "gros", "man", "dude", "attends", "attend", "wait", "je", "j", "ai", "dit", "t", "dis", "i", "said", "tu", "you", "peux", "can", "deja", "et", "and", "un", "peu", "coup", "du", "vraiment", "just", "juste", "moi", "me", "d", "faut", "on", "completely", "completement", "whoa", "yo", "minute"];
/// Ce qu'il fait lui-même : « arrête le dessin » est un arrêt, « arrête la musique » non.
const SELF: &[&str] = &["dessin", "dessins", "partie", "jeu", "mission", "tache", "action", "drawing", "game", "task", "le", "l", "ton", "ta", "cette", "ce", "the", "your"];
const DOING: &[&str] = &["cliquer", "clique", "taper", "ecrire", "dessiner", "jouer", "bouger", "toucher", "faire", "envoyer", "supprimer", "effacer", "ouvrir", "fermer", "chercher", "travailler", "continuer", "scroller", "defiler", "remplir", "deplacer", "clicking", "typing", "drawing", "playing", "moving", "doing", "sending", "deleting", "opening", "scrolling", "working", "writing", "touching"];
/// Phrases entières, sans mot d'arrêt.
const PHRASES: &[&str] = &["ca suffit", "ca suffira", "touche plus", "touche plus rien", "touche plus a rien", "touche a rien", "touche rien", "touche pas", "touche pas a ca", "touche pas ca", "touche pas a rien", "bouge plus", "bouge pas", "fais plus rien", "fais rien", "fait plus rien", "clique plus", "clique pas", "clique pas la", "envoie pas", "envoie pas ca", "l envoie pas", "supprime pas", "supprime pas ca", "ecris plus", "efface pas", "efface pas ca", "laisse", "lache la souris", "lache ma souris", "lache tout", "lache ca", "rends moi la souris", "rends moi ma souris", "don t touch", "don t touch that", "don t touch anything", "don t move", "don t click", "don t click that", "don t send", "don t send it", "don t send that", "don t delete", "don t delete it", "don t delete that", "don t do that", "don t do it", "hands off", "that s enough", "enough", "hold it", "knock it off", "quit it", "leave it", "let go", "let go of the mouse", "give me the mouse back", "give me back the mouse"];
/// Il a vu quelque chose : on se fige et on écoute.
const ALARM: &[&str] = &["attends", "attend", "attendez", "wait", "wait a second", "wait a minute", "hold on", "hold up", "whoa", "woah", "wow", "non", "nan", "no", "nope", "pas la", "pas ca", "pas ici", "pas celui la", "pas celle la", "pas ce dossier", "pas ce fichier", "pas cette fenetre", "pas dans ce dossier", "pas dans celui la", "pas lui", "pas elle", "pas a lui", "pas a elle", "not there", "not that", "not that one", "not this one", "not him", "not her", "not here", "not this", "eh oh", "he oh", "ho la", "ola", "oula", "houla", "oulah", "minute", "une seconde", "deux secondes", "c est pas ca", "c est pas la", "c est pas bon", "mauvais dossier", "mauvaise fenetre", "wrong folder", "wrong one", "wrong window", "that s wrong", "n importe quoi", "tu fais n importe quoi", "qu est ce que tu fous", "tu fous quoi", "c est quoi ce bordel", "what the hell", "what the fuck", "oups", "oops", "aie"];
/// « Wesh, tu fais quoi là » n'est pas « tu fais quoi ? » : la même question, inquiète.
const WORRY: &[&str] = &["wesh", "mais", "non", "oh", "he", "eh", "putain", "merde", "attends", "attend", "ho", "wait", "whoa", "no", "hey", "puree", "nan"];
const DOES: &[&str] = &["tu fais quoi", "tu vas ou", "tu ouvres quoi", "tu cliques ou", "tu ecris quoi", "tu envoies quoi", "tu supprimes quoi", "tu effaces quoi", "qu est ce que tu fais", "qu est ce que tu fabriques", "pourquoi tu fais ca", "pourquoi tu vas la", "pourquoi tu ouvres ca", "what are you doing", "where are you going", "why are you doing that", "why are you opening that"];
/// Mots qui peuvent finir une phrase d'alarme.
const TAIL: &[&str] = &["la", "ca", "du coup", "there", "sky", "frere", "mec", "bro", "gros", "man", "toi", "exactement", "encore", "hein", "tout"];

fn words(text: &str) -> Vec<String> {
    fold(text).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}
fn within(w: &str, list: &[&str]) -> bool { list.contains(&w) }

/// Ces mots, à eux seuls, disent d'arrêter.
fn is_stop(w: &[String]) -> bool {
    if w.is_empty() || w.len() > 14 { return false; }
    let line = w.join(" ");
    if let Some(at) = w.iter().position(|x| within(x, CORE)) {
        // « Ne t'arrête pas », « n'arrête pas », « don't stop » : tout le contraire.
        if w[..at].iter().any(|x| matches!(x.as_str(), "ne" | "n" | "don" | "dont" | "never" | "jamais")) || w[at..].iter().any(|x| matches!(x.as_str(), "pas" | "jamais")) { return false; }
        if w.iter().all(|x| within(x, CORE) || within(x, AROUND)) { return !quoted(w, at); }
        if w[..at].iter().all(|x| within(x, AROUND) || within(x, CORE)) {
            let rest: Vec<&str> = w[at + 1..].iter().map(String::as_str).filter(|x| !within(x, CORE)).collect();
            let named = rest.iter().any(|x| within(x, &SELF[..11]));
            if named && rest.iter().all(|x| within(x, SELF) || within(x, AROUND)) { return true; }
            let doing = rest.iter().position(|x| within(x, DOING)).filter(|i| rest[..*i].iter().all(|x| within(x, AROUND)));
            if doing.is_some_and(|i| rest[i + 1..].iter().all(|x| within(x, AROUND) || within(x, &["partout", "rien", "bien", "what", "re", "anything", "things", "stuff"]))) { return true; }
            if ["ce que tu fais", "ce que t es en train de faire", "ce que tu es en train de faire", "what you re doing", "what you are doing"].iter().any(|p| rest.join(" ") == *p || rest.join(" ") == format!("{p} la")) { return true; }
        }
        return false;
    }
    let bare = line.trim_start_matches("ne ").trim_start_matches("n ");
    let core = strip(bare);
    PHRASES.iter().any(|p| core == *p || core.strip_prefix("ne ").is_some_and(|c| c == *p))
}
/// « Il a dit stop » : quelqu'un d'autre. « J'ai dit stop » : lui.
fn quoted(w: &[String], at: usize) -> bool { w[..at].windows(2).any(|p| p[1] == "dit" && !matches!(p[0].as_str(), "ai" | "je" | "t")) }

/// Un mot d'arrêt à la fin, qui n'est ni nié (« don't stop ») ni un simple nom (« le panneau stop »).
fn ends_on_stop(w: &[String]) -> bool {
    let Some((last, before)) = w.split_last() else { return false };
    within(last, &CORE[..17]) && !before.iter().any(|x| matches!(x.as_str(), "ne" | "n" | "don" | "dont" | "never" | "jamais"))
        && !before.last().is_some_and(|x| within(x, &["un", "une", "le", "l", "les", "des", "a", "an", "the", "panneau", "bouton", "mot", "sign", "button", "word", "ecris", "ecrit", "type", "write", "full"]))
}

/// Sans les petits mots du début et de la fin.
fn strip(line: &str) -> String {
    let lead = ["sky", "hey", "he", "eh", "oh", "ah", "mais", "bon", "wesh", "putain", "merde", "euh", "ok", "allez", "attends", "non", "nan", "no", "wait", "mec", "frere", "bro", "please", "puree", "stp"];
    let mut s = line.trim();
    loop {
        let before = s;
        if PHRASES.contains(&s) || ALARM.contains(&s) { return s.into(); }
        if let Some((a, b)) = s.split_once(' ') && lead.contains(&a) { s = b; }
        else { for t in TAIL { if let Some(r) = s.strip_suffix(t).and_then(|r| r.strip_suffix(' ')) { s = r; break; } } }
        if s == before { return s.into(); }
    }
}
fn is_alarm(w: &[String]) -> bool {
    if w.is_empty() || w.len() > 14 { return false; }
    let line = w.join(" ");
    // « Non non non », « attends attends », « oh non ».
    if w.iter().all(|x| within(x, &["non", "nan", "no", "attends", "attend", "wait", "oh", "he", "eh", "ho", "ah", "hey", "sky", "mais", "whoa", "wow", "nope", "la", "putain", "merde", "wesh", "euh", "ola", "oula", "houla", "deux", "secondes", "une", "seconde", "minute", "stp", "mec", "frere", "bro"])) {
        return w.iter().any(|x| within(x, &["non", "nan", "no", "attends", "attend", "wait", "whoa", "nope", "ola", "oula", "houla", "minute"])) || matches!(line.as_str(), "eh oh" | "he oh" | "oh oh" | "ho la" | "he ho" | "eh ho" | "oh la" | "oh la la" | "putain non");
    }
    if ALARM.contains(&strip(&line).as_str()) { return true; }
    let worried = w.iter().take(3).any(|x| within(x, WORRY));
    worried && DOES.iter().any(|p| strip(&line) == *p)
}

fn clauses(text: &str) -> Vec<&str> { text.split(['.', ',', '!', '?', ';', '…', ':']).map(str::trim).filter(|c| !c.is_empty()).collect() }

/// La phrase n'est pas finie. `Unsure` ou `Listen` : figer tout de suite, la suite dira.
pub fn partial(text: &str) -> Heard {
    let w = words(text);
    // Deux mots d'arrêt de suite : personne ne dit ça pour autre chose.
    if is_stop(&w) { return if w.iter().filter(|x| within(x, CORE)).count() >= 2 { Stop } else { Unsure }; }
    if is_alarm(&w) { return Unsure; }
    if let Some(last) = clauses(text).last().map(|c| words(c)) && last.len() < w.len() && (is_stop(&last) || is_alarm(&last)) { return Unsure; }
    // « ... bref voilà, stop » sans ponctuation : le dernier mot suffit pour figer.
    if ends_on_stop(&w) { return Unsure; }
    Other
}

/// La phrase est finie.
pub fn whole(text: &str) -> Heard {
    let w = words(text);
    if is_stop(&w) { return Stop; }
    if is_alarm(&w) { return Listen; }
    let parts = clauses(text);
    if parts.len() > 1 {
        let each: Vec<Vec<String>> = parts.iter().map(|c| words(c)).collect();
        let last = &each[each.len() - 1];
        // « ... bref. Stop, arrête-toi ! » : ce qui compte, c'est comment ça finit.
        if is_stop(last) { return Stop; }
        // « Arrête, c'est pas le bon dossier » : un arrêt et sa raison. « Stop, ouvre plutôt Discord » : un nouvel ordre.
        if is_stop(&each[0]) { return if each[1..].iter().flatten().any(|x| crate::french::is_order(x) && !within(x, CORE)) { Other } else { Stop }; }
        if each.iter().all(|c| is_alarm(c) || is_stop(c) || DOES.contains(&strip(&c.join(" ")).as_str())) { return Listen; }
        if is_alarm(last) { return Unsure; }
    }
    // Un mot d'arrêt perdu à la fin d'une phrase sans ponctuation : le sens décidera.
    if ends_on_stop(&w) { return Unsure; }
    Other
}

/// « Stop ! Ouvre plutôt Discord » : ce qu'il veut à la place, une fois l'arrêt fait.
pub fn after_stop(text: &str) -> Option<String> {
    let mut rest = text.trim();
    loop {
        let cut = rest.find(['.', ',', '!', '?', ';', '…'])?;
        if !is_stop(&words(&rest[..cut])) { return None; }
        rest = rest[cut..].trim_start_matches(|c: char| !c.is_alphanumeric());
        let next = clauses(rest).first().map(|c| words(c)).unwrap_or_default();
        if !is_stop(&next) { return next.iter().any(|x| crate::french::is_order(x)).then(|| rest.to_string()); }
    }
}

/// Une phrase dite pendant l'action, qui n'est ni un ordre clair ni une question calme, mais où l'on entend un refus ou une crainte.
pub fn uneasy(text: &str) -> bool {
    let w = words(text);
    // « Attends que la page charge » : une consigne, pas une alarme.
    if w.windows(2).any(|p| within(&p[0], &["attends", "attend", "wait"]) && within(&p[1], &["que", "qu", "la", "le", "les", "l", "jusqu", "jusque", "for", "until", "till"])) { return false; }
    !w.is_empty() && w.len() <= 16 && !w.iter().any(|x| crate::french::is_order(x) && !within(x, CORE))
        && w.iter().any(|x| within(x, &["non", "nan", "no", "pas", "attends", "wait", "not", "wrong", "mauvais", "mauvaise", "surtout", "jamais", "putain", "merde", "wesh", "danger", "careful", "attention", "fuck", "shit", "hein"])
            // « Arrête avec mes photos » inquiète ; « arrête la musique » est un ordre.
            || w.windows(2).any(|p| within(&p[0], CORE) && within(&p[1], &["avec", "dans", "parce", "pourquoi", "je", "y", "c", "mes", "with", "in", "because", "i", "my", "sur"])))
}

#[cfg(test)]
#[path = "words_tests.rs"]
mod tests;
