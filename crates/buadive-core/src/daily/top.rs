//! « Attends mon top » : Sky note les ordres un par un, montre la liste, et n'exécute rien avant le vrai signal.
use crate::sayf;
use crate::persona::say;
use crate::french::{fold, is_order};
use parking_lot::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Top {
    Start(Vec<String>),
    Add(Vec<String>),
    Remove(Vec<usize>),
    Replace(usize, String),
    /// La liste repart de zéro, Sky continue d'écouter.
    Restart(Vec<String>),
    Cancel,
    /// Le signal, avec les ordres dits juste avant dans la même phrase.
    Go(Vec<String>),
    Show,
}

/// Sans un mot pendant ce temps, Sky arrête d'attendre.
const PATIENCE: Duration = Duration::from_secs(10 * 60);
const MOST: usize = 12;
static LIST: Mutex<Option<(Vec<String>, Instant)>> = Mutex::new(None);

pub fn recording() -> bool { LIST.lock().as_ref().is_some_and(|(_, at)| at.elapsed() < PATIENCE) }
pub fn forget() { *LIST.lock() = None; }

const GO_WORDS: &str = "top|go|vas y|allez y|c est parti|c est bon|lance|envoie|on y va|commence|partez";
const ANNOUNCES: &[&str] = &[
    "a mon top", "a mon signal", "a mon go", "attends mon top", "attendre mon top", "attends mon signal", "attends mon go", "attends mon feu vert", "attends que je te dise", "attends que je dise", "attendre que je te dise",
    "attends que je te le dise", "pas avant que je te dise", "pas avant que je te le dise", "pas avant mon top", "tant que je t ai pas dit top", "tant que je t ai pas dit go", "tant que j ai pas dit top", "tant que j ai pas dit go",
    "quand je te le dis", "quand je te le dirai", "quand je te donne le top", "quand je donne le top", "je te dirai quand",
];

fn words(text: &str) -> Vec<String> { fold(text).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect() }
fn plain(text: &str) -> String { words(text).join(" ") }

/// « ... à mon top », « quand je te dis go ». La position de l'annonce n'a pas d'importance.
fn announced(folded: &str) -> bool {
    let padded = format!(" {folded} ");
    if ANNOUNCES.iter().any(|a| padded.contains(&format!(" {a} "))) { return true; }
    ["quand je te dis", "quand je dis", "quand je te dirai", "quand je dirai", "des que je te dis", "des que je dis", "lorsque je te dis", "que quand je te dis"].iter()
        .any(|w| GO_WORDS.split('|').any(|g| padded.contains(&format!(" {w} {g} "))))
}

/// Politesse et compte à rebours autour du signal.
const AROUND: &[&str] = &["ok", "okay", "bon", "allez", "alors", "donc", "et", "euh", "voila", "sky", "hop", "attention", "pret", "prete", "t es pret", "tu es pret", "t es prete", "maintenant", "tout", "la", "1", "2", "3", "un", "deux", "trois", "c est bon", "parfait", "nickel", "stp", "s il te plait"];
const SIGNALS: &[&str] = &["top", "go", "top top", "go go", "go go go", "vas y", "allez y", "vas y go", "c est parti", "tu peux y aller", "tu peux commencer", "tu peux lancer", "tu peux tout lancer", "on y va", "lance", "lance tout", "lance la liste", "commence", "execute", "partez", "feu", "envoie", "fais le", "fais tout", "let s go", "c est bon vas y", "top depart"];

fn is_signal(clause: &str) -> bool {
    let mut p = plain(clause);
    loop {
        if SIGNALS.contains(&p.as_str()) { return true; }
        let before = p.clone();
        for a in AROUND {
            if let Some(rest) = p.strip_prefix(&format!("{a} ")) { p = rest.to_string(); }
            if let Some(rest) = p.strip_suffix(&format!(" {a}")) { p = rest.to_string(); }
        }
        if p == before { return false; }
    }
}
/// « T'es prêt ? 3, 2, 1, » : rien à noter.
fn only_around(clause: &str) -> bool {
    let p = plain(clause);
    p.is_empty() || AROUND.contains(&p.as_str()) || p.split(' ').all(|w| AROUND.contains(&w) || matches!(w, "t" | "es" | "tu" | "zero"))
}

fn clauses(text: &str) -> Vec<&str> { text.split_inclusive(['.', '!', '?', ',', ';', '…', ':']).map(|c| c.trim_matches(|c: char| matches!(c, '.' | '!' | '?' | ',' | ';' | '…' | ':') || c.is_whitespace())).filter(|c| !c.is_empty()).collect() }

/// Un verbe d'action, aussi au futur : « tu cliqueras », « t'enverras ».
fn acts(word: &str) -> bool {
    const FUTURE: &[&str] = &["enverras", "mettras", "ouvriras", "diras", "ecriras", "prendras", "reduiras", "agrandiras", "liras", "choisiras", "repondras", "remettras", "enverrais", "mets"];
    // « Faire » et « commencer » seuls ne disent pas quoi faire.
    if matches!(word, "fais" | "faire" | "fait" | "commence" | "commencer" | "dis" | "dire" | "ecoute" | "attends" | "note" | "va" | "vas" | "aller" | "iras" | "feras") { return false; }
    FUTURE.contains(&word) || is_order(word) || word.strip_suffix("ras").is_some_and(is_order) || word.strip_suffix("eras").is_some_and(|w| is_order(&format!("{w}e")))
}
fn has_order(text: &str) -> bool {
    let all = words(text);
    all.iter().any(|w| acts(w)) || all.windows(2).any(|w| matches!(w[0].as_str(), "fais" | "faire" | "feras" | "ecris" | "note") && !matches!(w[1].as_str(), "le" | "ca" | "tout" | "y" | "a" | "la" | "quand" | "euh" | "rien" | "pas" | "d"))
        || all.windows(2).any(|w| matches!(w[0].as_str(), "va" | "vas" | "aller" | "iras") && matches!(w[1].as_str(), "sur" | "dans" | "au" | "chez"))
}

/// Les parties d'une demande simple : à chaque virgule, « et », « puis », « ensuite ».
pub(super) fn pieces(text: &str) -> Vec<String> {
    let clean = crate::speech::without_noise(text).into_owned();
    let mut out: Vec<Vec<&str>> = vec![vec![]];
    let mut skip = false;
    for w in clean.split_whitespace() {
        if matches!(plain(w).as_str(), "et" | "puis" | "ensuite" | "apres" | "aussi") || (skip && matches!(plain(w).as_str(), "meme" | "temps")) { if out.last().is_some_and(|l| !l.is_empty()) { out.push(vec![]); } continue; }
        skip = plain(w) == "en" && clean.contains("en même temps");
        if skip { continue; }
        out.last_mut().unwrap().push(w);
        if w.ends_with([',', ';', '.']) { out.push(vec![]); }
    }
    out.into_iter().filter(|l| !l.is_empty()).map(|l| l.join(" ").trim_end_matches([',', ';', '.', '!', '?']).to_string()).collect()
}

/// « Je te donne plusieurs trucs à faire », « je vais te dire des choses » : il annonce une liste, ce n'est pas un ordre.
pub(crate) fn promise(clause: &str) -> bool {
    let p = format!(" {} ", plain(clause));
    let says = [" je te donne ", " je te dis ", " je vais te dire ", " je vais te donner ", " je vais te dicter ", " je te dicte ", " j ai ", " je t ai prepare "].iter().any(|v| p.contains(v));
    let many = [" plusieurs ", " des ", " une serie ", " une liste ", " une suite ", " quelques ", " deux ", " trois ", " quatre ", " plein de "].iter().any(|v| p.contains(v));
    let what = [" chose ", " choses ", " truc ", " trucs ", " ordre ", " ordres ", " tache ", " taches ", " consignes ", " instructions ", " demandes ", " liste "].iter().any(|v| p.contains(v));
    says && many && what && p.split(' ').count() <= 16
}

/// Coupe une dictée en ordres : aux « ensuite », « puis », « et après », et devant chaque nouveau « tu vas ».
pub fn split(text: &str) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    let text = crate::speech::without_noise(text);
    let tokens: Vec<&str> = text.split_whitespace().collect();
    let folded: Vec<String> = tokens.iter().map(|t| plain(t)).collect();
    let mut now: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let next = |n: usize| folded.get(i + n).map_or("", String::as_str);
        let ended = now.last().is_some_and(|w: &&str| w.ends_with(['.', '!', '?', ',', ';']));
        // Longueur du mot de liaison à cet endroit.
        let link = match (next(0), next(1), next(2)) {
            ("et", "ensuite" | "puis" | "apres", "ca") => 3,
            ("et", "ensuite" | "puis" | "apres", _) => 2,
            ("en", "meme", "temps") if ended || now.is_empty() => 3,
            ("en", "parallele", _) if ended || now.is_empty() => 2,
            ("pendant", "ce", "temps") | ("au", "meme", "moment") if ended || now.is_empty() || now.iter().any(|w| words(w).iter().any(|w| acts(w))) => 3,
            ("apres", "ca", _) => 2,
            ("ensuite" | "puis" | "apres", _, _) if ended || next(0) != "apres" => 1,
            ("et", w, _) if acts(w.rsplit(' ').next().unwrap_or(w)) => 1,
            ("et", "tu" | "t", w) if acts(w) || matches!(w, "vas") => 1,
            _ => 0,
        };
        let fresh = link > 0 || (ended && (acts(next(0)) || (matches!(next(0), "tu" | "t") && (acts(next(1)) || next(1) == "vas"))) );
        // « Discord tu cliques... » : le nom de l'appli reste avec son ordre.
        if fresh && now.iter().any(|w| words(w).iter().any(|w| acts(w))) { parts.push(now.join(" ")); now.clear(); }
        if link > 0 { i += link; continue; }
        now.push(tokens[i]);
        i += 1;
    }
    if !now.is_empty() { parts.push(now.join(" ")); }
    let mut out: Vec<String> = Vec::new();
    for p in parts {
        let p = tidy(&p);
        if p.is_empty() { continue; }
        // « ...sur Spotify » sans verbe : la fin de l'ordre précédent.
        if !has_order(&p) && let Some(last) = out.last_mut() { if words(&p).len() <= 8 && !filler(&p) { last.push(' '); last.push_str(&lower(&p)); } continue; }
        if has_order(&p) { out.push(p); }
    }
    out.truncate(MOST);
    out
}
fn filler(p: &str) -> bool { matches!(plain(p).as_str(), "ok" | "comme tu peux" | "voila" | "tu vois" | "tu sais" | "et tout" | "c est tout" | "en meme temps" | "en parallele" | "si possible" | "si tu peux" | "d accord" | "compris" | "ca marche") || only_around(p) }
fn lower(s: &str) -> String { let mut c = s.chars(); c.next().map_or(String::new(), |f| f.to_lowercase().chain(c).collect()) }

/// Enlève les hésitations et « ce que tu vas faire, c'est que ».
fn tidy(p: &str) -> String {
    let clean = crate::speech::without_noise(p);
    let mut t = clean.trim_matches(|c: char| c.is_whitespace() || matches!(c, '.' | ',' | ';' | '!' | '…' | ':')).to_string();
    const LEADS: &[&str] = &["ok", "okay", "donc", "alors", "bon", "voila", "du coup", "ce que tu vas faire c est que", "ce que tu vas faire c est", "ce que je veux c est que", "tu vas", "il faut que", "je veux que", "j aimerais que", "je voudrais que", "et", "tu vas me", "en meme temps", "en parallele", "tu me", "comme tu peux", "premierement", "deuxiemement", "deja", "d abord", "il faudra que", "en parallele ou", "ou en meme temps", "pendant ce temps", "pendant ce temps la", "au meme moment", "si possible", "si tu peux", "la"];
    loop {
        let before = t.len();
        for lead in LEADS {
            let n = lead.split(' ').count();
            let starts: Vec<usize> = t.char_indices().filter(|(i, c)| c.is_alphanumeric() && t[..*i].chars().last().is_none_or(|p| !p.is_alphanumeric())).map(|(i, _)| i).collect();
            if starts.len() > n && plain(&t[..starts[n]]) == *lead { t = t[starts[n]..].to_string(); }
        }
        if t.len() == before { break; }
    }
    // Des points au milieu viennent des respirations.
    let t = t.replace("... ", " ").replace(". ", " ").replace("…", "");
    let mut c = t.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// « le deuxième », « le 2 », « le dernier », « numéro 3 ». Rend la place et le nombre de mots.
fn rank(w: &[String], len: usize) -> Option<(usize, usize)> {
    let skip = w.iter().take_while(|w| matches!(w.as_str(), "le" | "la" | "l" | "les" | "ordre" | "numero" | "point" | "etape" | "truc")).count();
    let n = match w.get(skip)?.as_str() {
        "premier" | "premiere" | "1" | "un" | "1er" => 0, "deuxieme" | "second" | "seconde" | "2" | "deux" | "2e" => 1, "troisieme" | "3" | "trois" => 2, "quatrieme" | "4" | "quatre" => 3,
        "cinquieme" | "5" | "cinq" => 4, "sixieme" | "6" | "six" => 5, "septieme" | "7" | "sept" => 6, "huitieme" | "8" | "huit" => 7, "dernier" | "derniere" => len.checked_sub(1)?,
        "avant" if w.get(skip + 1).is_some_and(|d| d.starts_with("dernier")) => return Some((len.checked_sub(2)?, skip + 2)),
        _ => return None,
    };
    // « un », « deux » tout seuls ne sont pas des places.
    (n < len && (skip > 0 || !matches!(w[0].as_str(), "un" | "deux" | "trois"))).then_some((n, skip + 1))
}

/// Corrige la liste : « non, enlève le deuxième », « remplace le 2 par... », « non, plutôt... ».
fn correct(text: &str, orders: &[String]) -> Option<Top> {
    let all = words(text);
    let start = all.iter().take_while(|w| matches!(w.as_str(), "non" | "nan" | "euh" | "ah" | "attends" | "en" | "fait" | "bon" | "ok" | "pardon")).count();
    let refused = all[..start].iter().any(|w| matches!(w.as_str(), "non" | "nan" | "pardon"));
    let w = &all[start..];
    let verb = w.first()?.as_str();
    let polite = |rest: &[String]| rest.iter().all(|w| matches!(w.as_str(), "s" | "il" | "te" | "plait" | "stp" | "de" | "la" | "liste" | "finalement" | "aussi" | "merci"));
    if matches!(verb, "enleve" | "retire" | "supprime" | "vire" | "efface" | "annule" | "oublie") {
        if let Some((n, used)) = rank(&w[1..], orders.len()) {
            let mut gone = vec![n];
            let rest = &w[1 + used..];
            if rest.first().is_some_and(|w| w == "et") && let Some((m, _)) = rank(&rest[1..], orders.len()) { gone.push(m); return Some(Top::Remove(gone)); }
            return polite(rest).then_some(Top::Remove(gone));
        }
        // « Enlève Spotify » : un seul ordre en parle, et ce n'est pas un ordre pour l'ordinateur.
        let name: Vec<&String> = w[1..].iter().filter(|w| !matches!(w.as_str(), "le" | "la" | "les" | "l" | "truc" | "de" | "ordre" | "avec" | "pour" | "sur" | "d")).collect();
        if (1..=2).contains(&name.len()) {
            let hits: Vec<usize> = orders.iter().enumerate().filter(|(_, o)| { let o = words(o); name.iter().all(|n| o.contains(n)) }).map(|(i, _)| i).collect();
            if let [one] = hits[..] { return Some(Top::Remove(vec![one])); }
        }
        return None;
    }
    if matches!(verb, "remplace" | "change" | "modifie") && let Some((n, _)) = rank(&w[1..], orders.len()) {
        let by = text.to_lowercase().find(" par ").map(|i| i + 5).or_else(|| text.find([':', ',']).map(|i| i + 1).filter(|i| *i > 4))?;
        let new = tidy(text.get(by..)?);
        return (!new.is_empty()).then_some(Top::Replace(n, new));
    }
    if let Some((n, used)) = rank(w, orders.len()) && matches!(w.get(used).map(String::as_str), Some("c" | "ce" | "plutot" | "sera")) {
        let tail = text.split_once(" plutôt ").or_else(|| text.split_once("c'est ")).or_else(|| text.split_once("ce sera ")).map(|p| tidy(p.1.trim_start_matches("plutôt ")))?;
        return (!tail.is_empty()).then_some(Top::Replace(n, tail));
    }
    // « Non, plutôt Chrome », « non, mets la vidéo » : la dernière est remplacée.
    if (refused || verb == "plutot") && !orders.is_empty() {
        let at = text.char_indices().filter(|(i, c)| c.is_alphanumeric() && text[..*i].chars().last().is_none_or(|p| !p.is_alphanumeric())).map(|(i, _)| i).nth(start + usize::from(verb == "plutot"))?;
        let new = tidy(&text[at..]);
        if has_order(&new) && split(&new).len() == 1 { return Some(Top::Replace(orders.len() - 1, new)); }
    }
    None
}

/// Ce que la phrase veut dire pour la liste. `orders` : la liste en cours, `None` si Sky n'attend pas de top.
pub fn read(text: &str, orders: Option<&[String]>) -> Option<Top> {
    let folded = plain(text);
    if folded.is_empty() { return None; }
    let Some(orders) = orders else {
        // « Annule, attends pas mon top » n'arrive pas en dehors d'une liste.
        if !announced(&folded) || text.chars().count() > 1_500 { return None; }
        return Some(Top::Start(split(&without_announce(text))));
    };
    if folded.contains("recommence") || folded.contains("de zero") || matches!(folded.as_str(), "efface la liste" | "vide la liste" | "efface tout" | "non efface tout" | "annule la liste") {
        let after = ["zéro", "zero", "recommence"].iter().filter_map(|m| text.to_lowercase().rfind(m).map(|i| i + m.len())).max().and_then(|i| text.get(i..)).unwrap_or("");
        return Some(Top::Restart(split(&without_announce(after))));
    }
    if matches!(folded.as_str(), "stop" | "annule" | "annule tout" | "arrete" | "arrete tout" | "laisse tomber" | "non laisse tomber" | "oublie" | "oublie tout" | "oublie ca" | "on arrete" | "non annule" | "non annule tout" | "finalement non" | "bon laisse tomber" | "stop stop") { return Some(Top::Cancel); }
    if ["c est quoi la liste", "relis", "relis la liste", "relis moi la liste", "montre la liste", "montre moi la liste", "t as note quoi", "tu as note quoi", "ou on en est", "rappelle moi la liste", "tu en es ou"].contains(&folded.as_str()) { return Some(Top::Show); }
    if announced(&folded) { return Some(match split(&without_announce(text)) { l if l.is_empty() => Top::Show, l => Top::Add(l) }); }
    // Le signal doit être un bout de phrase à lui tout seul, à la fin.
    let parts = clauses(text);
    if let Some((last, before)) = parts.split_last() && (is_signal(last) || (parts.len() > 1 && only_around(last) && is_signal(before[before.len() - 1]) && !only_around(before[before.len() - 1]))) {
        let cut = before.iter().rposition(|c| !only_around(c) && !is_signal(c)).map_or(0, |i| { let end = before[i]; text.find(end).unwrap_or(0) + end.len() });
        let head = split(&text[..cut]);
        // « Ajoute la pause, vas-y » : la liste d'abord, puis le départ.
        return Some(Top::Go(head));
    }
    if let Some(c) = correct(text, orders) { return Some(c); }
    let new = split(text);
    Some(if new.is_empty() { Top::Show } else { Top::Add(new) })
}

/// Retire les phrases qui annoncent le top, garde les ordres dits avec.
fn without_announce(text: &str) -> String {
    let mut kept = String::new();
    for c in text.split_inclusive(['.', '!', '?', ',', ';']) {
        if promise(c) { continue; }
        let p = plain(c);
        if announced(&p) {
            // « Ouvre Opera à mon top » garde l'ordre.
            let low = fold(c);
            let cut = ["a mon ", "quand je ", "attends ", "des que je ", "lorsque je ", "tant que ", "pas avant "].iter().filter_map(|m| low.find(m)).min().unwrap_or(0);
            let head: String = c.chars().take(low[..cut].chars().count()).collect();
            if has_order(&head) { kept.push_str(&head); kept.push_str(". "); }
            continue;
        }
        if ["je vais te dire", "je vais te donner", "je te dis", "je t ai dit", "je t ai pas"].iter().any(|a| p.contains(a)) { continue; }
        kept.push_str(c);
    }
    kept
}

/// La demande concerne la liste en cours, ou en commence une.
pub fn hear(text: &str) -> Option<Top> {
    let list = LIST.lock().as_ref().filter(|(_, at)| at.elapsed() < PATIENCE).map(|(l, _)| l.clone());
    read(text, list.as_deref())
}

/// Applique et rend la liste à jour. `Go` et `Cancel` la vident.
pub fn apply(order: &Top) -> Vec<String> {
    let mut slot = LIST.lock();
    let mut list = slot.take().map(|(l, _)| l).unwrap_or_default();
    match order {
        Top::Start(l) | Top::Restart(l) => list = l.clone(),
        Top::Add(l) => list.extend(l.iter().cloned()),
        Top::Remove(which) => { let mut which = which.clone(); which.sort_unstable(); which.dedup(); for i in which.into_iter().rev() { if i < list.len() { list.remove(i); } } }
        Top::Replace(i, new) => if let Some(o) = list.get_mut(*i) { *o = new.clone(); },
        Top::Show => {}
        Top::Cancel => return Vec::new(),
        Top::Go(l) => { list.extend(l.iter().cloned()); if !list.is_empty() { return list; } }
    }
    list.truncate(MOST);
    *slot = Some((list.clone(), Instant::now()));
    list
}

/// La liste à l'écran.
pub fn show(list: &[String]) -> String {
    if list.is_empty() { return say("J'écoute. Dis tes ordres, puis « top ».", "I'm listening. Give your orders, then say \"top\".").into(); }
    let lines: Vec<String> = list.iter().enumerate().map(|(i, o)| format!("{}. {}", i + 1, if o.chars().count() > 90 { format!("{}…", o.chars().take(89).collect::<String>()) } else { o.clone() })).collect();
    sayf!("{}\nJ'attends ton top.", "{}\nWaiting for your \"top\".", lines.join("\n"))
}

/// La demande envoyée au top.
pub fn request(list: &[String]) -> String {
    if let [one] = list { return one.clone(); }
    sayf!("Voici mes {} ordres, fais-les tous, en même temps quand ils ne dépendent pas l'un de l'autre : {}", "Here are my {} orders, do them all, at the same time when they don't depend on each other: {}", list.len(), list.iter().enumerate().map(|(i, o)| format!("{}) {}", i + 1, o.trim_end_matches('.'))).collect::<Vec<_>>().join(" ; "))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn list(l: &[&str]) -> Vec<String> { l.iter().map(|s| s.to_string()).collect() }

    #[test]
    fn announcing_a_list_starts_listening() {
        for t in ["Bon, je te donne plusieurs trucs à faire. Tu les fais... Tu les fais à mon top, d'accord ?", "Je vais te donner des ordres, tu les fais quand je te dis go.", "Attends mon top.", "Tu fais rien tant que je t'ai pas dit top."] {
            assert_eq!(read(t, None), Some(Top::Start(vec![])), "{t}");
        }
        assert_eq!(read("À mon top, ouvre Discord et lance la musique.", None), Some(Top::Start(list(&["Ouvre Discord", "Lance la musique"]))));
        assert_eq!(read("Ouvre Opera à mon top.", None), Some(Top::Start(list(&["Ouvre Opera"]))));
        for t in ["Mets le top 50 sur Spotify.", "Ouvre Opera.", "Go.", "Quand je dis mode travail, ouvre Opera.", "C'est au top.", "Vas-y."] { assert_eq!(read(t, None), None, "{t}"); }
    }

    #[test]
    fn a_long_dictation_becomes_a_list() {
        let t = "Bon, ce que tu vas faire, c'est que dans Discord, tu ouvriras Paul et t'écriras un message avec marqué salut. Ensuite, euh pendant ce temps, si possible, tu vas lancer. Euh la musique sur Spotify. Ensuite, tu vas relancer la vidéo YouTube de tout à l'heure, ensuite tu vas ouvrir un site.";
        let l = split(t);
        println!("{l:#?}");
        assert_eq!(l.len(), 5, "{l:?}");
        assert!(l[0].contains("Paul") && l[1].contains("salut") && l[2].contains("musique sur Spotify") && l[3].contains("YouTube") && l[4].contains("site"));
    }

    /// Des phrases inventées, que les règles n'ont pas été écrites pour comprendre.
    #[test]
    fn other_ways_of_saying_it() {
        for t in ["Je vais te dicter une liste d'ordres, attends mon top.", "J'ai trois trucs à te demander, tu pars quand je dis go.", "Alors, je te donne des consignes, et tu fais tout à mon signal."] {
            assert_eq!(read(t, None), Some(Top::Start(vec![])), "{t}");
        }
        for (t, n) in [
            ("D'abord ouvre Opera, après tu lances Spotify, et au même moment tu ouvres la calculatrice.", 3),
            ("Tu vas ouvrir le Bloc-notes et écrire bonjour dedans, puis tu mets la musique en pause.", 3),
            ("Ferme Discord. Pendant ce temps, lance une vidéo de cuisine sur YouTube.", 2),
        ] { let l = split(t); assert_eq!(l.len(), n, "{t} {l:?}"); }
    }

    #[test]
    fn the_signal_must_stand_alone() {
        let l = list(&["Ouvre Opera"]);
        for t in ["Top !", "Go.", "Vas-y.", "C'est parti !", "Ok, vas-y.", "T'es prêt ? 3, 2, 1, vas-y.", "3, 2, 1, top !", "Ok, tu peux y aller.", "Allez, go."] { assert_eq!(read(t, Some(&l)), Some(Top::Go(vec![])), "{t}"); }
        assert_eq!(read("Et ferme Discord. Top !", Some(&l)), Some(Top::Go(list(&["Ferme Discord"]))));
        for t in ["Mets le top 50 sur Spotify.", "Lance un go kart sur YouTube.", "Vas-y, ajoute aussi une vidéo."] { assert!(matches!(read(t, Some(&l)), Some(Top::Add(_))), "{t}: {:?}", read(t, Some(&l))); }
        assert_eq!(read("Attends, j'ai pas encore dit top.", Some(&l)), Some(Top::Show));
        assert_eq!(read("T'es prêt ?", Some(&l)), Some(Top::Show));
    }

    #[test]
    fn the_list_is_corrected_by_voice() {
        let l = list(&["Ouvre Opera", "Mets la musique sur Spotify", "Envoie salut à Paul"]);
        let read = |t: &str| read(t, Some(&l)).unwrap();
        assert_eq!(read("Non, enlève le deuxième."), Top::Remove(vec![1]));
        assert_eq!(read("Enlève le dernier"), Top::Remove(vec![2]));
        assert_eq!(read("Retire le 1 et le 3."), Top::Remove(vec![0, 2]));
        assert_eq!(read("Enlève Spotify."), Top::Remove(vec![1]));
        assert_eq!(read("Remplace le deuxième par mets une vidéo de chats."), Top::Replace(1, "Mets une vidéo de chats".into()));
        assert_eq!(read("Non, plutôt envoie bonjour à Paul."), Top::Replace(2, "Envoie bonjour à Paul".into()));
        assert_eq!(read("Annule tout, on recommence."), Top::Restart(vec![]));
        assert_eq!(read("Non, non. Annule tout. On recommence de zéro. C'est à mon top."), Top::Restart(vec![]));
        assert_eq!(read("On recommence. Ouvre Discord."), Top::Restart(list(&["Ouvre Discord"])));
        assert_eq!(read("Laisse tomber."), Top::Cancel);
        // Un ordre pour l'ordinateur, pas une correction.
        assert!(matches!(read("Supprime le dernier message de la page."), Top::Add(_)));
    }

    #[test]
    fn nothing_leaves_before_the_signal() {
        forget();
        assert!(!recording());
        apply(&hear("Tu vas faire tout ça à mon top.").unwrap());
        assert!(recording());
        apply(&hear("Ouvre Opera, ensuite lance la musique.").unwrap());
        apply(&hear("Enlève le premier.").unwrap());
        assert_eq!(show(&apply(&Top::Show)), "1. Lance la musique\nJ'attends ton top.");
        assert_eq!(apply(&hear("Top !").unwrap()), ["Lance la musique"]);
        assert!(!recording());
        // « Top » sans rien : on continue d'écouter.
        apply(&Top::Start(vec![]));
        assert!(apply(&hear("Top.").unwrap()).is_empty() && recording());
        forget();
    }
}
