//! L'heure, la date, un calcul, un nouveau dossier, des mesures simples : répondu sur place, sans modèle.
use super::pattern::Pattern;
use crate::persona::say;
use chrono::{Datelike, Local, NaiveDate, Timelike};
use std::sync::LazyLock;

#[derive(Debug, Clone, PartialEq)]
pub enum Fact {
    Time,
    /// Jours à partir d'aujourd'hui.
    Date(i64),
    Sum { asked: String, value: f64 },
    /// Nom écrit comme il l'a dit, et endroit : bureau, documents, téléchargements.
    Folder { name: String, place: Place },
}
/// Un résultat est toujours un nombre fini.
impl Eq for Fact {}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place { Desktop, Documents, Downloads, Pictures }

struct Heads { time: Vec<Pattern>, date: Vec<(Pattern, i64)> }
static H: LazyLock<Heads> = LazyLock::new(|| Heads {
    time: ["[c est|dis moi|tu peux me dire] [il est] (quelle heure|quel heure) [il est|est il|qu il est|c est] [la|maintenant|actuellement]", "(il est|t as|tu as) (quelle heure|l heure) [la|maintenant]", "(donne|dis) moi l heure", "what time is it [now|right now]", "(what s|what is) the time [now|right now]", "(tell|give) me [what] [the] time [it is]", "do you (have|know) (the time|what time it is)"].iter().map(|p| Pattern::new(p)).collect(),
    date: [("(on est|c est|nous sommes) (quel jour|le combien|quelle date) [aujourd hui]", 0), ("(quel jour|quelle date) [on est|sommes nous|est on|c est] [aujourd hui]", 0), ("(quelle est la date|c est quoi la date|donne moi la date) [d aujourd hui|du jour]", 0), ("(on sera|c est|on est) (quel jour|le combien) demain", 1), ("(what s|what is) (the date|the day) tomorrow", 1), ("what day is [it] tomorrow", 1), ("(what day is it|what is today|what s today|what day is today|what day is this|what s the date|what is the date|what s today s date|what is today s date) [today]", 0)].iter().map(|(p, d)| (Pattern::new(p), *d)).collect(),
});

pub fn hear(raw: &str) -> Option<Fact> {
    if raw.chars().count() > 140 { return None; }
    let mut p = super::parse::Phrase::new(raw);
    p.trim();
    let words = p.words();
    if words.is_empty() { return None; }
    if H.time.iter().any(|t| t.is(&words)) { return Some(Fact::Time); }
    if let Some((_, days)) = H.date.iter().find(|(t, _)| t.is(&words)) { return Some(Fact::Date(*days)); }
    folder(&p, &words).or_else(|| sum(raw))
}

fn folder(p: &super::parse::Phrase, w: &[&str]) -> Option<Fact> {
    const VERBS: &[&str] = &["cree moi un dossier", "cree un dossier", "cree un nouveau dossier", "cree moi un nouveau dossier", "fais moi un dossier", "fais un nouveau dossier", "nouveau dossier", "create a folder", "create a new folder", "make a new folder", "make a folder", "new folder"];
    const NAMED: &[&str] = &["qui s appelle", "que tu appelles", "appele", "appelle", "nomme", "au nom de", "called", "named"];
    const PLACES: &[(&[&str], Place)] = &[
        (&["sur le bureau", "sur mon bureau", "on the desktop", "on my desktop"], Place::Desktop),
        (&["dans documents", "dans mes documents", "dans les documents", "in documents", "in my documents"], Place::Documents),
        (&["dans telechargements", "dans mes telechargements", "dans les telechargements", "in downloads", "in my downloads"], Place::Downloads),
        (&["dans images", "dans mes images", "in pictures", "in my pictures"], Place::Pictures),
    ];
    let mut a = Some(p.at(0, VERBS)).filter(|n| *n > 0)?;
    let mut b = w.len();
    let mut place = None;
    for (names, at) in PLACES {
        // Dit avant ou après le nom.
        let n = p.at(a, names);
        if n > 0 { place = Some(*at); a += n; }
        for name in *names { let n = name.split(' ').count(); if b > a + n && p.at(b - n, &[name]) == n { place = Some(*at); b -= n; } }
    }
    let named = p.at(a, NAMED);
    a += named;
    // « un dossier pour mes photos et mets-les dedans » : plusieurs demandes, ce n'est plus d'ici.
    if a >= b || b - a > 6 || named == 0 && place.is_none() || w[a..b].iter().any(|x| matches!(*x, "et" | "puis" | "avec" | "dans" | "and" | "then" | "with") || crate::french::is_order(x)) { return None; }
    let name: String = p.text(a, b).chars().map(|c| if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() { ' ' } else { c }).collect();
    let name = name.trim().trim_matches('.').to_string();
    (!name.is_empty()).then_some(Fact::Folder { name, place: place.unwrap_or(Place::Desktop) })
}

fn number(w: &str) -> Option<f64> {
    const WORDS: &[&str] = &["zero", "un", "deux", "trois", "quatre", "cinq", "six", "sept", "huit", "neuf", "dix", "onze", "douze", "treize", "quatorze", "quinze", "seize"];
    const EN: &[&str] = &["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"];
    let named = WORDS.iter().position(|x| *x == w).or_else(|| EN.iter().position(|x| *x == w)).map(|n| n as f64)
        .or(match w { "vingt" | "twenty" => Some(20.), "trente" | "thirty" => Some(30.), "quarante" => Some(40.), "cinquante" | "fifty" => Some(50.), "soixante" => Some(60.), "cent" => Some(100.), "mille" => Some(1000.), _ => None });
    named.or_else(|| w.replace(',', ".").parse().ok().filter(|n: &f64| n.is_finite() && n.abs() < 1e12 && w.starts_with(|c: char| c.is_ascii_digit())))
}

/// « Combien font 12 fois 8 ? », « 15 % de 240 ». Seulement si la phrase entière est un calcul.
fn sum(raw: &str) -> Option<Fact> {
    let mut t = crate::french::fold(raw).replace(['\'', '’', '-'], " ").replace('−', "-").replace(['×', '*'], " fois ").replace('÷', " divise ").replace('/', " divise ").replace('+', " plus ").replace('%', " pourcent ");
    t = t.trim().trim_end_matches(['?', '.', '!', ' ']).to_string();
    // 1 200 : l'espace des milliers.
    let mut w: Vec<String> = Vec::new();
    for x in t.split_whitespace() {
        let digits = x.len() == 3 && x.bytes().all(|b| b.is_ascii_digit());
        match w.last_mut() { Some(l) if digits && !l.is_empty() && l.bytes().all(|b| b.is_ascii_digit()) => l.push_str(x), _ => w.push(x.into()) }
    }
    let mut w: Vec<&str> = w.iter().map(String::as_str).collect();
    const HEAD: &[&str] = &["combien font", "combien fait", "combien ca fait", "ca fait combien", "c est combien", "combien c est", "calcule moi", "calcule", "calcul", "quel est le resultat de", "how much is", "what is", "what s", "how much s", "calculate", "work out"];
    const TAIL: &[&str] = &["ca fait combien", "ca donne quoi", "font combien", "fait combien", "egal combien", "c est combien", "combien ca fait", "s il te plait", "egal"];
    let mut asks = false;
    for h in HEAD { let h: Vec<&str> = h.split(' ').collect(); if w.starts_with(&h) { w.drain(..h.len()); asks = true; break; } }
    for h in TAIL { let h: Vec<&str> = h.split(' ').collect(); if w.ends_with(&h) { w.truncate(w.len() - h.len()); asks = true; break; } }
    let op = |s: &str| match s { "plus" => Some('+'), "moins" | "minus" => Some('-'), "fois" | "x" | "times" => Some('×'), "divise" | "divided" | "over" | "sur" => Some('÷'), _ => None };
    let mut i = 0;
    let mut take = |w: &[&str]| -> Option<f64> { let n = number(w.get(i)?)?; i += 1; Some(n) };
    let first = take(&w)?;
    let (mut terms, mut last, mut shown) = (0., first, show(first));
    let mut i = 1;
    if w.get(1) == Some(&"pourcent") || w.get(1..3) == Some(&["pour", "cent"][..]) {
        let i = if w[1] == "pour" { 3 } else { 2 };
        if !matches!(*w.get(i)?, "de" | "of") || w.len() != i + 2 { return None; }
        let of = number(w[i + 1])?;
        return Some(Fact::Sum { asked: format!("{} % {} {}", show(first), say("de", "of"), show(of)), value: first * of / 100. });
    }
    let mut ops = 0;
    while i < w.len() {
        let o = op(w[i])?;
        i += 1;
        if o == '÷' && w.get(i).is_some_and(|x| matches!(*x, "par" | "by")) { i += 1; }
        let n = number(w.get(i)?)?;
        i += 1;
        ops += 1;
        shown += &format!(" {o} {}", show(n));
        match o { '+' => { terms += last; last = n; } '-' => { terms += last; last = -n; } '×' => last *= n, _ => { if n == 0. { return None; } last /= n } }
    }
    // « 4 fois » ou « 2 sur 3 » tout seuls ne sont pas forcément des questions.
    (ops > 0 && (asks || !w.contains(&"sur") && raw.trim_end().ends_with('?') || ops > 0 && w.len() >= 3 && !w.contains(&"sur") && w[0].starts_with(|c: char| c.is_ascii_digit()))).then_some(Fact::Sum { asked: shown, value: terms + last })
}

/// Un nombre lisible : « 1 234,5 » en français, « 1,234.5 » en anglais.
fn show(n: f64) -> String {
    let r = (n * 10_000.).round() / 10_000.;
    let text = format!("{}", r.abs());
    let (whole, part) = text.split_once('.').map_or((text.as_str(), ""), |(a, b)| (a, b));
    let sep = if crate::persona::english() { ',' } else { '\u{202f}' };
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() { if i > 0 && (whole.len() - i).is_multiple_of(3) { out.push(sep); } out.push(c); }
    if !part.is_empty() { out.push(if crate::persona::english() { '.' } else { ',' }); out += part; }
    if r < 0. { format!("−{out}") } else { out }
}

fn long_date(d: NaiveDate) -> String {
    const J: &[&str] = &["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"];
    const M: &[&str] = &["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"];
    if crate::persona::english() { return d.format("%A %-d %B %Y").to_string(); }
    format!("{} {} {} {}", J[d.weekday().num_days_from_monday() as usize], if d.day() == 1 { "1er".into() } else { d.day().to_string() }, M[d.month0() as usize], d.year())
}

impl Fact {
    /// La réponse. Seul un nouveau dossier touche au disque : il n'écrase jamais rien.
    pub fn answer(&self, root: impl Fn(Place) -> Option<std::path::PathBuf>) -> String {
        let now = Local::now();
        match self {
            Self::Time => if crate::persona::english() { format!("It's {}.", now.format("%-I:%M %p")) } else { format!("Il est {} h {:02}.", now.hour(), now.minute()) },
            Self::Date(d) => format!("{} {}.", if *d == 0 { say("On est", "It's") } else { say("Demain, on sera", "Tomorrow is") }, long_date(now.date_naive() + chrono::Duration::days(*d))),
            Self::Sum { asked, value } => format!("{asked} = =={}==", show(*value)),
            Self::Folder { name, place } => {
                let at = match place { Place::Desktop => say("sur le bureau", "on the desktop"), Place::Documents => say("dans Documents", "in Documents"), Place::Downloads => say("dans Téléchargements", "in Downloads"), Place::Pictures => say("dans Images", "in Pictures") };
                let Some(path) = root(*place).map(|r| r.join(name)) else { return say("Je ne trouve pas ce dossier sur ton PC.", "I can't find that folder on this PC.").into() };
                match std::fs::create_dir(&path) {
                    Ok(()) => format!("{} « {name} » {} {at}.", say("Dossier", "Folder"), say("créé", "created")),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => format!("« {name} » {} {at}.", say("existe déjà", "already exists")),
                    Err(_) => format!("{} {at}.", say("Windows refuse de créer un dossier", "The system refused to create a folder")),
                }
            }
        }
    }
}

#[test]
fn small_questions_are_answered_here() {
    for t in ["Quelle heure il est ?", "Il est quelle heure ?", "Il est quelle heure là ?", "What time is it?"] { assert_eq!(hear(t), Some(Fact::Time), "{t}"); }
    for t in ["On est quel jour ?", "On est le combien aujourd'hui ?", "What's the date?"] { assert_eq!(hear(t), Some(Fact::Date(0)), "{t}"); }
    for (t, v) in [("Combien font 12 fois 8 ?", 96.), ("Ça fait combien 15 % de 240 ?", 36.), ("240 divisé par 3 ?", 80.), ("Combien font 2 + 3 × 4 ?", 14.), ("Calcule 1 200 moins 350", 850.), ("Combien ça fait douze fois huit ?", 96.), ("What is 7 times 6?", 42.), ("Combien font 19,5 plus 0,5 ?", 20.)] {
        match hear(t) { Some(Fact::Sum { value, .. }) => assert!((value - v).abs() < 1e-9, "{t}: {value}"), o => panic!("{t}: {o:?}") }
    }
    // Une autre question, une heure ailleurs, un vrai travail : pas d'ici.
    for t in ["Il est quelle heure à Tokyo ?", "À quelle heure est le match ?", "Descends 3 fois", "Combien font mes abonnements ?", "Mets 2 fenêtres", "3 fois", "Combien font 4 divisé par 0 ?", "Ouvre 2 onglets", "What is Rust?", "Cherche combien font 3 livres"] { assert_eq!(hear(t), None, "{t}"); }
}

#[test]
fn a_new_folder_never_overwrites() {
    let f = hear("Crée un dossier Photos d'été sur le bureau").unwrap();
    assert_eq!(f, Fact::Folder { name: "Photos d'été".into(), place: Place::Desktop });
    assert_eq!(hear("Crée-moi un dossier dans mes documents qui s'appelle Factures 2026."), Some(Fact::Folder { name: "Factures 2026".into(), place: Place::Documents }));
    assert_eq!(hear("Create a folder called Test"), Some(Fact::Folder { name: "Test".into(), place: Place::Desktop }));
    for t in ["Crée un dossier et range mes photos dedans", "Crée un dossier", "Crée un dossier Vacances sur le bureau et mets les photos dedans", "Fais-moi un dossier sur les robots", "Crée un dossier pour le devis"] { assert_eq!(hear(t), None, "{t}"); }
    let dir = tempfile::tempdir().unwrap();
    let root = |_| Some(dir.path().to_path_buf());
    assert!(f.answer(root).contains("créé") && dir.path().join("Photos d'été").is_dir());
    assert!(f.answer(root).contains("existe déjà"));
}
