//! « Tu fais quoi ? », « tu m'as dit quoi ? », « fais-moi le point sur... », « arrête la recherche » : compris sur place.
//! Une phrase n'est prise que si l'un de ses morceaux est compris en entier et que les autres ne demandent rien.
use super::parse::Phrase;
use super::pattern::Pattern;
use crate::french::{fold, is_order};
use parking_lot::Mutex;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

/// À qui envoyer un point : un site d'IA, pas le modèle qui fait tourner l'application.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ai { ChatGpt, Claude }

/// Quel point rouvrir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Which { Last, DaysAgo(u32), About(String) }

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Work {
    /// Remettre le dernier message à l'écran.
    Again,
    /// « Attends » alors que rien ne tourne.
    Hold,
    Status,
    Left,
    StopJob(Option<String>),
    PauseJob(Option<String>),
    ResumeJob(Option<String>),
    /// Un vrai point sur un sujet. Vide : l'actualité générale.
    Point(String),
    Reopen(Which),
    Refresh,
    Dig(String),
    SendPoint(Ai),
    /// « Utilise toujours tel navigateur, avec tel profil, pour tel site ».
    Always { site: String, browser: Option<String>, profile: Option<String> },
    ForgetSite(String),
}
use Work::*;

/// Ce qui tourne en ce moment, pour savoir de quoi « la » et « le » parlent.
#[derive(Default, Clone, Copy)]
struct Scene { running: bool, jobs: usize, paused: bool, point: bool, talked: Option<Instant> }
static SCENE: Mutex<Scene> = Mutex::new(Scene { running: false, jobs: 0, paused: false, point: false, talked: None });
pub fn set_running(on: bool) { SCENE.lock().running = on; }
pub fn set_jobs(active: usize, paused: bool) { let mut s = SCENE.lock(); (s.jobs, s.paused) = (active, paused); }
pub fn any_job() -> bool { SCENE.lock().jobs > 0 }
/// Un point est affiché, ou vient de l'être.
pub fn set_point(on: bool) { SCENE.lock().point = on; }
/// On vient de parler d'un travail en fond : « mets-la en pause » le concerne.
pub fn talked() { SCENE.lock().talked = Some(Instant::now()); }

/// Échap, ou « stop » quand rien d'autre ne tourne : arrête les travaux en fond. Branché par l'agent au démarrage.
static STOP: std::sync::OnceLock<fn() -> usize> = std::sync::OnceLock::new();
pub fn on_stop(f: fn() -> usize) { let _ = STOP.set(f); }
pub fn stop_jobs() -> usize { STOP.get().map_or(0, |f| f()) }

/// Les derniers messages affichés, en mémoire seulement.
static SHOWN: Mutex<Vec<(String, Instant)>> = Mutex::new(Vec::new());
pub fn shown(text: &str) {
    let text = text.trim();
    if text.is_empty() { return; }
    let mut all = SHOWN.lock();
    all.retain(|(t, _)| t != text);
    all.push((text.into(), Instant::now()));
    if all.len() > 20 { all.remove(0); }
}
pub fn last_shown() -> Option<(String, Duration)> { SHOWN.lock().last().map(|(t, at)| (t.clone(), at.elapsed())) }

struct Heads { again: Vec<Pattern>, gone: Vec<Pattern>, hold: Vec<Pattern>, status: Vec<Pattern>, left: Vec<Pattern>, stop: Vec<Pattern>, pause: Vec<Pattern>, resume: Vec<Pattern>, reopen: Vec<Pattern>, refresh: Vec<Pattern>, send: Vec<Pattern>, brief: Vec<Pattern>, news: Vec<Pattern>, dig: Vec<Pattern> }
static H: LazyLock<Heads> = LazyLock::new(|| {
    let all = |l: &[&'static str]| l.iter().map(|p| Pattern::new(p)).collect();
    Heads {
        again: all(&[
            "[mais|et|non|quoi|hein|pardon|attends|attend] (tu m as dit|t as dit|tu as dit|tu disais|tu m as ecrit|t as ecrit|tu as ecrit|tu m as repondu|t as repondu|tu as repondu|tu avais dit) quoi [la|deja|avant|juste avant|exactement|tout a l heure|du coup]",
            "[mais|et|attends|attend] (qu est ce que|c est quoi que|c est quoi ce que|que) (tu m as dit|t as dit|tu as dit|tu disais|tu m as ecrit|t as ecrit|tu m as repondu|t as repondu) [la|deja|avant|juste avant|exactement|tout a l heure]",
            "(repete|redis|redis moi|repete moi|rappelle moi|redis le moi) [ca|le|un coup|encore|ce que tu as dit|ce que tu m as dit|ce que t as dit|ce que tu viens de dire|ta reponse|la reponse|ton message|le message|la derniere reponse|ta derniere reponse|ta phrase]",
            "(remets|reaffiche|remontre|remontre moi|remets moi|rends moi|reaffiche moi|affiche|montre|montre moi|refais voir) [moi] (le message|ton message|ton dernier message|le dernier message|ta reponse|ta derniere reponse|la reponse|la derniere reponse) [d avant|precedent|de tout a l heure]",
            "(j ai pas|je n ai pas) (eu le temps de lire|eu le temps de le lire|pu lire|pu le lire|lu|tout lu) [ton message|ta reponse|le message|la reponse|ce que tu as dit]",
            "[wait|sorry] what did you (say|write|tell me|answer|just say) [again|before|just now]", "(show|show me|bring back|give me|repeat) (the|your) (last|previous) (message|answer|reply|response) [again]", "(i missed|i didn t see|i didn t read) (that|it|your answer|your message)", "(say that|repeat that|repeat|show that) [again]", "(show|bring back) (the last message|your last message|your last answer)",
        ]),
        gone: all(&["[le message|ton message|la reponse|ta reponse|ton texte|le texte|mais] [il|elle|ca|c] (a disparu|est parti|est partie|s est enleve|s est efface) [trop vite]", "(the message|your message|it) (disappeared|is gone)"]),
        hold: all(&["(attends|attend|attendez|patiente|minute|une seconde|une minute|deux secondes) [un peu|un instant|une seconde|une minute|deux secondes|2 secondes|deux minutes|attends]", "(je reflechis|je regarde|je lis)", "(wait|hold on|hang on|one second|one moment|give me a second|give me a minute|just a second) [a second|a minute|a sec|a moment]"]),
        status: all(&[
            "[mais|et] (tu fais|t es en train de faire|tu es en train de faire|tu fais encore) quoi [la|en ce moment|actuellement|au juste|exactement|du coup|depuis tout a l heure]",
            "[mais|et] (qu est ce que|c est quoi que|c est quoi ce que|que|c est quoi) (tu fais|t es en train de faire|tu es en train de faire|t en train de faire) [la|en ce moment|actuellement|au juste|exactement|depuis tout a l heure] [du coup]",
            "[mais|et|bon] [la] (t en es|tu en es|on en est|ca en est|t en est|tu en est) ou [la|du coup|alors|exactement]", "[mais|et|bon] ou (tu en es|t en es|on en est|ca en est|en es tu)", "que fais tu", "(tu travailles|tu bosses) sur quoi [la|en ce moment]",
            "[c est bon|ca y est] (t as|tu as) [tout] (fini|termine) [tout|ou pas|ou quoi|c est bon|ta recherche|la recherche|le point]", "(la recherche|le point|ta recherche|ton point) (est fini|est finie|est pret|est prete|en est ou|il en est ou|elle en est ou)",
            "[so] what are you (doing|working on|up to) [now|right now|at the moment]", "where are you at", "how far along are you", "are you (done|finished) [yet|with that]", "(is it|did you) (done|finish|finished|ready) [yet]", "what s (going on|happening)", "how s it going",
        ]),
        left: all(&[
            "[et|mais] (il reste|il te reste|il en reste|ca prend|ca va prendre|t en as pour|tu en as pour|y en a pour|il y en a pour) [encore] (combien de temps|combien|longtemps) [encore|la|environ|du coup|a ton avis]",
            "[et|mais] (dans|pour|encore) combien de temps [est ce que|tu penses] [c est fini|c est pret|tu as fini|t as fini|ca sera fini|ce sera fini|tu finis|tu penses avoir fini|que tu as fini|environ|du coup]",
            "combien de temps [est ce qu|est ce que] [il reste|il te reste|ca prend|encore|ca va prendre|il faut encore|tu penses]", "[c est|ce sera|t as|tu as|t es] (bientot|presque) (fini|pret|prete|termine|bon) [ou pas]",
            "how long (left|is left|will it take|does it take|will that take|until it s done|until you re done|do you need|is it going to take) [approximately|still]", "how much time (left|is left|do you need)", "(are you|is it) almost (done|finished|ready)", "how much (longer|time left|time is left)",
        ]),
        stop: all(&["(arrete|arreter|stoppe|annule|coupe|abandonne|laisse tomber|oublie) [moi] (la|le|les|l|cette|ce|ta|ton|tes) (recherche|recherches|point|bilan|briefing|dossier|travail en fond)", "(arrete|arrete toi) de (chercher|rechercher|fouiller)", "(stop|cancel) (the search|the research|searching|the briefing)"]),
        pause: all(&["(mets|met|mettre) (la|le) (recherche|point|bilan|briefing) en pause", "(suspends|mets en pause|met en pause) (la|le|ta|ton) (recherche|point|bilan|briefing)", "pause (the research|the search|the briefing)"]),
        resume: all(&["(reprends|reprend|relance|continue|remets) (la|le|ta|ton) (recherche|point|bilan|briefing) [en route]", "resume (the research|the search|the briefing)"]),
        reopen: all(&["(rouvre|reouvre|ouvre|remontre|montre|affiche|remets|retrouve|ressors|reaffiche) [moi] (le|mon|ton|la) [dernier|derniere] (point|bilan|briefing|recap|dossier)", "(reopen|open|show) [me] (the|my) [last] (briefing|overview|recap)"]),
        refresh: all(&["(mets|met|remets) (le|la|moi le|moi la) a jour", "(mets|met) a jour (le|mon|ton|ce) (point|bilan|briefing|dossier)", "(actualise|rafraichis|refais) (le|la|le point|le bilan|ce point|mon point)", "mets (le point|le bilan|ce point) a jour", "(update|refresh) (it|the briefing)"]),
        send: all(&["(envoie|envoies|mets|met|balance|passe|colle|donne|transfere) (le|la|ca|le point|le bilan|ce point|tout ca) (dans|a|sur|vers) (claude|chatgpt|chat gpt)", "send (it|this|the briefing) to (claude|chatgpt|chat gpt)"]),
        brief: all(&["(fais|fait|refais|donne|sors|prepare|dresse|cree|montre|je veux) [moi] [un|une|le|la|mon] [vrai|bon|gros|petit|grand|beau|joli|nouveau] (point|bilan|recap|recapitulatif|briefing|dossier|topo|etat des lieux|tour d horizon) [complet|rapide|clair|propre]",
            "(give|make|get|show|i want) [me] [a|an|the] [full|quick|real|good|complete] (briefing|rundown|overview|recap)", "brief me"]),
        news: all(&[
            "[fais|fait|donne|montre|sors|raconte|dis|cherche|trouve|je veux] [moi] [toute|toutes] [l|les|la] [derniere|dernieres|grosse|grosses|grande|grandes] (actu|actus|actualite|actualites|news)",
            "(fais|donne|montre|sors|raconte|dis|cherche|trouve) [moi] [toutes] (les dernieres nouvelles|les dernieres infos)", "(give|get|show|tell|what s) [me] (the news|the latest|the latest news)",
        ]),
        dig: all(&["(creuse|approfondis|developpe|fouille|detaille|agrandis) [moi] [un peu|plus|encore] [la partie|le sujet|la section|la rubrique|le cote|le theme|sur]", "(dig into|more about|more on|tell me more about)"]),
    }
});

fn any(list: &[Pattern], words: &[&str]) -> bool { list.iter().any(|p| p.is(words)) }
fn head(list: &[Pattern], words: &[&str]) -> Option<usize> { list.iter().filter_map(|p| p.walk(words).0).max() }

/// Les morceaux de la phrase, coupés à la ponctuation.
fn clauses(raw: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let chars: Vec<char> = raw.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        let cut = matches!(c, '.' | '?' | '!' | ',' | ';' | '\n' | '…') && !chars.get(i + 1).is_some_and(|n| n.is_alphanumeric());
        if cut { out.push(String::new()); } else if let Some(last) = out.last_mut() { last.push(*c); }
    }
    out.into_iter().map(|c| c.trim().to_string()).filter(|c| !c.is_empty()).collect()
}
/// Le morceau tel quel, puis sans les petits mots autour : « et là » compte parfois.
type Part = [Vec<String>; 2];
fn forms(clause: &str) -> Part {
    let own = |p: &Phrase| p.words().into_iter().map(str::to_string).collect();
    let mut p = Phrase::new(clause);
    let whole = own(&p);
    p.trim();
    [whole, own(&p)]
}
fn is(w: &Part, list: &[Pattern]) -> bool { w.iter().any(|f| any(list, &f.iter().map(String::as_str).collect::<Vec<_>>())) }

/// Un morceau est compris, et le reste ne demande rien d'autre.
fn asked(parts: &[Part], list: &[Pattern], beside: &[Pattern]) -> bool {
    let Some(at) = parts.iter().position(|w| is(w, list)) else { return false };
    parts.iter().enumerate().all(|(i, w)| i == at || w[1].is_empty() || is(w, list) || is(w, beside) || w[1].len() <= 12 && !w[1].iter().any(|x| is_order(x)))
        && parts.iter().map(|w| w[0].len()).sum::<usize>() <= 28
}

const EVERY: &[&str] = &["toujours", "par defaut", "a chaque fois", "tout le temps", "always", "by default", "desormais"];

/// `None` : la phrase n'est pas d'ici, elle continue son chemin.
pub fn hear(raw: &str) -> Option<Work> { let scene = *SCENE.lock(); understand(raw, scene) }

/// Une règle de site écrite en toutes lettres, par exemple dans une ancienne note.
pub fn site_rule(text: &str) -> Option<Work> {
    let mut p = Phrase::new(text);
    p.trim();
    always(&p).filter(|w| matches!(w, Always { .. }))
}

fn understand(raw: &str, scene: Scene) -> Option<Work> {
    if raw.chars().count() > 260 { return None; }
    let h = &*H;
    let parts: Vec<Part> = clauses(raw).iter().map(|c| forms(c)).filter(|w| !w[0].is_empty()).collect();
    if parts.is_empty() { return None; }
    if asked(&parts, &h.again, &h.hold) || parts.len() <= 3 && asked(&parts, &h.gone, &h.hold) { return Some(Again); }
    let busy = scene.running || scene.jobs > 0;
    if busy && asked(&parts, &h.left, &h.status) && !parts.iter().any(|w| is(w, &h.status)) { return Some(Left); }
    if asked(&parts, &h.status, &h.left) { return Some(Status); }
    if !busy && parts.iter().all(|w| is(w, &h.hold)) { return Some(Hold); }

    let mut p = Phrase::new(raw);
    p.trim();
    let words = p.words();
    if words.is_empty() { return None; }
    if let Some(rule) = always(&p) { return Some(rule); }
    let named = |words: &[&str]| words.iter().find(|w| matches!(**w, "point" | "bilan" | "briefing" | "dossier" | "recherche" | "recherches" | "research" | "search")).map(|w| w.trim_end_matches('s').to_string());
    let all = words.join(" ");
    if scene.jobs > 0 {
        if any(&h.stop, &words) { return Some(StopJob(named(&words))); }
        if any(&h.pause, &words) { return Some(PauseJob(named(&words))); }
        if scene.talked.is_some_and(|t| t.elapsed() < Duration::from_secs(90)) {
            if matches!(all.as_str(), "mets la en pause" | "mets le en pause" | "met la en pause" | "pause it") { return Some(PauseJob(None)); }
            if matches!(all.as_str(), "arrete la" | "arrete le" | "annule la" | "annule le" | "cancel it") { return Some(StopJob(None)); }
        }
        if scene.paused && (any(&h.resume, &words) || matches!(all.as_str(), "reprends" | "reprend" | "tu peux reprendre" | "resume")) { return Some(ResumeJob(named(&words))); }
    }
    if scene.point {
        if any(&h.refresh, &words) { return Some(Refresh); }
        if any(&h.send, &words) { return Some(SendPoint(if words.last() == Some(&"claude") { Ai::Claude } else { Ai::ChatGpt })); }
        if let Some(i) = head(&h.dig, &words) && i < words.len() && words.len() - i <= 6 {
            let i = i + p.at(i, &["les", "la", "le", "l", "des", "du", "de la", "sur les", "sur la", "sur le", "sur l", "sur", "the"]);
            if i < words.len() { return Some(Dig(p.text(i, words.len()))); }
        }
    }
    if let Some(i) = head(&h.reopen, &words) {
        if i == words.len() { return Some(Reopen(Which::Last)); }
        let days = match words[i..].join(" ").as_str() { "d hier" | "hier" | "d hier soir" | "from yesterday" => Some(1), "d avant hier" => Some(2), "du jour" | "d aujourd hui" | "de ce matin" | "de tout a l heure" | "from today" => Some(0), _ => None };
        if let Some(d) = days { return Some(Reopen(Which::DaysAgo(d))); }
        let j = i + p.at(i, &["sur l", "sur la", "sur le", "sur les", "sur", "des", "du", "de la", "de l", "de", "about", "on"]);
        return (j > i && j < words.len() && words.len() - j <= 6).then(|| Reopen(Which::About(p.text(j, words.len()))));
    }
    point(&p, &words)
}

/// Mots qui annoncent une demande plus riche qu'un simple point : le modèle s'en charge.
const MORE: &[&str] = &["bloc", "excel", "word", "ouvre", "envoie", "chatgpt", "mail", "ecris", "puis", "ensuite", "apres", "note", "notes", "pdf", "mes", "ma", "mon", "ton", "tes", "notre", "ce", "cette", "ca", "tu", "je", "j", "on", "qui", "dessine", "tableau", "case", "cases", "ecran", "vue", "my", "this", "then", "notepad"];
const LINKS: &[&str] = &["sur l", "sur la", "sur le", "sur les", "sur", "de l", "de la", "des", "du", "de", "d", "en", "a propos de", "a propos des", "concernant", "on the", "on", "about the", "about", "of", "in"];

fn point(p: &Phrase, words: &[&str]) -> Option<Work> {
    let h = &*H;
    let (at, mut news) = match (head(&h.brief, words), head(&h.news, words)) { (Some(a), None) => (a, false), (None, Some(b)) => (b, true), (Some(a), Some(b)) => (a.max(b), b > a), _ => return None };
    let mut i = at + p.at(at, LINKS);
    // « un bilan de l'actu ... », « le point sur les news ... »
    let again = p.at(i, &["actu", "actus", "actualite", "actualites", "news", "dernieres nouvelles", "dernieres actus"]);
    if again > 0 { news = true; i += again; i += p.at(i, LINKS); }
    let rest = &words[i.min(words.len())..];
    if rest.is_empty() || matches!(rest.join(" ").as_str(), "jour" | "aujourd hui" | "monde" | "moment" | "today") { return news.then(|| Point(String::new())); }
    if i == at && !news || rest.len() > 12 || rest.iter().any(|w| MORE.contains(w)) || rest.windows(2).any(|w| w[0] == "et" && is_order(w[1])) { return None; }
    let subject = p.text(i, words.len());
    Some(Point(if news { format!("{} {subject}", if words.contains(&"the") { "news:" } else { "actualité" }) } else { subject }))
}

const BROWSERS: &[(&str, &str)] = &[("google chrome", "chrome"), ("chrome", "chrome"), ("opera gx", "opera"), ("opera", "opera"), ("edge", "msedge"), ("firefox", "firefox"), ("brave", "brave")];

/// Nom dit à la voix, adresse du site.
pub const SITES: &[(&str, &str)] = &[
    ("chat gpt", "chatgpt.com"), ("chatgpt", "chatgpt.com"), ("claude", "claude.ai"), ("youtube", "youtube.com"), ("gmail", "mail.google.com"),
    ("google docs", "docs.google.com"), ("google drive", "drive.google.com"), ("twitter", "x.com"), ("reddit", "reddit.com"), ("netflix", "netflix.com"), ("twitch", "twitch.tv"), ("instagram", "instagram.com"),
    ("tiktok", "tiktok.com"), ("gemini", "gemini.google.com"), ("perplexity", "perplexity.ai"), ("github", "github.com"), ("notion", "notion.so"), ("pinterest", "pinterest.com"), ("canva", "canva.com"),
];

fn always(p: &Phrase) -> Option<Work> {
    let words = p.words();
    if words.is_empty() || words.len() > 26 { return None; }
    let find = |list: &[(&str, &str)]| -> Option<String> {
        (0..words.len()).find_map(|i| {
            // « pas dans Opera », « jamais Opera » : pas celui-là.
            let before = words[i.saturating_sub(2)..i].iter().any(|w| matches!(*w, "pas" | "jamais" | "sauf" | "not" | "never"));
            (!before).then(|| list.iter().filter(|(n, _)| p.at(i, &[n]) > 0).max_by_key(|(n, _)| n.len()).map(|(_, v)| v.to_string())).flatten()
        })
    };
    // Un site connu par son nom, ou n'importe quelle adresse dite en entier : « exemple.fr ».
    let site = find(SITES).or_else(|| words.iter().find(|w| w.rsplit_once('.').is_some_and(|(a, b)| a.len() >= 2 && (2..=10).contains(&b.len()) && b.chars().all(|c| c.is_ascii_lowercase()))).map(|w| match *w { "gmail.com" => "mail.google.com".into(), w => w.trim_start_matches("www.").to_string() }));
    if let Some(site) = &site && matches!(words[0], "oublie" | "enleve" | "supprime" | "forget") && words.iter().any(|w| matches!(*w, "regle" | "preference" | "rule")) { return Some(ForgetSite(site.clone())); }
    if !(0..words.len()).any(|i| p.at(i, EVERY) > 0) { return None; }
    let browser = find(BROWSERS);
    // Le dernier « profil » : « ... le profil Chrome Travail ».
    let profile = (0..words.len()).find(|i| matches!(words[*i], "profil" | "compte" | "profile" | "account") && i + 1 < words.len()).and_then(|i| {
        let j = i + 1 + p.at(i + 1, &["google chrome", "chrome", "google", "qui s appelle", "s appelle", "nomme", "called", "named"]);
        let name = if j < words.len() { p.text(j, j + 1) } else { String::new() };
        (!name.is_empty() && !matches!(fold(&name).as_str(), "pour" | "dans" | "avec" | "toujours" | "par" | "sur" | "de" | "for" | "in" | "always")).then_some(name)
    });
    // Il faut le site, et ce qu'on veut pour lui.
    let site = site?;
    (browser.is_some() || profile.is_some()).then_some(Always { site, browser, profile })
}

/// La phrase peut encore devenir une demande d'ici.
pub(super) fn starts(words: &[&str]) -> bool {
    let h = &*H;
    let scene = *SCENE.lock();
    let go = |l: &[Pattern]| l.iter().any(|p| { let (end, more) = p.walk(words); more || end.is_some() });
    words.len() >= 2 && (go(&h.again) || go(&h.status) || go(&h.brief) || go(&h.news) || go(&h.reopen) || scene.jobs > 0 && (go(&h.left) || go(&h.stop) || go(&h.pause)) || scene.point && (go(&h.refresh) || go(&h.send) || go(&h.dig)))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn idle() -> Scene { Scene::default() }
    fn busy() -> Scene { Scene { running: true, jobs: 1, talked: Some(Instant::now()), ..Default::default() } }
    fn reading() -> Scene { Scene { point: true, ..Default::default() } }

    #[test]
    fn the_last_message_comes_back() {
        for s in ["Attends, tu disais quoi ?", "Tu disais quoi ?", "Qu'est-ce que tu as dit ?", "Répète", "Redis-moi ça", "Remets le message", "J'ai pas eu le temps de lire", "Le message a disparu", "Remontre-moi ta réponse", "What did you say?"] {
            assert_eq!(understand(s, idle()), Some(Again), "{s}");
            assert_eq!(understand(s, busy()), Some(Again), "{s}");
        }
        for s in ["Attends, ouvre Discord", "Dis-lui quoi répondre", "Répète la phrase dans le bloc-notes et envoie-la", "Remets la musique"] { assert_eq!(understand(s, idle()), None, "{s}"); }
        for s in ["Attends", "Attends un peu", "Attends deux secondes, je réfléchis", "Hold on"] {
            assert_eq!(understand(s, idle()), Some(Hold), "{s}");
            assert_eq!(understand(s, busy()), None, "{s}");
        }
    }

    #[test]
    fn status_and_time_left_are_answered_here() {
        for s in ["Tu fais quoi ?", "Sky, qu'est-ce que tu fais ?", "Qu'est-ce que tu fais actuellement ?", "Ok, t'en es où ?", "Et là, tu fais quoi du coup ?", "T'as fini ?", "What are you doing?"] {
            assert_eq!(understand(s, busy()), Some(Status), "{s}");
            assert_eq!(understand(s, idle()), Some(Status), "{s}");
        }
        for s in ["Il reste combien de temps ?", "Dans combien de temps c'est fini ?", "T'en as pour combien de temps ?", "C'est bientôt fini ?", "How long is left?"] {
            assert_eq!(understand(s, busy()), Some(Left), "{s}");
            assert_eq!(understand(s, idle()), None, "{s}");
        }
        for s in ["Écris dans le bloc-notes ce que tu es en train de faire", "Qu'est-ce que tu fais dans la vie ?", "Explique-moi ce que tu fais et ouvre Paint", "Tu fais quoi si je clique ici ?"] { assert_eq!(understand(s, busy()), None, "{s}"); }
    }

    #[test]
    fn jobs_stop_pause_and_resume() {
        assert_eq!(understand("Arrête la recherche", busy()), Some(StopJob(Some("recherche".into()))));
        assert_eq!(understand("Annule le point", busy()), Some(StopJob(Some("point".into()))));
        assert_eq!(understand("Mets-la en pause", busy()), Some(PauseJob(None)));
        assert_eq!(understand("Mets la recherche en pause", busy()), Some(PauseJob(Some("recherche".into()))));
        assert_eq!(understand("Reprends la recherche", Scene { paused: true, ..busy() }), Some(ResumeJob(Some("recherche".into()))));
        for s in ["Arrête la recherche", "Mets-la en pause", "Reprends"] { assert_eq!(understand(s, idle()), None, "{s}"); }
        assert_eq!(understand("Mets la musique en pause", busy()), None);
    }

    #[test]
    fn points_are_understood_with_their_subject() {
        for (s, want) in [
            ("Fais-moi le point sur l'IA", "IA"), ("Fais le point sur les robots humanoïdes", "robots humanoïdes"), ("Fais-moi l'actu IA", "actualité IA"), ("Ok, donne-moi les actus IA de la semaine", "actualité IA de la semaine"),
            ("Fais-moi un vrai bilan de l'économie française", "économie française"), ("Fais-moi un dossier sur les voitures électriques", "voitures électriques"), ("L'actu", ""),
            ("Fais-moi l'actu du jour", ""), ("Fais-moi un bilan de l'actu IA", "actualité IA"), ("Give me a briefing on electric cars", "electric cars"), ("Give me the news on AI", "news: AI"),
        ] { assert_eq!(understand(s, idle()), Some(Point(want.into())), "{s}"); }
        for s in ["Fais le point", "Fais-moi un bilan de ce que tu as fait", "Fais-moi un point rouge dans Paint", "Fais le point sur l'IA et mets-le dans le bloc-notes", "Fais un tableau sur les robots", "Fais-moi le bilan de ma chaîne YouTube", "Cherche un restaurant"] {
            assert!(!matches!(understand(s, idle()), Some(Point(_))), "{s}");
        }
    }

    #[test]
    fn a_point_can_be_reopened_and_refined() {
        assert_eq!(understand("Rouvre le point d'hier", idle()), Some(Reopen(Which::DaysAgo(1))));
        assert_eq!(understand("Rouvre le dernier point", idle()), Some(Reopen(Which::Last)));
        assert_eq!(understand("Ouvre le point sur les robots", idle()), Some(Reopen(Which::About("robots".into()))));
        assert_eq!(understand("Mets-le à jour", reading()), Some(Refresh));
        assert_eq!(understand("Creuse la partie robots", reading()), Some(Dig("robots".into())));
        assert_eq!(understand("Envoie-le dans Claude", reading()), Some(SendPoint(Ai::Claude)));
        assert_eq!(understand("Envoie-le dans ChatGPT", reading()), Some(SendPoint(Ai::ChatGpt)));
        for s in ["Mets-le à jour", "Creuse la partie robots", "Envoie-le dans Claude", "Ouvre la page d'accueil"] { assert_eq!(understand(s, idle()), None, "{s}"); }
    }

    #[test]
    fn site_rules_keep_the_wanted_browser() {
        let rule = |s: &str| match understand(s, idle()) { Some(Always { site, browser, profile }) => format!("{site} {} {}", browser.unwrap_or_default(), profile.unwrap_or_default()), o => format!("{o:?}") };
        assert_eq!(rule("Pour ChatGPT, utilise toujours Chrome avec le profil Travail"), "chatgpt.com chrome Travail");
        assert_eq!(rule("ChatGPT, c'est toujours dans Google Chrome, pas dans Opera"), "chatgpt.com chrome ");
        assert_eq!(rule("Ouvre toujours YouTube dans Opera"), "youtube.com opera ");
        assert_eq!(rule("Always open YouTube in Firefox"), "youtube.com firefox ");
        assert_eq!(understand("Tu prends toujours celui-là", idle()), None);
        assert_eq!(understand("Est-ce que Discord est toujours ouvert ?", idle()), None);
        assert_eq!(understand("Oublie la règle pour YouTube", idle()), Some(ForgetSite("youtube.com".into())));
        // Une ancienne note, écrite par le modèle, se relit pareil.
        assert_eq!(site_rule("Préférence : toujours utiliser par défaut ChatGPT dans Google Chrome (pas Opera), avec le profil Chrome « Travail »."),
            Some(Always { site: "chatgpt.com".into(), browser: Some("chrome".into()), profile: Some("Travail".into()) }));
    }

    #[test]
    fn a_rule_works_for_any_address() {
        let rule = |s: &str| match understand(s, idle()) { Some(Always { site, browser, .. }) => Some((site, browser.unwrap_or_default())), _ => None };
        assert_eq!(rule("Utilise toujours Firefox pour gmail.com."), Some(("mail.google.com".into(), "firefox".into())));
        assert_eq!(rule("Ouvre toujours exemple.fr dans Chrome"), Some(("exemple.fr".into(), "chrome".into())));
        assert_eq!(rule("Ouvre toujours les liens dans Chrome"), None);
    }
}
