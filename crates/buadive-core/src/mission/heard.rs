//! Ce qu'il dit pendant l'arrêt : questions sur ce qui a été fait, « reprends », « laisse tomber ». Un raccourci :
//! tout ce qui n'est pas reconnu ici est compris par le sens (aside.rs), avec les mêmes faits.
use super::Kind;
use crate::french::fold;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask { Doing, Next, Touched(Option<Kind>), Resume(Option<String>), Drop, /// « Montre-moi le journal »
    Journal, EraseJournal }

fn words(text: &str) -> Vec<String> { fold(text).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect() }
const SMALL: &[&str] = &["sky", "hey", "he", "ok", "okay", "bon", "ben", "bah", "alors", "et", "la", "du", "coup", "mais", "c", "est", "s", "il", "te", "plait", "stp", "please", "attends", "dis", "moi", "euh", "wesh", "mec", "frere", "bro", "en", "fait", "but", "ah", "oh", "just", "so", "then", "now", "exactement", "au", "juste", "wait", "voila", "parfait", "nickel", "super", "cool", "maintenant", "well", "right", "alright", "allez", "hop"];
fn lean(w: &[String]) -> Vec<&str> { w.iter().map(String::as_str).filter(|x| !SMALL.contains(x)).collect() }

const GO: &[&str] = &["vas y", "vasy", "va y", "reprends", "reprend", "reprendre", "continue", "continues", "tu peux reprendre", "tu peux continuer", "tu peux y aller", "peux reprendre", "peux continuer", "y aller", "on reprend", "on continue", "bon continue", "bon reprends", "relance", "remets toi", "remets toi au travail", "fonce", "go", "go on", "go ahead", "resume", "carry on", "keep going", "you can continue", "you can resume", "can continue", "can resume", "you can go on", "proceed", "vas y reprends", "vas y continue", "vas y tu peux reprendre", "vas y tu peux continuer", "bon vas y", "reprends ou tu en etais", "reprends ou t en etais", "continue ce que tu faisais", "reprends ce que tu faisais", "pick up where you left off", "go go", "yes go on", "oui vas y", "oui reprends", "oui continue", "bon", "c bon", "safe", "tranquille", "that s fine", "that s fine continue", "good to go"];
/// « Mais ne va pas dans... », « sans toucher à... » : la suite est l'interdit.
const BUT: &[&str] = &["ne va pas dans", "va pas dans", "ne touche pas a", "touche pas a", "ne touche pas aux", "touche pas aux", "ne touche pas au", "touche pas au", "n ouvre pas", "ouvre pas", "ne va pas sur", "va pas sur", "sans aller dans", "sans toucher a", "sans toucher au", "sans toucher aux", "sans ouvrir", "evite", "pas dans", "pas le dossier", "laisse", "don t go in", "don t go into", "don t touch", "don t open", "without touching", "without going into", "without opening", "stay out of", "avoid", "not in"];
const LEAVE: &[&str] = &["laisse tomber", "laisse", "oublie", "oublie ca", "abandonne", "annule", "annule tout", "annule la mission", "abandonne la mission", "laisse tomber la mission", "on oublie", "on laisse tomber", "stop laisse tomber", "non laisse tomber", "ne reprends pas", "reprends pas", "c est mort", "forget it", "drop it", "never mind", "nevermind", "cancel it", "cancel the mission", "abandon it", "leave it", "don t resume", "forget about it", "non", "non merci"];

fn asks(w: &[&str], tense: &[&str]) -> bool { let l = format!(" {} ", w.join(" ")); tense.iter().any(|t| l.contains(&format!(" {t} "))) }

/// Pendant l'arrêt seulement : « vas-y » n'a pas ce sens le reste du temps.
pub fn hear(text: &str) -> Option<Ask> {
    let all = words(text);
    if all.is_empty() || all.len() > 28 { return None; }
    let (w, line) = (lean(&all), all.join(" "));
    let bare = w.join(" ");
    // « C'est bon » seul : tout est dans les petits mots.
    if bare.is_empty() { return matches!(line.as_str(), "c est bon" | "ok c est bon" | "bon c est bon" | "ok" | "okay" | "allez" | "parfait" | "c est bon la").then_some(Ask::Resume(None)); }
    if LEAVE.iter().any(|p| bare == *p || line == *p) { return Some(Ask::Drop); }
    if let Some(ask) = resume(text, &all) { return Some(ask); }
    question(&w, &all, text)
}
fn resume(text: &str, all: &[String]) -> Option<Ask> {
    // Où commence l'interdit, en mots du texte d'origine.
    let cut = (1..all.len()).find_map(|i| BUT.iter().filter(|b| all[i..].join(" ").starts_with(&format!("{b} "))).map(|b| b.split(' ').count()).max().map(|n| (i, n)));
    let head = lean(&all[..cut.map_or(all.len(), |c| c.0)]).join(" ");
    let small = all[..cut.map_or(all.len(), |c| c.0)].join(" ");
    let go = GO.contains(&head.as_str()) || ["reprends ou", "continue ou", "reprend ou", "resume where", "continue where"].iter().any(|p| head.starts_with(p)) && all.len() <= 9 || head.is_empty() && matches!(small.as_str(), "c est bon mais" | "ok mais" | "c est bon" | "ok");
    if !go { return None; }
    let Some((i, n)) = cut else { return Some(Ask::Resume(None)) };
    let spans = spans(text);
    let from = spans.get(i + n)?.0;
    let said = text[from..].trim().trim_end_matches(['.', '!', '?', ' ']);
    Some(Ask::Resume((!said.is_empty()).then(|| said.to_string())))
}
fn spans(text: &str) -> Vec<(usize, usize)> {
    let (mut out, mut open) = (vec![], None);
    for (i, c) in text.char_indices() { match (c.is_alphanumeric(), open) { (true, None) => open = Some(i), (false, Some(s)) => { out.push((s, i)); open = None; } _ => {} } }
    if let Some(s) = open { out.push((s, text.len())); }
    out
}

/// Vraies aussi quand rien n'est arrêté : « t'as envoyé quoi ? » parle alors de la dernière mission.
fn question(w: &[&str], all: &[String], text: &str) -> Option<Ask> {
    if w.len() > 14 || w.first().is_some_and(|x| crate::french::is_order(x) && !matches!(*x, "montre" | "affiche" | "ouvre" | "efface" | "vide" | "stop")) { return None; }
    let w: Vec<&str> = all.iter().map(String::as_str).collect();
    let w = w.as_slice();
    if w.iter().any(|x| *x == "journal") && asks(w, &["tes actions", "tes missions", "missions", "actions", "ce que tu as fait", "ton journal", "mission journal", "action log", "your journal"]) {
        return Some(if w.iter().any(|x| matches!(*x, "efface" | "vide" | "supprime" | "erase" | "clear")) { Ask::EraseJournal } else { Ask::Journal });
    }
    let what = text.contains('?') || w.iter().any(|x| matches!(*x, "quoi" | "qu" | "que" | "quel" | "quels" | "quelle" | "quelles" | "what" | "which" | "ou" | "qui" | "who" | "quelque" | "anything"));
    if !what { return None; }
    if asks(w, &["allais", "t allais", "voulais", "comptais", "prevois", "prevu", "comptes", "vas faire", "allais tu", "going to", "were you about", "about to", "planning", "la suite", "suite", "next", "apres"]) { return Some(Ask::Next); }
    if asks(w, &["as envoye", "envoye", "ecrit a", "did you send", "sent", "have you sent"]) { return Some(Ask::Touched(Some(Kind::Send))); }
    if asks(w, &["fichier", "fichiers", "dossier", "dossiers", "file", "files", "folder", "folders"]) && asks(w, &["touche", "ouvert", "modifie", "supprime", "deplace", "change", "did you", "touched", "opened"]) { return Some(Ask::Touched(Some(Kind::File))); }
    if asks(w, &["touche", "t as fait", "as fait", "as ouvert", "as clique", "as modifie", "as change", "as supprime", "as efface", "as deplace", "did you touch", "did you do", "did you change", "did you open", "did you click", "did you delete", "have you done", "have you touched", "touched"]) { return Some(Ask::Touched(None)); }
    if asks(w, &["tu fais", "tu faisais", "t etais en train", "tu etais en train", "etais en train", "t en etais ou", "tu en etais ou", "en etais ou", "were you doing", "are you doing"]) { return Some(Ask::Doing); }
    None
}
pub fn about_the_past(text: &str) -> Option<Ask> {
    let all = words(text);
    question(&lean(&all), &all, text).filter(|a| matches!(a, Ask::Touched(_) | Ask::Journal | Ask::EraseJournal))
}
