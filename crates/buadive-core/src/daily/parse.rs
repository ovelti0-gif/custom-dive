//! Comprend les demandes du quotidien. Une phrase n'est prise que si elle est comprise en entier :
//! au moindre mot en trop, elle va à Claude comme avant.
use super::pattern::Pattern;
use crate::french::{fold_char, imperative, FILLERS, TRAILERS};
use std::sync::LazyLock;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Said { pub name: String, pub close: bool, pub place: Option<&'static str> }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move { Pause, Play, Next, Previous }

/// Ce que Sky attend après avoir posé une question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Waiting { Items { name: String }, Game, Tile { count: Option<usize> } }

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Daily {
    /// `items` vide : demander quoi ouvrir. `more` : ajouter au lieu de remplacer.
    Define { name: String, items: Vec<Said>, more: bool, today: bool },
    Edit { name: String, add: Vec<Said>, remove: Vec<Said>, today: bool },
    SaveOpen { name: String },
    Launch { name: String, without: Vec<Said>, plus: Vec<Said>, today: bool },
    Show { name: String },
    List,
    Delete { name: String },
    Restore { name: String },
    Rename { name: String, to: String },
    Answer(Vec<Said>),
    /// De vraies fenêtres côte à côte. `items` vide : demander quoi mettre.
    Tile { count: Option<usize>, items: Vec<Said> },
    /// Réponse à « je mets quoi dedans ? » qui n'est pas une liste d'applis.
    Topic(String),
    Untile,
    GameMode,
    Close { except: Vec<Said>, also: Vec<Said> },
    Refuse,
    Sound,
    Title,
    Media(Move),
    /// « Mets en pause Spotify » : une appli précise.
    MediaOf(Move, String),
    /// Ouvrir des applis ou des pages, dans une demande à plusieurs parties.
    Open(Vec<Said>),
    /// Plusieurs demandes toutes comprises ici : elles se font en même temps.
    Several(Vec<Daily>),
    Slow,
    Usage,
    Alerts(bool),
    Discord,
    Downloads,
    Journal(bool),
    ShowJournal,
    EraseJournal,
    Misheard,
    Learn(String),
    Unlearn(String),
    /// « À mon top » : une liste d'ordres qui attend le signal.
    Top(super::top::Top),
    /// Ce que Sky apprend toute seule.
    Learned(super::learned::Learned),
    /// Pendant un arrêt : questions, « reprends », « laisse tomber ». Et le journal, à tout moment.
    Mission(crate::mission::heard::Ask),
    /// Le niveau d'autonomie et les autorisations retenues.
    Trust(crate::trust::Said),
    /// Les interdits : dossiers et applis.
    Zone(crate::zones::heard::Ask),
    /// Travaux en fond, points, dernier message, sites préférés.
    Work(super::work::Work),
    Volume(super::volume::Volume),
    /// Ce qui est surveillé en fond.
    Watching(super::watching::Watching),
    /// Répondre à quelqu'un à sa place.
    Replies(crate::replies::heard::Said),
    /// Dictée, textes à soi, historique copié, un moment d'une vidéo.
    Extra(super::extras::Extra),
    /// Sa propre apparence.
    Style(crate::style::heard::Said),
    /// L'heure, un calcul, un nouveau dossier.
    Fact(super::facts::Fact),
}
use Daily::*;

pub(super) struct Word { f: String, start: usize, end: usize, stop: bool }

pub(super) struct Phrase<'a> { raw: &'a str, w: Vec<Word> }

/// Hésitations : jamais un mot de la demande.
const NOISE: &[&str] = &["euh", "heu", "euhh", "hum", "hmm", "mmh", "mh", "uh", "um", "erm"];

impl<'a> Phrase<'a> {
    pub(super) fn new(raw: &'a str) -> Self {
        let mut w: Vec<Word> = Vec::new();
        let chars: Vec<(usize, char)> = raw.char_indices().collect();
        let mut i = 0;
        while i < chars.len() {
            let (start, c) = chars[i];
            if !c.is_alphanumeric() {
                if matches!(c, ',' | ';' | ':' | '.' | '!' | '?' | '\n') && let Some(last) = w.last_mut() { last.stop = true; }
                i += 1;
                continue;
            }
            let mut f = String::new();
            // « jumia.ci » garde son point.
            while i < chars.len() && (chars[i].1.is_alphanumeric()
                || (chars[i].1 == '.' && chars.get(i + 1).is_some_and(|n| n.1.is_alphanumeric()))) {
                match fold_char(chars[i].1) { 'œ' => f.push_str("oe"), '\u{300}'..='\u{36f}' => {}, c => f.push(c) }
                i += 1;
            }
            let end = chars.get(i).map_or(raw.len(), |c| c.0);
            if !NOISE.contains(&f.as_str()) { w.push(Word { f, start, end, stop: false }); }
        }
        Self { raw, w }
    }

    pub(super) fn words(&self) -> Vec<&str> { self.w.iter().map(|w| w.f.as_str()).collect() }
    /// Longueur de la plus longue expression de `list` à cette place.
    pub(super) fn at(&self, i: usize, list: &[&str]) -> usize {
        list.iter().filter_map(|p| {
            let n = p.split(' ').count();
            (i + n <= self.w.len() && p.split(' ').zip(&self.w[i..]).all(|(a, b)| a == b.f)).then_some(n)
        }).max().unwrap_or(0)
    }
    pub(super) fn text(&self, a: usize, b: usize) -> String {
        if a >= b { return String::new(); }
        self.raw[self.w[a].start..self.w[b - 1].end].to_string()
    }
    /// Retire une expression partout. Dit si elle y était.
    fn take(&mut self, list: &[&str]) -> bool {
        let mut found = false;
        let mut i = 0;
        while i < self.w.len() {
            let n = self.at(i, list);
            if n > 0 {
                let stop = self.w[i + n - 1].stop;
                self.w.drain(i..i + n);
                if i > 0 { self.w[i - 1].stop |= stop; }
                found = true;
            } else { i += 1; }
        }
        found
    }
    /// Remplace une liaison par une virgule : « Opera, YouTube côte à côte avec Spotify ».
    fn also(&mut self, list: &[&str]) {
        for i in 0..self.w.len() { if i > 0 && self.at(i, list) > 0 { self.w[i - 1].stop = true; } }
        self.take(list);
    }
    /// Politesse et petits mots autour de la demande.
    pub(super) fn trim(&mut self) {
        loop {
            let before = self.w.len();
            let n = self.at(0, FILLERS).max(self.at(0, crate::english::FILLERS));
            if n > 0 && n < self.w.len() { self.w.drain(..n); }
            for t in TRAILERS.iter().chain(crate::english::TRAILERS) {
                let n = t.split(' ').count();
                if self.w.len() > n && self.at(self.w.len() - n, &[t]) == n { let keep = self.w.len() - n; self.w.truncate(keep); }
            }
            if self.w.len() == before { return; }
        }
    }
    /// Saute les petits mots entre le nom et la liste : « ..., je veux que tu m'ouvres ».
    fn skip(&self, mut i: usize) -> usize {
        loop {
            let n = self.at(i, FILLERS).max(self.at(i, &["que", "tu", "on", "te", "ca", "et", "qui", "je te dis", "c est", "ce sera", "il", "elle"]));
            if n == 0 || i + n > self.w.len() { return i; }
            i += n;
        }
    }
}

/// Même son, même routine : « mode travaille » et « mode travail », « jeux » et « jeu ».
pub fn sound_key(name: &str) -> String {
    let folded: String = name.chars().map(|c| if c.is_alphanumeric() { fold_char(c) } else { ' ' }).collect();
    folded.split_whitespace().filter(|w| !matches!(*w, "le" | "la" | "les" | "l" | "mon" | "ma" | "mes" | "mode" | "routine")).map(|w| {
        let w = w.replace("ph", "f").replace("qu", "k").replace('y', "i");
        let mut s = w.as_str();
        while s.chars().count() > 3 && let Some(short) = s.strip_suffix(['s', 't', 'x', 'z', 'e']) { s = short; }
        let mut out = String::new();
        for c in s.chars() { if !out.ends_with(c) || c.is_ascii_digit() { out.push(c); } }
        out
    }).collect::<Vec<_>>().join(" ")
}

const MODE: &[&str] = &["mode", "routine", "routines", "modes"];
const OPEN: &[&str] = &["ouvre", "lance", "demarre", "mets", "open", "launch", "allume", "affiche"];
const CLOSE: &[&str] = &["ferme", "quitte", "close", "eteins"];
const ADD: &[&str] = &["ajoute", "rajoute", "add"];
const REMOVE: &[&str] = &["enleve", "retire", "supprime", "remove", "vire"];
const REPLACE: &[&str] = &["remplace", "change"];
const TODAY: &[&str] = &[
    "aujourd hui seulement", "aujourd hui uniquement", "seulement aujourd hui", "seulement pour aujourd hui", "juste pour aujourd hui", "juste aujourd hui",
    "uniquement pour aujourd hui", "uniquement aujourd hui", "que pour aujourd hui", "pour aujourd hui", "exceptionnellement aujourd hui",
    "exceptionnellement", "aujourd hui", "just today", "today",
];
const BESIDE: &[&str] = &["cote a cote", "l un a cote de l autre", "les uns a cote des autres", "en ecran partage", "en ecran divise", "side by side"];
/// Réglages connus de Windows et des applis : pas des routines, sauf si l'utilisateur en crée une.
const SYSTEM_MODES: &[&str] = &[
    "sombre", "clair", "nuit", "jour", "avion", "veille", "plein", "cinema", "theatre", "silencieux", "incognito", "prive", "navigation", "muet", "sans",
    "economie", "performance", "performances", "tablette", "lecture", "auto", "automatique", "vocal", "ne", "hors", "expert", "normal", "edition", "developpeur",
    "paysage", "portrait", "aleatoire", "repetition", "dark", "light", "airplane", "flight", "night", "sleep", "focus", "private", "silent", "theater", "reader", "reading", "safe", "battery", "power", "tablet", "fullscreen", "full", "developer", "quiet", "pause", "d", "de", "du", "des", "2", "3", "4", "deux", "trois", "quatre",
];
/// Mots qui montrent qu'une liste est en fait une demande plus riche : Claude s'en charge.
const RICH: &[&str] = &[
    "sur", "dans", "quand", "si", "pour", "sans", "qui", "que", "avec", "video", "videos", "playlist", "chanson", "musique", "son", "film", "serie", "apres", "avant",
    "volume", "ecris", "envoie", "message", "mail", "achete", "supprime", "tape", "cherche", "recherche", "clique", "joue", "demain", "parce", "mais", "non", "pas",
    "fichier", "document", "fenetre", "onglet", "derniere", "dernier", "dis", "reponds", "dessine", "est", "c", "je", "tu", "il", "elle", "tout", "tous", "toutes", "ca",
    "with", "that", "when", "if", "without", "song", "music", "movie", "picture", "file", "window", "tab", "write", "send", "buy", "search", "find", "about", "from", "off", "broken", "not", "is", "i", "you", "it", "everything",
];
const SECRET: &[&str] = &["mot de passe", "code secret", "code pin", "password", "code de verification"];

fn verb(w: &str) -> &str {
    match w { "ouvrirai" | "ouvrira" | "ouvriras" | "ouvrait" | "ouvert" => "ouvre", w => imperative(w) }
}

/// « à gauche », « en haut à droite » : la place, et sa longueur.
fn place(p: &Phrase, i: usize) -> Option<(&'static str, usize)> {
    [("haut gauche", &["en haut a gauche", "haut gauche", "en haut gauche", "in the top left", "on the top left", "top left"][..]), ("haut droite", &["en haut a droite", "haut droite", "en haut droite", "in the top right", "on the top right", "top right"]),
        ("bas gauche", &["en bas a gauche", "bas gauche", "en bas gauche", "in the bottom left", "on the bottom left", "bottom left"]), ("bas droite", &["en bas a droite", "bas droite", "en bas droite", "in the bottom right", "on the bottom right", "bottom right"]),
        ("gauche", &["a gauche", "sur la gauche", "gauche", "a gauche de l ecran", "on the left", "to the left", "on the left side"]), ("droite", &["a droite", "sur la droite", "droite", "a droite de l ecran", "on the right", "to the right", "on the right side"]),
        ("haut", &["en haut", "en haut de l ecran", "at the top", "on top"]), ("bas", &["en bas", "en bas de l ecran", "at the bottom"])]
        .into_iter().map(|(name, says)| (name, p.at(i, says))).filter(|(_, n)| *n > 0).max_by_key(|(_, n)| *n)
}

/// Découpe « ChatGPT, Opera à gauche et ferme Discord ». `None` si ce n'est pas une simple liste d'applis et de pages.
fn items(p: &Phrase, from: usize, to: usize, closing: bool) -> Option<Vec<Said>> {
    let mut out: Vec<Said> = Vec::new();
    let mut close = closing;
    let mut spot = None;
    let mut i = from;
    while i < to {
        // Début d'un élément : verbes, articles, petits mots, « à gauche ... ».
        while i < to {
            let v = verb(&p.w[i].f);
            if CLOSE.contains(&v) { close = true; i += 1; continue; }
            if OPEN.contains(&v) { close = false; i += 1; continue; }
            if let Some((name, n)) = place(p, i) { spot = Some(name); i += n; continue; }
            let n = p.at(i, &["moi", "m", "me", "aussi", "le", "la", "les", "l", "un", "une", "mon", "ma", "mes", "application", "appli", "app", "logiciel", "site",
                "page", "du", "de", "d", "et", "puis", "ensuite", "plus", "and", "then", "juste", "seulement", "que", "uniquement", "en plus", "egalement", "tu", "tu m", "the", "my", "a", "an"]);
            if n == 0 { break; }
            i += n;
        }
        let start = i;
        let mut end = i;
        while i < to {
            let f = p.w[i].f.as_str();
            if i > start {
                if let Some((name, n)) = place(p, i) { spot = Some(name); i += n; break; }
                if matches!(f, "et" | "puis" | "ensuite" | "plus" | "and" | "aussi" | "ferme" | "ouvre") { break; }
            }
            i += 1;
            end = i;
            if p.w[i - 1].stop { break; }
        }
        if start < end {
            let words = &p.w[start..end];
            if words.len() > 4 || words.iter().any(|w| RICH.contains(&w.f.as_str())) || out.len() >= 15 { return None; }
            out.push(Said { name: p.text(start, end), close, place: spot.take() });
        }
    }
    // « à gauche » sans rien à y mettre.
    spot.is_none().then_some(out)
}

/// Places d'office pour « côte à côte ».
fn spread(items: &mut [Said]) {
    if items.iter().any(|i| i.place.is_some() || i.close) { return; }
    let spots: &[&str] = match items.len() {
        2 => &["gauche", "droite"],
        3 => &["gauche", "haut droite", "bas droite"],
        4 => &["haut gauche", "haut droite", "bas gauche", "bas droite"],
        _ => return,
    };
    for (i, s) in items.iter_mut().zip(spots) { i.place = Some(s); }
}

/// Le nom d'une routine à cette place, et où il finit.
fn name(p: &Phrase, from: usize, known: &[String]) -> Option<(String, usize)> {
    let mut i = from + p.at(from, &["qui s appelle", "qui s appellera", "appele", "appelee", "nomme", "nommee", "du nom de", "called", "named"]);
    i += p.at(i, &["mode", "routine"]);
    // Un nom déjà connu gagne, même long.
    let best = known.iter().filter_map(|k| {
        let n = k.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).count();
        (n > 0 && i + n <= p.w.len() && sound_key(&p.text(i, i + n)) == sound_key(k)).then(|| (k.clone(), i + n))
    }).max_by_key(|(_, end)| *end);
    if best.is_some() { return best; }
    let start = i;
    while i < p.w.len() && i - start < 4 {
        let v = verb(&p.w[i].f);
        let ends = [OPEN, CLOSE, ADD, REMOVE, REPLACE].iter().any(|l| l.contains(&v))
            || p.at(i, &["avec", "c est", "ca", "et", "mais", "sans", "s il te plait", "stp", "je", "tu", "qui", "que", "il", "elle", "faut", "comme", "en", "par", "a", "ce", "on", "maintenant", "m", "alors", "du coup", "with", "that", "and", "is"]) > 0;
        if ends { break; }
        i += 1;
        if p.w[i - 1].stop { break; }
    }
    (i > start).then(|| (p.text(start, i).to_lowercase(), i))
}

struct Heads {
    list: Vec<Pattern>, show: Vec<Pattern>, define: Vec<Pattern>, create: Vec<Pattern>, launch: Vec<Pattern>, save: Vec<Pattern>,
    delete: Vec<Pattern>, restore: Vec<Pattern>, rename: Vec<Pattern>, inside: Vec<Pattern>, split: Vec<Pattern>, count: Vec<Pattern>,
}
static HEADS: LazyLock<Heads> = LazyLock::new(|| {
    let all = |l: &[&'static str]| l.iter().map(|p| Pattern::new(p)).collect();
    Heads {
        list: all(&[
            "[c est] (quoi|quels sont|quelles sont|liste|montre|affiche|donne|dis) [moi] [toutes|tous] (mes|les|tes) [differents|differentes] (modes|routines)",
            "(quels|quelles) (modes|routines) [est ce que] (j ai|tu as|t as|tu connais|on a)",
            "(what are|show|show me|list|tell me|which are) [all] [my|the|your] (modes|routines)", "(what|which) (modes|routines) do i have",
            "(j ai|tu as|t as|tu connais) (quoi|quels|quelles) [comme] (modes|mode|routines|routine)",
        ]),
        show: all(&["(what s|what is) in [the|my] (mode|routine)", "(show|show me|what does) [the|my] (mode|routine)",
            "(il y a|y a|t as|tu as|tu mets) quoi (dans|pour) [le|la|mon|ma] (mode|routine)",
            "[qu est ce qu|qu est ce que] (il y a|y a|j ai mis|tu ouvres|ouvre|fait) [dans|pour] [le|la|mon|ma] (mode|routine)",
            "(c est quoi|que fait|que contient|montre|rappelle|relis) [moi] [le contenu du] [le|la|mon|ma] (mode|routine)",
        ]),
        define: all(&["(for|in) [the|my|a] [new] (mode|routine)",
            "(pour|dans|sur) [le|la|mon|ma|un] [nouveau|nouvelle] (mode|routine)",
            "(quand|lorsque|des que|si) je [te] (dis|dirai|dit)",
        ]),
        create: all(&["(create|make|set up|add|build) [me] [a|the|my] [new] (mode|routine)",
            "(cree|creer|fais|fait|prepare|invente|ajoute|configure|parametre|programme) [moi] [un|une|le|la] [nouveau|nouvelle] (mode|routine)",
            "(nouveau|nouvelle|un nouveau|une nouvelle) (mode|routine)",
        ]),
        launch: all(&["[lance|relance|mets|met|remets|active|actives|demarre|ouvre|passe|bascule|go|start|launch|open|execute|on passe|on est] [moi|toi] [en|au|sur|le|la|mon|ma|the] (mode|routine)", "(turn on|activate|switch to|go into|start up) [the|my] (mode|routine)"]),
        save: all(&[
            "(enregistre|enregistrer|sauvegarde|sauvegarder|retiens|garde|memorise|save) [moi] [tout] (ce qui est ouvert|ce que j ai d ouvert|ce que j ai ouvert|ce qu il y a d ouvert|mes applis ouvertes|mes applications ouvertes|mes fenetres|les fenetres ouvertes|les applis ouvertes) [en ce moment|actuellement|la|maintenant] [comme|dans|pour|sous|en|sous le nom|en tant que] [le|la|mon|ma|un|une] [nouveau|nouvelle] [mode|routine]",
        ]),
        delete: all(&["(supprime|efface|oublie|enleve|retire|delete|remove|forget) [moi] [completement] [le|la|mon|ma|the|my] (mode|routine)"]),
        restore: all(&["(remets|remet|retablis|restaure|recupere|rends moi|restore) [moi] [le|la|mon|ma|the|my] (mode|routine)"]),
        rename: all(&["(renomme|rebaptise) [le|la|mon|ma] (mode|routine)", "(change|modifie) le nom (du|de la|de mon|de ma) (mode|routine)"]),
        inside: all(&["(a|au|dans|sur|pour|du|de|de la|des) [le|la|l|mon|ma] (mode|routine)"]),
        split: all(&["(split|divide|cut) [the|my] (screen|display) (in|into) (2|3|4|two|three|four|half) [parts|pieces|windows|sections]",
            "[mets|met|passe|affiche|fais|fait|ouvre|montre|lance|active] [toi|moi|nous|l ecran|mon ecran|tout] [en|une|la|le] (vue|ecran|mode) en (2|3|4|deux|trois|quatre) [parties|cases|morceaux|fenetres|colonnes]",
            "(coupe|divise|separe|partage|split|decoupe) [moi] (l ecran|mon ecran|ecran|the screen) en (2|3|4|deux|trois|quatre) [parties|cases|morceaux|fenetres]",
        ]),
        count: all(&["[en vue|en ecran|vue|en mode] en (2|3|4|deux|trois|quatre) [parties|cases|morceaux|fenetres|colonnes]"]),
    }
});

fn head(list: &[Pattern], words: &[&str]) -> Option<usize> { list.iter().filter_map(|p| p.walk(words).0).max() }
fn number(words: &[&str]) -> Option<usize> {
    words.iter().find_map(|w| match *w { "2" | "deux" | "two" | "half" => Some(2), "3" | "trois" | "three" => Some(3), "4" | "quatre" | "four" => Some(4), _ => None })
}

/// La phrase commence comme une demande d'ici : ne rien lancer avant d'avoir tout entendu.
pub fn starts(raw: &str, known: &[String]) -> bool {
    let mut p = Phrase::new(raw);
    p.trim();
    p.take(TODAY);
    let words = p.words();
    if words.is_empty() { return false; }
    let h = &*HEADS;
    let heads = [&h.list, &h.show, &h.define, &h.create, &h.launch, &h.save, &h.delete, &h.restore, &h.rename, &h.split];
    // « Mets », « ouvre » tout seuls commencent mille autres demandes.
    let vague = words.len() == 1;
    if heads.iter().flat_map(|l| l.iter()).any(|pat| { let (end, more) = pat.walk(&words); end.is_some() || (more && !vague) }) { return true; }
    let said = words.join(" ");
    if known.iter().any(|k| { let f: String = k.chars().map(fold_char).collect(); f == said || (said.len() >= 3 && f.starts_with(&said)) }) { return true; }
    super::phrases::starts(&words) || super::work::starts(&words) || super::watching::starts(&words)
}

pub fn parse(raw: &str, known: &[String], waiting: Option<&Waiting>) -> Option<Daily> {
    if raw.chars().count() > 260 { return None; }
    let mut p = Phrase::new(raw);
    if p.w.is_empty() || (0..p.w.len()).any(|i| p.at(i, SECRET) > 0) { return None; }
    if let Some(w) = waiting && let Some(done) = answer(raw, &p, w) { return Some(done); }
    p.trim();
    if let Some(d) = super::phrases::exact(&p.words()) { return Some(d); }
    if let Some(d) = player(&p) { return Some(d); }
    if let Some(d) = several(raw, known) { return Some(d); }
    if let Some(name) = learn(&p) { return Some(name); }
    let today = p.take(TODAY);
    p.trim();
    routine(&mut p, known, today).or_else(|| if today { None } else { tile(raw) })
}

const PLAYERS: &[&str] = &["spotify", "deezer", "youtube", "netflix", "twitch", "vlc", "apple music", "opera", "chrome"];

/// « Mets en pause Spotify », « relance la vidéo YouTube », « lance la musique sur Spotify ».
fn player(p: &Phrase) -> Option<Daily> {
    static P: LazyLock<Vec<(Pattern, Move)>> = LazyLock::new(|| {
        let what = "[le|la|les|l] [son|musique|video|lecture|lecteur|chanson|morceau|playlist] [de|du|sur|dans]";
        let tail = "[qui tourne|qui est ouverte|ouverte|de l ecran|de tout a l heure|qui joue|qui est en cours|en cours|actuelle|a l ecran|qui est a l ecran|qui est actuellement a l ecran|qui passe]";
        let make = |head: &str, m: Move| (Pattern::new(Box::leak(format!("{head} {what} (spotify|deezer|youtube|netflix|twitch|vlc|apple music|opera|chrome) {tail}").into_boxed_str())), m);
        vec![
            make("(mets|met|mettre|tu mets) [moi] (en pause|pause|sur pause)", Move::Pause), make("(coupe|arrete|stoppe|pause)", Move::Pause),
            make("(relance|remets|reprends|remet) [moi]", Move::Play), make("(lance|mets|met|joue|demarre|allume) [moi] (la musique|la video|la lecture|de la musique) [sur|dans|de]", Move::Play),
            make("(mets|met|remets) [moi] (en route|en lecture|sur play|play)", Move::Play),
        ]
    });
    let mut words = p.words();
    // « ... en restant sur Opera », « ... sans aller sur l'application » : c'est déjà notre façon de faire.
    if let Some(i) = (1..words.len()).find(|i| matches!(words[*i..], ["en", "restant", ..] | ["sans", "aller" | "ouvrir" | "changer" | "quitter" | "y", ..] | ["tout", "en", "restant", ..] | ["without", ..] | ["while", "staying", ..])) { words.truncate(i); }
    while matches!(words.first(), Some(&("ok" | "voila" | "tu" | "vas" | "et" | "allez" | "aussi" | "now" | "you"))) && words.len() > 2 { words.remove(0); }
    let words: Vec<&str> = words.into_iter().map(|w| match w { "lancer" => "lance", "mettre" => "mets", "arreter" => "arrete", "couper" => "coupe", "relancer" => "relance", "remettre" => "remets", "reprendre" => "reprends", w => w }).collect();
    // « Mets-la en pause », « relance-la » : ce qui joue.
    if let ["mets" | "met", "la" | "le" | "les" | "ca", "en", "pause"] | ["coupe" | "arrete" | "stoppe", "la" | "le", "musique" | "son" | "video"] = words[..] && !(words[1] == "le" && words.last() == Some(&"son")) { return Some(Media(Move::Pause)); }
    if let ["relance" | "remets" | "reprends", "la" | "le"] | ["remets" | "mets", "la" | "le", "en", "route" | "lecture"] = words[..] { return Some(Media(Move::Play)); }
    // « Mets Spotify en pause »
    let turned: Vec<&str> = match words.iter().position(|w| *w == "pause") {
        Some(i) if i + 1 == words.len() && i >= 2 && words[i - 1] == "en" && matches!(words[0], "mets" | "met") => ["mets", "en", "pause"].into_iter().chain(words[1..i - 1].iter().copied()).collect(),
        _ => words.clone(),
    };
    let turned: Vec<&str> = match turned[..] { [ref a @ .., "en", "route"] if a.len() >= 2 && matches!(a[0], "mets" | "met") => ["mets", "en", "route"].into_iter().chain(a[1..].iter().copied()).collect(), _ => turned };
    let hit = P.iter().find(|(pat, _)| pat.is(&turned))?;
    let app = PLAYERS.iter().find(|a| format!(" {} ", turned.join(" ")).contains(&format!(" {a} ")))?;
    Some(MediaOf(hit.1, app.to_string()))
}

/// « Mets en pause Spotify et la vidéo YouTube », « ouvre Discord et relance Spotify ».
/// Seulement si chaque partie est comprise ici et sans risque.
fn several(raw: &str, known: &[String]) -> Option<Daily> {
    let low: String = raw.chars().map(fold_char).collect();
    if low.contains("cote a cote") || low.contains("mode ") || low.contains("ecran en ") { return None; }
    let parts = super::top::pieces(raw);
    if !(2..=6).contains(&parts.len()) { return None; }
    let mut out: Vec<Daily> = Vec::new();
    let mut last = String::new();
    for part in &parts {
        // « ... et la vidéo YouTube » garde le verbe de la partie d'avant.
        let bare = { let mut p = Phrase::new(part); p.trim(); let first = verb(p.w.first()?.f.as_str()).to_string(); !crate::french::is_order(&first) && first != "pause" };
        if bare && last.is_empty() { return None; }
        let said = if bare { format!("{last} {part}") } else { part.clone() };
        let mut p = Phrase::new(&said);
        p.trim();
        if p.w.is_empty() { return None; }
        let one = player(&p).or_else(|| super::phrases::exact(&p.words()).filter(|d| matches!(d, Media(_)))).or_else(|| {
            OPEN.contains(&verb(&p.w[0].f)).then(|| items(&p, 0, p.w.len(), false)).flatten().filter(|l| !l.is_empty() && l.iter().all(|s| s.place.is_none() && !s.close)
                && l.iter().all(|s| s.name.split_whitespace().count() <= 3)).map(Open)
        })?;
        last = match &one { MediaOf(Move::Pause, _) | Media(Move::Pause) => "mets en pause".into(), MediaOf(..) | Media(_) => "relance".into(), _ => "ouvre".into() };
        out.push(one);
    }
    let _ = known;
    // Ouvrir seulement : l'ancien chemin sait déjà le faire.
    if out.iter().all(|d| matches!(d, Open(_))) { return None; }
    Some(Several(out))
}

/// « Mets Discord et YouTube côte à côte », « coupe l'écran en 3 », « Opera à gauche et Paint à droite ».
fn tile(raw: &str) -> Option<Daily> {
    let mut p = Phrase::new(raw);
    p.trim();
    if let Some(i) = head(&HEADS.split, &p.words()) {
        let count = number(&p.words()[..i]);
        let i = i + p.at(i, &["avec", "pour", "de", "et"]);
        if i >= p.w.len() { return Some(Tile { count, items: vec![] }); }
        return tiles(&p, i, p.w.len(), count, true);
    }
    const PUT: &[&str] = &["range", "place", "colle", "put", "arrange", "snap"];
    let from = p.at(0, PUT);
    if from == 0 && !OPEN.contains(&verb(&p.w.first()?.f)) { return None; }
    // « Put a cat on the left » parle d'une image, pas d'une fenêtre.
    if from > 0 && p.at(from, &["a", "an", "some", "it", "this", "that", "them"]) > 0 { return None; }
    let beside = p.take(BESIDE);
    if beside { p.also(&["avec", "et avec", "avec aussi"]); }
    // Le nombre se dit à la fin : « mets Discord, Spotify et YouTube en 3 ».
    let words = p.words();
    let at = (1..words.len()).find(|i| HEADS.count.iter().any(|c| c.is(&words[*i..])));
    let count = at.and_then(|i| number(&words[i..]));
    if let Some(at) = at { p.w.truncate(at); }
    if p.w.len() <= from { return None; }
    tiles(&p, from, p.w.len(), count, beside || count.is_some())
}

fn tiles(p: &Phrase, from: usize, to: usize, count: Option<usize>, asked: bool) -> Option<Daily> {
    let mut list = items(p, from, to, false)?;
    if !(1..=4).contains(&list.len()) || list.iter().any(|i| i.close) { return None; }
    // Sans « côte à côte », chaque élément doit avoir sa place.
    if !asked && list.iter().any(|i| i.place.is_none()) { return None; }
    if asked && list.len() == 1 && list[0].place.is_none() { return None; }
    spread(&mut list);
    Some(Tile { count, items: list })
}

/// « Retiens le nom Zorvax » : un mot à reconnaître, rien d'autre.
fn learn(p: &Phrase) -> Option<Daily> {
    static P: LazyLock<(Pattern, Pattern)> = LazyLock::new(|| (
        Pattern::new("(retiens|apprends|memorise|ajoute a ton vocabulaire) (le mot|le nom|ce nom|ce mot|le pseudo)"),
        Pattern::new("(oublie|desapprends) (le mot|le nom|le pseudo)"),
    ));
    let words = p.words();
    let (add, n) = match (P.0.walk(&words).0, P.1.walk(&words).0) { (Some(n), _) => (true, n), (_, Some(n)) => (false, n), _ => return None };
    let rest = p.w.len() - n;
    if !(1..=3).contains(&rest) || p.w[n..].iter().any(|w| matches!(w.f.as_str(), "de" | "du" | "que" | "qui" | "pour" | "dans" | "sur")) { return None; }
    let word = p.text(n, p.w.len());
    Some(if add { Learn(word) } else { Unlearn(word) })
}

fn answer(raw: &str, p: &Phrase, w: &Waiting) -> Option<Daily> {
    let words = p.words();
    let refused = crate::french::answer(raw) == Some(false) || matches!(words.join(" ").as_str(), "rien" | "laisse tomber" | "plus tard" | "non merci" | "c est bon laisse" | "rien du tout");
    if refused && words.len() <= 6 { return Some(Refuse); }
    match w {
        Waiting::Items { .. } | Waiting::Tile { .. } => {
            if [&HEADS.define, &HEADS.launch, &HEADS.split, &HEADS.create].iter().any(|h| head(h, &words).is_some()) || super::phrases::exact(&words).is_some() { return None; }
            let mut p = Phrase::new(raw);
            p.trim();
            p.take(BESIDE);
            let i = p.skip(0);
            // Une question ou un autre ordre n'est pas la réponse attendue.
            let first = verb(p.w.get(i)?.f.as_str());
            if raw.contains('?') || (!OPEN.contains(&first) && !CLOSE.contains(&first) && crate::french::is_bare_verb(first)) { return None; }
            let list = items(&p, i, p.w.len(), false).filter(|l| !l.is_empty());
            let Waiting::Tile { count } = w else { return list.map(Answer) };
            match list {
                Some(mut l) if (2..=4).contains(&l.len()) => { spread(&mut l); Some(Tile { count: *count, items: l }) }
                _ => (p.w.len() - i <= 14).then(|| Topic(p.text(i, p.w.len()))),
            }
        }
        Waiting::Game => {
            // « Oui sauf Opera », « oui et Discord aussi »
            const BUT: &[&str] = &["sauf", "mais pas", "mais garde", "mais laisse", "sans", "et garde"];
            let yes = |to: usize| crate::french::answer(&p.text(0, to)) == Some(true)
                || matches!(p.words()[..to].join(" ").as_str(), "ferme" | "ferme tout" | "ferme les" | "oui ferme" | "oui ferme tout" | "oui ferme les" | "yes" | "go" | "oui go" | "ok go" | "vas y ferme" | "vas y ferme tout" | "ok ferme tout" | "tu peux fermer" | "oui tu peux fermer");
            if yes(p.w.len()) { return Some(Close { except: vec![], also: vec![] }); }
            if let Some(i) = (1..p.w.len()).find(|i| p.at(*i, BUT) > 0) {
                return yes(i).then(|| Some(Close { except: items(p, i + p.at(i, BUT), p.w.len(), true)?, also: vec![] })).flatten();
            }
            let i = (1..p.w.len()).find(|i| p.at(*i, &["et", "plus"]) > 0)?;
            yes(i).then(|| Some(Close { except: vec![], also: items(p, i, p.w.len(), true)? })).flatten()
        }
    }
}

/// En anglais le nom vient avant : « start my work mode », « delete the evening routine ».
/// Lancer, montrer ou supprimer : seulement un nom qui existe, « turn on dark mode » parle de Windows. Créer : tout nom qui n'est pas un réglage.
fn turned(p: &Phrase, known: &[String]) -> Option<Daily> {
    let words = p.words();
    let end = words.len();
    let at = (1..end).find(|i| matches!(words[*i], "mode" | "routine"))?;
    let verb = [("start", 0), ("launch", 0), ("open", 0), ("run", 0), ("activate", 0), ("turn on", 0), ("switch to", 0), ("go into", 0), ("show me", 1), ("show", 1), ("delete", 2), ("remove", 2), ("create", 3), ("make", 3), ("set up", 3), ("restore", 4)]
        .into_iter().map(|(v, k)| (p.at(0, &[v]), k)).max_by_key(|(n, _)| *n).filter(|(n, _)| *n > 0);
    let from = verb.map_or(0, |v| v.0);
    let from = from + p.at(from, &["me a", "me the", "my", "the", "a", "a new", "me a new"]);
    if from >= at || at - from > 3 { return None; }
    let said = p.text(from, at).to_lowercase();
    let old = known.iter().find(|k| sound_key(k) == sound_key(&said)).cloned();
    let done = at + 1 == end;
    match (verb.map(|v| v.1), old) {
        (Some(0) | None, Some(name)) if done => Some(Launch { name, without: vec![], plus: vec![], today: false }),
        (Some(1), Some(name)) if done => Some(Show { name }),
        (Some(2), Some(name)) if done => Some(Delete { name }),
        (Some(4), Some(name)) if done => Some(Restore { name }),
        (Some(3), old) => {
            let i = at + 1 + p.at(at + 1, &["with", "that opens", "and add"]);
            if SYSTEM_MODES.contains(&words[from]) || i == at + 1 && !done { return None; }
            let items = if i < end { items(p, i, end, false)? } else { vec![] };
            Some(Define { name: old.unwrap_or(said), items, more: false, today: false })
        }
        // « Work mode is Opera and Discord »
        (None, old) if words.get(at + 1) == Some(&"is") && at + 2 < end && !SYSTEM_MODES.contains(&words[from]) => {
            let items = items(p, at + 2, end, false)?;
            // « Game mode is broken » n'est pas une liste : il en faut deux, ou un nom déjà connu.
            (items.len() > 1).then(|| Define { name: old.unwrap_or(said), items, more: false, today: false })
        }
        _ => None,
    }
}

fn routine(p: &mut Phrase, known: &[String], today: bool) -> Option<Daily> {
    if let Some(d) = turned(p, known) { return Some(d); }
    let h = &*HEADS;
    let named_mode = p.w.iter().any(|w| MODE.contains(&w.f.as_str()));
    let beside = named_mode && p.take(BESIDE);
    let p = &*p;
    let words = p.words();
    let end = p.w.len();
    if words.is_empty() || words.contains(&"demain") { return None; }
    if h.list.iter().any(|x| x.is(&words)) { return Some(List); }

    if let Some(i) = head(&h.save, &words) {
        let (name, to) = name(p, i, known)?;
        return (to == end).then_some(SaveOpen { name });
    }
    if let Some(i) = head(&h.show, &words) && let Some((name, to)) = name(p, i, known) && to == end && (words[0] != "montre" || known.contains(&name)) {
        return Some(Show { name });
    }
    let lead = p.at(0, &["le", "la", "mon", "ma"]);
    // « Le mode travail ouvre quoi ? »
    if p.at(lead, MODE) > 0 && let Some((name, to)) = name(p, lead + 1, known) && to < end && OPEN.contains(&verb(words[to])) && words[to + 1..].iter().all(|w| *w == "quoi") {
        return Some(Show { name });
    }
    if let Some(i) = head(&h.rename, &words) {
        let (from, to) = name(p, i, known)?;
        let n = p.at(to, &["en", "par"]);
        let (new, last) = self::name(p, to + n, &[])?;
        return (n > 0 && last == end).then_some(Rename { name: from, to: new });
    }
    if let Some(i) = head(&h.restore, &words) && let Some((name, to)) = name(p, i, known) {
        let rest = words[to..].join(" ");
        if matches!(rest.as_str(), "comme avant" | "comme il etait" | "comme elle etait" | "d avant") || (rest.is_empty() && matches!(words[0], "retablis" | "restaure" | "recupere" | "rends" | "restore")) {
            return Some(Restore { name });
        }
    }
    if let Some(i) = head(&h.delete, &words) && let Some((name, to)) = name(p, i, known) && to == end { return Some(Delete { name }); }

    // « Ajoute Discord au mode travail », « remplace Opera par Chrome dans le mode travail »
    let first = verb(words[0]);
    if [ADD, REMOVE, REPLACE].iter().any(|l| l.contains(&first)) && head(&h.create, &words).is_none() {
        let (at, n) = (1..end).find_map(|i| Some((i, head(&h.inside, &words[i..])?)))?;
        let (name, to) = name(p, at + n, known)?;
        return (to == end).then(|| edit(p, first, 1, at, name, today)).flatten();
    }

    // « Pour le mode travail, ouvre ... », « quand je dis au boulot, ouvre ... »
    if let Some(i) = head(&h.define, &words) {
        let (name, to) = name(p, i, known)?;
        return define(p, name, to, today, !matches!(words[0], "pour" | "dans" | "sur"), beside);
    }
    if let Some(i) = head(&h.create, &words) {
        let (name, to) = name(p, i, known)?;
        let to = to + p.at(to, &["with", "that opens", "avec", "qui ouvre", "qui m ouvre", "qui lance"]);
        if to >= end { return Some(Define { name, items: vec![], more: false, today }); }
        let mut list = items(p, p.skip(to), end, false)?;
        if beside { spread(&mut list); }
        return Some(Define { name, items: list, more: false, today });
    }

    // « Le mode travail c'est ChatGPT et Opera », « mode travail : ChatGPT à gauche, CapCut à droite »
    if p.at(lead, &["mode", "routine"]) == 1 && let Some((name, to)) = name(p, lead + 1, known) && to < end && words[end - 1] != "quoi" {
        let listed = lead > 0 && (p.at(to, &["c est"]) > 0 || OPEN.contains(&verb(words[to])));
        if listed { return define(p, name, to, today, false, beside); }
        if p.w[to - 1].stop && p.at(to, &["sans", "mais", "avec"]) == 0 {
            let mut list = items(p, to, end, false)?;
            if beside { spread(&mut list); }
            return (!list.is_empty()).then_some(Define { name, items: list, more: false, today });
        }
    }

    // Lancement : « mode travail », « mets le mode travail sans Opera », ou le nom seul.
    let (at, by_name) = match head(&h.launch, &words) {
        Some(i) => (i, false),
        None => (p.at(0, &["lance", "active", "demarre", "go"]), true),
    };
    if at >= end { return None; }
    let (name, to) = name(p, at, known)?;
    let exists = known.iter().any(|k| sound_key(k) == sound_key(&name));
    if !exists && (by_name || SYSTEM_MODES.contains(&words[at])) { return None; }
    if !exists && matches!(sound_key(&name).as_str(), "jeu" | "gaming" | "gam" | "gamer") && to == end { return Some(GameMode); }
    let (mut without, mut plus) = (Vec::new(), Vec::new());
    if to < end {
        // Une phrase ordinaire peut commencer par ce nom : « travail terminé ».
        if !exists { return None; }
        let minus = p.at(to, &["sans", "mais sans", "mais pas", "without", "but without"]);
        let more = p.at(to, &["avec", "mais avec", "et aussi", "avec aussi", "plus", "et ouvre", "et ouvre aussi", "with", "and open"]);
        if minus > 0 { without = items(p, to + minus, end, false)?; }
        else if more > 0 { plus = items(p, to + more, end, false)?; }
        else { return None; }
        if without.is_empty() && plus.is_empty() { return None; }
    }
    Some(Launch { name, without, plus, today })
}

fn define(p: &Phrase, name: String, to: usize, today: bool, by_word: bool, beside: bool) -> Option<Daily> {
    let end = p.w.len();
    let i = p.skip(to);
    if i >= end { return (!by_word).then_some(Define { name, items: vec![], more: false, today }); }
    let v = verb(&p.w[i].f);
    if [ADD, REMOVE, REPLACE].iter().any(|l| l.contains(&v)) { return edit(p, v, i + 1, end, name, today); }
    // Sans verbe d'ouverture, « pour le mode travail, il me faut une idée » n'est pas une routine.
    if !(OPEN.contains(&v) || CLOSE.contains(&v) || p.at(to, &["c est", "ce sera"]) > 0) { return None; }
    let more = p.w[i + 1..].iter().any(|w| matches!(w.f.as_str(), "aussi" | "egalement"));
    let mut list = items(p, i, end, false)?;
    if beside { spread(&mut list); }
    (!list.is_empty()).then_some(Define { name, items: list, more, today })
}

fn edit(p: &Phrase, v: &str, from: usize, to: usize, name: String, today: bool) -> Option<Daily> {
    let some = |l: Vec<Said>| (!l.is_empty()).then_some(l);
    if ADD.contains(&v) { return Some(Edit { name, add: some(items(p, from, to, false)?)?, remove: vec![], today }); }
    if REMOVE.contains(&v) { return Some(Edit { name, add: vec![], remove: some(items(p, from, to, false)?)?, today }); }
    let by = (from..to).find(|i| p.w[*i].f == "par")?;
    Some(Edit { name, remove: some(items(p, from, by, false)?)?, add: some(items(p, by + 1, to, false)?)?, today })
}
