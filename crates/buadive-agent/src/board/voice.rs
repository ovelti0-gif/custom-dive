//! « Agrandis le tableau », « creuse les tweets », « ferme » : compris sur place, sans attendre un modèle.
use super::{Kind, Panel};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Order { Enlarge(usize), Grid, Dig(usize), Shut(usize), Move(usize, &'static str), Close,
    /// Ouvre la source d'un élément : (case, rang).
    Source(usize, usize),
    /// Tout, ou une case, dans le Bloc-notes.
    Note(Option<usize>),
    /// L'essentiel en deux phrases.
    Brief }

pub fn kind_id(k: Kind) -> &'static str {
    match k { Kind::News => "news", Kind::Posts => "posts", Kind::Table => "table", Kind::Futures => "futures", Kind::Free => "free" }
}

const COLOURS: [&[&str]; 4] = [&["bleu", "bleue", "azur"], &["violet", "violette", "mauve", "iris"], &["vert", "verte", "jade"], &["orange", "ambre"]];
const PLACES: [&str; 4] = ["haut gauche", "haut droite", "bas gauche", "bas droite"];
const NUMBERS: [&[&str]; 4] = [&["1", "un", "premier", "premiere"], &["2", "deux", "deuxieme", "second", "seconde"], &["3", "trois", "troisieme"], &["4", "quatre", "quatrieme"]];
const SMALL: &[&str] = &["le", "la", "les", "l", "un", "une", "des", "de", "du", "d", "case", "cases", "coin", "partie", "panneau", "numero", "en", "a", "sur", "grand", "celui", "celle", "ce", "cette", "ces", "qui", "est", "plus", "encore", "peu", "s", "il", "te", "plait"];

pub fn find(panels: &[Panel], words: &str) -> Option<usize> {
    let folded = buadive_core::french::fold(words);
    let all: Vec<&str> = folded.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let valid = |i: usize| (i < panels.len()).then_some(i);
    let has = |list: &[&str]| all.iter().any(|w| list.contains(w));
    let key: Vec<&str> = all.iter().copied().filter(|w| !SMALL.contains(w)).collect();
    // Un numéro seul, ou « la case 3 ».
    if let [one] = key.as_slice() && let Some(i) = NUMBERS.iter().position(|n| n.contains(one)) { return valid(i); }
    if all.len() == 1 && let Some(i) = NUMBERS.iter().position(|n| n.contains(&all[0])) { return valid(i); }
    let place = all.iter().copied().filter(|w| ["haut", "bas", "gauche", "droite"].contains(w)).collect::<Vec<_>>().join(" ");
    if let Some(i) = PLACES.iter().position(|p| *p == place) { return valid(i); }
    if let Some(i) = COLOURS.iter().position(|c| has(c)) { return valid(i); }
    // Mots du titre, puis genre.
    let score = |p: &Panel| {
        let title = buadive_core::french::fold(&p.title);
        let title: Vec<&str> = title.split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 2 && !SMALL.contains(w)).collect();
        key.iter().filter(|k| title.iter().any(|t| t == *k || (k.len() > 4 && t.trim_end_matches('s') == k.trim_end_matches('s')))).count()
    };
    let best = panels.iter().map(score).max().unwrap_or(0);
    let mut hits = panels.iter().enumerate().filter(|(_, p)| best > 0 && score(p) == best).map(|(i, _)| i);
    if let (Some(i), None) = (hits.next(), hits.next()) { return Some(i); }
    let kind = [
        (Kind::Posts, &["tweet", "tweets", "post", "posts", "twitter", "x", "reactions", "avis", "posts"][..]),
        (Kind::News, &["actu", "actus", "actualite", "actualites", "news", "infos", "info", "nouvelles", "articles"]),
        (Kind::Table, &["table", "tableau", "comparatif", "comparaison", "chiffres"]),
        (Kind::Futures, &["futur", "futurs", "futures", "scenario", "scenarios", "avenir"]),
        (Kind::Free, &["free", "bref"]),
    ].into_iter().find(|(_, names)| has(names))?.0;
    let mut same = panels.iter().enumerate().filter(|(_, p)| p.kind == kind).map(|(i, _)| i);
    same.next().filter(|_| same.next().is_none())
}

const RANKS: [&[&str]; 8] = [&["1", "1er", "1ere", "premier", "premiere"], &["2", "2e", "2eme", "deuxieme", "second", "seconde"], &["3", "3e", "3eme", "troisieme"], &["4", "4e", "4eme", "quatrieme"], &["5", "5e", "5eme", "cinquieme"], &["6", "6e", "6eme", "sixieme"], &["7", "7e", "7eme", "septieme"], &["8", "8e", "8eme", "huitieme"]];

/// Ce qu'on fait ensuite du tableau : « ouvre la 2e source », « mets ça dans ma note », « fais-en un résumé ».
fn follow_up(words: &[&str], panels: &[Panel]) -> Option<Order> {
    if words.is_empty() || words.len() > 12 { return None; }
    let all = words.join(" ");
    if matches!(all.as_str(), "fais en un resume" | "fais un resume" | "fais moi un resume" | "fais m en un resume" | "resume" | "resume ca" | "resume moi ca" | "resume le tableau" | "resume moi le tableau" | "resume tout ca" | "fais un resume du tableau" | "fais moi un resume du tableau") { return Some(Order::Brief); }
    let first = words[0];
    // « Mets ça dans ma note », « note les actus dans le bloc-notes »
    let place = ["dans ma note", "dans la note", "dans mes notes", "dans le bloc notes", "dans un bloc notes", "dans mon bloc notes", "dans le bloc note", "dans une note"].iter().find_map(|p| all.strip_suffix(p));
    if let Some(what) = place && matches!(first, "mets" | "met" | "note" | "ajoute" | "ecris" | "copie" | "colle" | "garde" | "enregistre") {
        let what = what.trim().split_once(' ').map_or("", |w| w.1).trim();
        if matches!(what, "" | "ca" | "tout" | "tout ca" | "le tableau" | "ce tableau" | "le tout" | "les infos" | "moi ca") { return Some(Order::Note(None)); }
        return find(panels, what).map(|i| Order::Note(Some(i)));
    }
    // « Ouvre la deuxième source des actus »
    if !matches!(first, "ouvre" | "montre" | "affiche" | "va" | "lance") { return None; }
    let noun = words.iter().position(|w| matches!(*w, "source" | "lien" | "article" | "tweet" | "post" | "actu"))?;
    let rank = words[..noun].iter().chain(words.get(noun + 1)).find_map(|w| RANKS.iter().position(|r| r.contains(w))).or_else(|| words.contains(&"derniere").then_some(usize::MAX)).unwrap_or(0);
    let rest: Vec<&str> = words[noun + 1..].iter().copied().filter(|w| !RANKS.iter().any(|r| r.contains(w)) && !SMALL.contains(w)).collect();
    let linked = |p: &Panel| p.items.iter().filter(|i| !i.url.is_empty()).count();
    let panel = if !rest.is_empty() { find(panels, &rest.join(" "))? }
        else if matches!(words[noun], "tweet" | "post") { panels.iter().position(|p| p.kind == Kind::Posts)? }
        else if words[noun] == "actu" { panels.iter().position(|p| p.kind == Kind::News)? }
        else { panels.iter().position(|p| !p.gone && linked(p) > if rank == usize::MAX { 0 } else { rank })? };
    let n = linked(&panels[panel]);
    (n > 0).then(|| Order::Source(panel, rank.min(n - 1)))
}

/// Ordre complet et sans doute possible, sinon `None` : le modèle s'en charge.
/// `front` : le tableau est la fenêtre de devant.
pub fn parse(raw: &str, panels: &[Panel], front: bool) -> Option<Order> {
    let text = buadive_core::french::request(raw);
    let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let words = words.strip_prefix(&["sky"]).unwrap_or(&words);
    if let Some(o) = follow_up(&words, panels) { return Some(o); }
    if words.is_empty() || words.len() > 9 || words.iter().any(|w| ["pas", "puis", "ensuite", "et", "fenetre", "onglet", "page"].contains(w)) { return None; }
    let all = words.join(" ");
    if front && matches!(all.as_str(), "ferme" | "ferme ca" | "ferme tout ca")
        || matches!(all.as_str(), "ferme le tableau" | "ferme ce tableau" | "ferme le tableau sky" | "ferme les 4" | "ferme les quatre") { return Some(Order::Close); }
    if matches!(all.as_str(), "vue en 4" | "vue en quatre" | "remets en 4" | "remets en quatre" | "remets les 4" | "remets les quatre" | "reviens aux 4" | "reviens aux quatre"
        | "retour aux 4" | "retour aux quatre" | "reviens a la vue en 4" | "reviens a la vue en quatre")
        || front && matches!(all.as_str(), "reduis" | "reduis le tableau" | "remets comme avant") { return Some(Order::Grid); }
    // « Vue en 3 » quand il y en a trois.
    if let [.., "vue", "en", n] = words[..] && words.len() <= 6 && NUMBERS.get(panels.len().wrapping_sub(1)).is_some_and(|l| l.contains(&n)) { return Some(Order::Grid); }
    let (verb, rest) = (words[0], &words[1..]);
    // « Ferme les tweets », « ferme la case 2 ». Jamais une appli : le nom doit désigner une case.
    if verb == "ferme" && rest.len() <= 4 {
        let named = rest.contains(&"case") || rest.iter().any(|w| ["tweets", "actus", "futurs", "scenarios", "comparatif", "posts", "news"].contains(w)) || front;
        return find(panels, &rest.join(" ")).filter(|_| named).map(Order::Shut);
    }
    // « Mets le tableau à gauche »
    if matches!(verb, "mets" | "met" | "place" | "deplace" | "bouge" | "passe") && let Some(at) = rest.iter().position(|w| matches!(*w, "a" | "en")) && at > 0 {
        let side = rest[at..].iter().copied().filter(|w| ["haut", "bas", "gauche", "droite"].contains(w)).collect::<Vec<_>>().join(" ");
        let place = PLACES.iter().chain(&["gauche", "droite"]).find(|p| **p == side);
        if let Some(place) = place && rest[at..].iter().all(|w| ["a", "en", "la", "de", "l", "ecran", "haut", "bas", "gauche", "droite"].contains(w)) {
            return find(panels, &rest[..at].join(" ")).map(|i| Order::Move(i, place));
        }
    }
    let big = rest.ends_with(&["en", "grand"]);
    if matches!(verb, "agrandis" | "zoome" | "elargis") || big && matches!(verb, "mets" | "met" | "montre" | "affiche" | "ouvre") {
        return find(panels, &rest.join(" ")).map(Order::Enlarge);
    }
    // Avec une précision (« creuse les tweets sur Mistral »), le modèle rédige la consigne.
    if matches!(verb, "creuse" | "approfondis" | "developpe" | "fouille") && rest.len() <= 3 {
        return find(panels, &rest.join(" ")).map(Order::Dig);
    }
    None
}
