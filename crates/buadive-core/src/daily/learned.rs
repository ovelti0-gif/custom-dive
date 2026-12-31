//! « Montre-moi ce que tu as appris », « oublie ça », « oublie tout sur Paint », « non, pas comme ça », « entraîne-toi ».
use crate::cards;
use crate::french::fold;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Learned {
    Show(Option<String>),
    ForgetLast,
    Forget(String),
    ForgetAll,
    /// « Non, pas comme ça » et, s'il l'a dit, comment faire.
    Wrong(Option<String>),
    /// S'entraîner. Rien n'est lancé sans une durée et un budget annoncés.
    Train { minutes: Option<u32>, on: Option<String> },
    /// « Où en est ton entraînement ? »
    Scores,
}

const POLITE: &[&str] = &["ok", "okay", "bon", "alors", "euh", "sky", "stp", "s il te plait", "s il te plaît", "vas y", "maintenant", "du coup", "hey", "allez", "dis"];

fn plain(text: &str) -> String {
    let mut p = fold(text).split(|c: char| !c.is_alphanumeric() && c != '.').map(|w| w.trim_matches('.')).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    loop {
        let before = p.clone();
        for a in POLITE {
            if let Some(r) = p.strip_prefix(&format!("{a} ")) { p = r.into(); }
            if let Some(r) = p.strip_suffix(&format!(" {a}")) { p = r.into(); }
        }
        if p == before { return p; }
    }
}

/// Le nom d'appli qui suit, sans article. Trois mots au plus, sinon c'est une phrase.
fn app(rest: &str) -> Option<String> {
    let mut r = rest.trim();
    for a in ["l appli ", "l application ", "le logiciel ", "le site ", "le ", "la ", "les ", "l "] { r = r.strip_prefix(a).unwrap_or(r); }
    (!r.is_empty() && r.split(' ').count() <= 3).then(|| r.to_string())
}

const SHOWS: &[&str] = &["ce que tu as appris", "ce que t as appris", "tout ce que tu as appris", "ce que tu sais faire tout seul", "tes fiches", "tes reflexes", "qu est ce que tu as appris", "qu est ce que t as appris", "tu as appris quoi", "t as appris quoi", "c est quoi que tu as appris"];

pub fn hear(text: &str) -> Option<Learned> {
    let p = plain(text);
    // La liste de ce qu'il a appris.
    let asked = ["montre moi ", "montre ", "affiche ", "dis moi ", "fais voir ", "liste ", "donne moi "].iter().find_map(|v| p.strip_prefix(v)).unwrap_or(&p);
    for s in SHOWS {
        if asked == *s { return (asked != p || !s.starts_with("ce que") && !s.starts_with("tout ce")).then_some(Learned::Show(None)); }
        if let Some(rest) = asked.strip_prefix(&format!("{s} ")) {
            let rest = ["sur ", "dans ", "pour ", "avec "].iter().find_map(|w| rest.strip_prefix(w))?;
            return app(rest).map(|a| Learned::Show(Some(a)));
        }
    }
    // Oublier.
    if ["oublie tout ce que tu as appris", "oublie tout ce que t as appris", "efface tout ce que tu as appris", "efface toutes tes fiches", "efface tes fiches", "oublie toutes tes fiches", "oublie tous tes reflexes"].contains(&p.as_str()) { return Some(Learned::ForgetAll); }
    for v in ["oublie tout sur ", "oublie tout ce que tu as appris sur ", "oublie ce que tu as appris sur ", "efface ce que tu as appris sur ", "efface tout ce que tu as appris sur ", "oublie ta fiche sur ", "efface la fiche de ", "efface la fiche ", "oublie la fiche "] {
        if let Some(rest) = p.strip_prefix(v) { return app(rest).map(Learned::Forget); }
    }
    let recent = cards::last().is_some();
    if recent && ["oublie ca", "oublie cette facon de faire", "oublie ce geste", "oublie ce reflexe", "retiens pas ca", "ne retiens pas ca", "n apprends pas ca", "apprends pas ca"].contains(&p.as_str()) { return Some(Learned::ForgetLast); }
    // Une correction de ce qu'il vient de faire.
    if recent {
        const NO: &[&str] = &["non pas comme ca", "pas comme ca", "non c est pas comme ca", "c est pas comme ca", "c est pas comme ca qu on fait", "non c est pas ca", "non c est pas ca que je voulais", "c est pas ce que je voulais", "non pas ca"];
        if NO.contains(&p.as_str()) { return Some(Learned::Wrong(None)); }
        // « Non, pas comme ça, passe par le menu Fichier » : le reste est la vraie demande.
        if let Some((head, tail)) = text.split_once("omme ça").or_else(|| text.split_once("omme ca")) && NO.contains(&plain(&format!("{head}omme ca")).as_str()) {
            let tail = tail.trim_start_matches(|c: char| !c.is_alphanumeric()).trim();
            if tail.split_whitespace().count() >= 2 { return Some(Learned::Wrong(Some(tail.into()))); }
        }
    }
    // S'entraîner.
    if ["montre tes scores", "montre moi tes scores", "tes scores", "tes scores d entrainement", "montre moi tes scores d entrainement", "ou en est ton entrainement", "tu en es ou de ton entrainement", "montre tes progres", "montre moi tes progres"].contains(&p.as_str()) { return Some(Learned::Scores); }
    let rest = ["entraine toi", "entrainne toi", "tu peux t entrainer", "va t entrainer", "je veux que tu t entraines", "lance l entrainement", "lance un entrainement", "fais un entrainement", "mode entrainement"].iter().find_map(|v| p.strip_prefix(v))?.trim();
    let words: Vec<&str> = rest.split(' ').filter(|w| !w.is_empty()).collect();
    let mut minutes = None;
    let mut left: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < words.len() {
        if let Some(n) = count(words[i]) && let Some(unit) = words.get(i + 1) {
            if unit.starts_with("minute") || *unit == "min" { minutes = Some(n); i += 2; continue; }
            if unit.starts_with("heure") { minutes = Some(n * 60); i += 2; continue; }
        }
        left.push(words[i]);
        i += 1;
    }
    let left = left.join(" ");
    let mut l = left.trim();
    for w in ["pendant", "un peu", "tout seul", "pour"] { l = l.trim_start_matches(w).trim_end_matches(w).trim(); }
    if l.is_empty() { return Some(Learned::Train { minutes, on: None }); }
    let on = ["sur ", "avec ", "dans ", "a "].iter().find_map(|w| l.strip_prefix(w))?;
    let on = on.trim_end_matches(" pendant");
    app(on).map(|a| Learned::Train { minutes, on: Some(a) })
}

fn count(w: &str) -> Option<u32> {
    Some(match w { "une" | "un" => 1, "deux" => 2, "trois" => 3, "quatre" => 4, "cinq" => 5, "six" => 6, "dix" => 10, "quinze" => 15, "vingt" => 20, "trente" => 30, _ => return w.parse().ok().filter(|n| (1..=600).contains(n)) })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn learning_orders() {
        use Learned::*;
        let on = |s: &str| Some(s.to_string());
        for (said, want) in [
            ("Montre-moi ce que tu as appris.", Some(Show(None))), ("Qu'est-ce que t'as appris ?", Some(Show(None))), ("Montre-moi ce que tu as appris sur Paint", Some(Show(on("paint")))),
            ("Oublie tout sur Paint.", Some(Forget("paint".into()))), ("Oublie tout ce que tu as appris", Some(ForgetAll)),
            ("Entraîne-toi", Some(Train { minutes: None, on: None })), ("Entraîne-toi pendant dix minutes", Some(Train { minutes: Some(10), on: None })), ("Entraîne-toi 5 minutes sur Paint", Some(Train { minutes: Some(5), on: on("paint") })),
            ("Montre-moi tes scores", Some(Scores)),
            ("Entraîne-toi à parler anglais avec moi demain matin", None), ("Ce que tu as appris", None), ("Oublie tout", None), ("Montre-moi ce que j'ai appris", None),
            ("Montre-moi ce que tu as appris de cette vidéo", None),
        ] { assert_eq!(hear(said), want, "{said}"); }
        // « Oublie ça » et « pas comme ça » ne parlent d'un geste que s'il vient d'être fait.
        cards::forget_last();
        assert_eq!(hear("Oublie ça"), None);
        assert_eq!(hear("Non, pas comme ça"), None);
    }
}
