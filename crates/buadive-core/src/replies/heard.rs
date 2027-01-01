//! « Réponds à Paul à ma place », « réponds toujours à ma place sur WhatsApp », « arrête de répondre à ma place ».
use super::Right;
use crate::french::fold;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said { Allow { right: Right, always: bool }, Forbid(Option<Right>), List, /// Ce qu'il sait de sa façon d'écrire.
    Styles, ForgetStyle(Option<String>) }
use Said::*;

const APPS: &[(&str, &str)] = &[("discord", "Discord"), ("whatsapp", "WhatsApp"), ("whats app", "WhatsApp"), ("watsapp", "WhatsApp"), ("telegram", "Telegram"), ("messenger", "Messenger"), ("instagram", "Instagram"), ("insta", "Instagram"), ("snapchat", "Snapchat"), ("snap", "Snapchat"), ("slack", "Slack"), ("teams", "Teams"), ("signal", "Signal"), ("steam", "Steam")];
/// « ... à ma place » : l'expression qui fait toute la différence avec « réponds-lui que oui ».
const INSTEAD: &[&str] = &["a ma place", "pour moi tout seul", "in my place", "on my behalf", "as me", "for me automatically", "instead of me"];
const EVER: &[&str] = &["toujours", "tout le temps", "a chaque fois", "automatiquement", "desormais", "a partir de maintenant", "always", "every time", "automatically", "from now on"];

pub fn hear(raw: &str) -> Option<Said> {
    if raw.chars().count() > 160 { return None; }
    let w: Vec<String> = fold(raw).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect();
    let l = format!(" {} ", w.join(" "));
    let has = |list: &[&str]| list.iter().any(|x| l.contains(&format!(" {x} ")));
    if has(&["ma facon d ecrire", "mon style d ecriture", "comment j ecris", "how i write", "my writing style"]) {
        if has(&["oublie", "efface", "supprime", "forget", "erase", "delete"]) { return Some(ForgetStyle(after(raw, &["à", "avec", "to", "with"]))); }
        if has(&["montre", "dis moi", "c est quoi", "tu sais quoi", "qu est ce que tu sais", "show", "what do you know"]) { return Some(Styles); }
        return None;
    }
    if !has(INSTEAD) || !has(&["reponds", "repondre", "repond", "repondes", "reply", "answer", "respond", "replying", "answering"]) { return None; }
    if has(&["a qui tu reponds", "tu reponds a qui", "a qui tu peux repondre", "tu peux repondre a qui", "who do you reply", "who can you reply", "who do you answer"]) { return Some(List); }
    let app = APPS.iter().find(|(a, _)| l.contains(&format!(" {a} "))).map_or(String::new(), |(_, n)| n.to_string());
    let person = after(raw, &["à", "a", "aux", "to"]).unwrap_or_default();
    let everyone = has(&["tout le monde", "a tous", "everyone", "everybody", "anyone"]);
    let right = Right { person: if everyone { String::new() } else { person }, app };
    let none = right.person.is_empty() && right.app.is_empty();
    // « Arrête de répondre », « ne réponds plus », « tu n'as plus le droit ».
    if has(&["arrete", "arretes", "ne reponds plus", "reponds plus", "ne reponds pas", "reponds pas", "plus le droit", "stop", "don t", "do not", "no longer", "not allowed"]) { return Some(Forbid((!none).then_some(right))); }
    // Une question ou une phrase plus riche va au modèle, qui comprend la suite.
    if none || has(&["que", "qui", "si", "quand", "et", "that", "if", "when", "and"]) && !has(EVER) && !has(&["tu peux", "tu as le droit", "you can", "you may"]) { return None; }
    Some(Allow { always: has(EVER) || right.person.is_empty(), right })
}

/// Le nom propre qui suit un de ces mots, écrit comme il l'a dit.
fn after(raw: &str, links: &[&str]) -> Option<String> {
    const NOT: &[&str] = &["ma", "mon", "chaque", "partir", "tous", "tout", "qui", "everyone", "everybody", "my", "me", "someone", "le", "la", "les"];
    let w: Vec<&str> = raw.split(|c: char| c.is_whitespace() || matches!(c, ',' | '.' | '!' | '?' | '-' | ':')).filter(|w| !w.is_empty()).collect();
    let known = |x: &str| APPS.iter().any(|(a, _)| *a == fold(x));
    let at = (0..w.len().saturating_sub(1)).find(|i| links.contains(&w[*i].to_lowercase().as_str()) && !NOT.contains(&fold(w[*i + 1]).as_str()) && !known(w[*i + 1]))?;
    let mut name = vec![w[at + 1]];
    // Un nom de famille, seulement s'il a une majuscule.
    if let Some(next) = w.get(at + 2) && next.chars().next().is_some_and(char::is_uppercase) && !known(next) && w[at + 1].chars().next().is_some_and(char::is_uppercase) { name.push(next); }
    Some(name.join(" ").trim_matches(|c: char| !c.is_alphanumeric()).to_string()).filter(|n| !n.is_empty())
}

#[test]
fn permission_to_answer_is_given_and_taken_back_by_voice() {
    let r = |p: &str, a: &str| Right { person: p.into(), app: a.into() };
    for (t, want) in [
        ("Réponds à Paul à ma place", Allow { right: r("Paul", ""), always: false }), ("Tu peux répondre à Léa Martin à ma place sur Discord ?", Allow { right: r("Léa Martin", "Discord"), always: false }),
        ("Réponds toujours à Karim à ma place sur WhatsApp", Allow { right: r("Karim", "WhatsApp"), always: true }), ("À partir de maintenant réponds à ma place sur Discord", Allow { right: r("", "Discord"), always: true }),
        ("You can always reply to Sam on my behalf", Allow { right: r("Sam", ""), always: true }), ("Reply to Emma as me on Telegram", Allow { right: r("Emma", "Telegram"), always: false }),
        ("Arrête de répondre à ma place", Forbid(None)), ("Ne réponds plus à Paul à ma place", Forbid(Some(r("Paul", "")))), ("Stop replying on my behalf on Discord", Forbid(Some(r("", "Discord")))),
        ("À qui tu réponds à ma place ?", List), ("Montre ce que tu sais de ma façon d'écrire", Styles), ("Oublie ma façon d'écrire", ForgetStyle(None)), ("Oublie ma façon d'écrire à Paul", ForgetStyle(Some("Paul".into()))),
    ] { assert_eq!(hear(t), Some(want), "{t}"); }
    for t in ["Réponds à Paul que j'arrive", "Réponds-lui oui", "Réponds à la question", "Écris un mail à Paul", "Paul a répondu à ma place", "Answer the question"] {
        assert!(!matches!(hear(t), Some(Allow { .. })), "{t}: {:?}", hear(t));
    }
}
