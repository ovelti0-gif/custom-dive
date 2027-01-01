//! « Ne va jamais dans mon dossier Travail », « n'ouvre jamais WhatsApp », « tu peux retourner dans Travail ». Un raccourci :
//! une autre tournure passe par l'IA, qui a l'outil `off_limits`.
use crate::french::fold;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask { Forbid { what: String, folder: bool }, Allow(String), Show }

const FORBID: &[(&str, bool)] = &[
    ("ne va jamais dans", true), ("va jamais dans", true), ("ne va plus jamais dans", true), ("va plus jamais dans", true), ("n entre jamais dans", true), ("tu n as pas le droit d aller dans", true), ("t as pas le droit d aller dans", true), ("interdit d aller dans", true), ("tu ne vas jamais dans", true), ("tu vas jamais dans", true),
    ("ne touche jamais a", true), ("touche jamais a", true), ("ne touche jamais au", true), ("touche jamais au", true), ("ne touche jamais aux", true), ("touche jamais aux", true), ("ne touche plus jamais a", true), ("touche plus jamais a", true),
    ("n ouvre jamais", false), ("ouvre jamais", false), ("n ouvre plus jamais", false), ("ouvre plus jamais", false), ("ne va jamais sur", false), ("va jamais sur", false), ("ne va plus jamais sur", false), ("va plus jamais sur", false), ("interdit d ouvrir", false), ("n utilise jamais", false), ("utilise jamais", false), ("ne regarde jamais", false), ("regarde jamais", false),
    ("never go in", true), ("never go into", true), ("never touch", true), ("stay out of", true), ("never open", false), ("never go on", false), ("never use", false), ("never look at", false), ("don t ever open", false), ("don t ever touch", true), ("don t ever go in", true),
];
const ALLOW: &[&str] = &["tu peux retourner dans", "tu peux aller dans", "tu peux de nouveau aller dans", "tu peux rouvrir", "tu peux de nouveau ouvrir", "tu as le droit d aller dans", "t as le droit d aller dans", "tu as de nouveau acces a", "enleve l interdiction sur", "enleve l interdit sur", "leve l interdiction sur", "you can go in", "you can go into", "you can open", "you may open", "allow"];
const AGAIN: &[&str] = &[" a nouveau", " de nouveau", " maintenant", " again", " now"];

pub fn hear(text: &str) -> Option<Ask> {
    let (mut line, spans) = line(text);
    for lead in ["sky ", "et ", "ok ", "bon ", "alors ", "s il te plait ", "please ", "au fait "] { if line.starts_with(lead) { line = format!("{}{}", " ".repeat(lead.len()), &line[lead.len()..]); } }
    let at = line.len() - line.trim_start().len();
    let body = line.trim();
    if ["c est quoi tes interdits", "quels sont tes interdits", "tu as le droit d aller ou", "t as le droit d aller ou", "montre tes interdits", "montre moi tes interdits", "ou tu n as pas le droit d aller", "ou t as pas le droit d aller", "what is off limits", "what s off limits", "show off limits"].contains(&body) { return Some(Ask::Show); }
    let rest = |n: usize| -> Option<String> { let from = *spans.get(at + n)?; let s = text[from..].trim().trim_end_matches(['.', '!', '?', ' ']); (!s.is_empty() && s.split_whitespace().count() <= 7 && !s.contains([',', ';'])).then(|| s.to_string()) };
    if let Some((p, folder)) = FORBID.iter().filter(|(p, _)| body.starts_with(&format!("{p} "))).max_by_key(|(p, _)| p.len()) {
        let what = rest(p.len() + 1)?;
        // « Ouvre jamais le dossier Travail » : un dossier, quel que soit le verbe.
        let f = fold(&what);
        let folder = f.contains("dossier") || f.contains("folder") || f.contains(['/', '\\']) || *folder && !APPS.iter().any(|a| f.ends_with(a));
        return Some(Ask::Forbid { what: name(&what), folder });
    }
    let p = ALLOW.iter().filter(|p| body.starts_with(&format!("{p} "))).max_by_key(|p| p.len())?;
    let mut what = rest(p.len() + 1)?;
    for a in AGAIN { if fold(&what).ends_with(a) && what.is_char_boundary(what.len() - a.len()) { what.truncate(what.len() - a.len()); } }
    // Sans interdit de ce nom, la phrase est une demande ordinaire (« tu peux ouvrir Paint »).
    let known = super::all();
    known.dossiers.iter().chain(&known.applis).any(|z| super::bare(z) == super::bare(&what)).then_some(Ask::Allow(what))
}
const APPS: &[&str] = &["discord", "whatsapp", "messenger", "instagram", "snapchat", "telegram", "gmail", "outlook", "steam", "spotify", "chrome", "opera", "edge", "firefox", "teams", "slack"];
/// « mon dossier Travail » : « Travail ». Un chemin reste entier.
fn name(said: &str) -> String {
    let mut s = said.trim();
    loop {
        let cut = ["le dossier ", "mon dossier ", "dossier ", "l'appli ", "l’appli ", "l'application ", "mes ", "mon ", "ma ", "les ", "le ", "la ", "my ", "the "].iter().find(|p| s.len() > p.len() && s.is_char_boundary(p.len()) && s[..p.len()].to_lowercase() == **p);
        match cut { Some(p) => s = &s[p.len()..], None => break }
    }
    s.strip_suffix(" folder").unwrap_or(s).trim().to_string()
}
/// La phrase pliée, et pour chaque octet l'endroit d'où il vient.
fn line(text: &str) -> (String, Vec<usize>) {
    let (mut out, mut from) = (String::new(), vec![]);
    for (i, c) in text.char_indices() {
        let f = if c.is_alphanumeric() { fold(&c.to_string()) } else { " ".into() };
        if f == " " && (out.is_empty() || out.ends_with(' ')) { continue; }
        for _ in 0..f.len() { from.push(i); }
        out.push_str(&f);
    }
    (out.trim_end().to_string(), from)
}
