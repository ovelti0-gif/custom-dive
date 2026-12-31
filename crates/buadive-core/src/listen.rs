//! A-t-il fini de parler ? Le silence seul ne suffit pas : « ouvre Opera » est fini, « et ensuite, euh » ne l'est pas.
//! Tout se décide ici, sans modèle, à partir de la phrase et de la longueur du silence.
use crate::french::fold;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    /// Phrase entière : ponctuée, et rien n'annonce une suite.
    Done,
    /// Rien ne le dit : attendre comme d'habitude.
    Maybe,
    /// Il annonce une suite : « j'ai une question à te poser ».
    Announced,
    /// La grammaire attend un mot : « tu cliques sur », « dans laquelle il était ».
    Open,
    /// « euh » à la fin : il cherche ses mots.
    Hesitating,
}

/// Le silence de base réglé dans l'appli, en millisecondes. Les autres délais s'en déduisent.
pub const USUAL_MS: u64 = 780;
/// Une phrase courte et finie part aussi vite que dans la version 14.
pub const QUICK_MS: u64 = 480;
/// Une commande entière faite sur place, que rien ne prolonge : « coupe le son », « quelle heure il est ? ».
pub const LOCAL_MS: u64 = 320;

const HUM: &[&str] = &["euh", "heu", "euhm", "euhh", "heuu", "hum", "hmm", "mmh", "mh", "uh", "um", "erm", "bah", "ben", "beh"];
/// Dits en cherchant ses mots, jamais la fin d'une demande.
const SEARCHING: &[&str] = &["genre", "en fait", "du coup", "en gros", "tu sais", "tu vois", "comment dire", "je sais pas", "je ne sais pas", "enfin", "c est a dire", "disons", "un truc du genre", "je veux dire", "par exemple", "imaginons", "imagine", "ouais mais", "oui mais", "non mais"];
const OPEN_WORDS: &[&str] = &[
    "le", "les", "l", "un", "une", "des", "du", "de", "d", "au", "aux", "a", "sur", "dans", "avec", "pour", "sans", "par", "chez", "vers", "entre", "sous", "et", "ou", "mais", "donc", "puis", "ensuite",
    "alors", "que", "qu", "qui", "dont", "quand", "si", "comme", "car", "parce", "mon", "ma", "mes", "ton", "ta", "tes", "son", "sa", "ses", "notre", "nos", "votre", "leur", "leurs", "ce", "cet", "cette", "ces",
    "je", "j", "tu", "il", "elle", "on", "nous", "vous", "ils", "elles", "ne", "n", "me", "m", "te", "t", "se", "s", "est", "es", "suis", "sont", "etait", "etaient", "etais", "vas", "va", "vais", "vont", "peux", "peut", "veux",
    "veut", "dois", "doit", "faut", "faudrait", "aimerais", "voudrais", "as", "ai", "ont", "avait", "avais", "quel", "quelle", "quels", "quelles", "chaque", "plusieurs", "quelques", "laquelle", "lequel", "lesquels", "lesquelles", "duquel",
    "tres", "aussi bien", "the", "my", "to", "of", "with", "and", "or", "in", "on the",
];
/// Verbes à l'infinitif qui attendent leur objet : « tu vas lancer... la musique ».
const NEEDS_OBJECT: &[&str] = &["lancer", "ouvrir", "mettre", "faire", "cliquer", "ecrire", "envoyer", "chercher", "trouver", "aller", "demander", "dire", "prendre", "ajouter", "remplacer", "changer", "dessiner", "creer", "fermer", "choisir", "utiliser"];
/// Ces fins-là sont entières malgré leur dernier mot.
const CLOSED: &[&str] = &["et tout", "je t en prie", "vas y", "allons y", "va y", "c est bon", "on y va", "je vais y aller", "tu en es ou", "ou est ce que tu es", "qui tu es", "tu peux", "vas y tu peux", "je veux", "comme tu veux", "si tu veux", "quand tu veux", "comme tu peux", "si tu peux", "j y vais", "qui es", "ou il est", "ou elle est", "quoi que ce soit", "qu est ce que c est", "c est qui", "t es qui", "le son", "du son", "mon son", "un son", "tu fais quoi", "a toi", "c est ca"];
const ANNOUNCES: &[&str] = &["j ai une question", "une question a te poser", "question a poser", "j ai un truc a te dire", "je vais te dire", "je vais te donner", "je vais te demander", "ecoute moi", "ecoute bien", "voila ce que tu vas faire", "ce que tu vas faire", "voici ce que", "attends", "je te dis", "alors voila", "je t explique", "tiens", "regarde", "une serie de choses", "j aimerais que tu fasses un truc", "j ai une idee"];

fn words(text: &str) -> Vec<String> { fold(text).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect() }
fn ends_with(all: &[String], phrase: &str) -> bool {
    let p: Vec<&str> = phrase.split(' ').collect();
    all.len() >= p.len() && all[all.len() - p.len()..].iter().zip(&p).all(|(a, b)| a == b)
}
/// La dernière phrase, après un point ou une question.
fn last_sentence(text: &str) -> &str {
    let t = text.trim().trim_end_matches(['.', '!', '?', '…', ' ']);
    t.rfind(['.', '!', '?', '…']).map_or(t, |i| t[i..].trim_start_matches(['.', '!', '?', '…', ' ']))
}

pub fn ending(text: &str) -> Ending {
    let t = text.trim();
    let all = words(t);
    let Some(last) = all.last() else { return Ending::Maybe };
    if HUM.contains(&last.as_str()) { return Ending::Hesitating; }
    let sentence = words(last_sentence(t));
    let closed = CLOSED.iter().any(|c| ends_with(&sentence, c)) && (sentence.len() >= 2 || t.ends_with('?'));
    // « Ouvre-le » est fini, « ouvre le » attend un nom.
    let closed = closed || t.trim_end_matches(|c: char| !c.is_alphanumeric()).to_lowercase().ends_with(&format!("-{last}")) && matches!(last.as_str(), "le" | "les" | "moi" | "lui" | "en" | "y") || t.to_lowercase().trim_end_matches(|c: char| !c.is_alphanumeric()).ends_with("-la");
    let dots = t.ends_with('…') || t.ends_with("..");
    let question = t.ends_with('?');
    // « là » finit une phrase, « la » en attend une autre.
    let accent = t.trim_end_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    let la = last == "la" && !accent.ends_with("là");
    let ou = last == "ou" && accent.ends_with("où");
    if t.ends_with([',', ':', ';']) && !closed { return Ending::Open; }
    if !question && SEARCHING.iter().any(|s| ends_with(&all, s)) { return if dots || sentence.len() <= 4 { Ending::Hesitating } else { Ending::Maybe }; }
    if !closed && !question && !ou && (la || OPEN_WORDS.contains(&last.as_str()) || crate::french::is_unfinished(t)) { return Ending::Open; }
    if !question && !closed && sentence.len() >= 2 && NEEDS_OBJECT.contains(&last.as_str()) { return Ending::Open; }
    // « Et ensuite. », « Après. » : la reconnaissance met un point à chaque respiration.
    if !question && matches!(sentence.iter().map(String::as_str).collect::<Vec<_>>()[..], ["et"] | ["apres"] | ["et", "apres"] | ["finalement"] | ["et", "la"] | ["ok"] | ["okay"] | ["bon"] | ["alors"] | ["donc"] | ["voila"]) && !(matches!(last.as_str(), "ok" | "okay" | "voila") && all.len() > 3) { return Ending::Open; }
    if dots { return Ending::Open; }
    if !question && crate::daily::top::promise(last_sentence(t)) { return Ending::Announced; }
    if !question && sentence.len() <= 14 && ANNOUNCES.iter().any(|a| { let s = sentence.join(" "); s.ends_with(a) || (s.starts_with(a) && sentence.len() <= a.split(' ').count() + 3) }) { return Ending::Announced; }
    if t.ends_with(['.', '!', '?']) { Ending::Done } else { Ending::Maybe }
}

/// La phrase attend encore quelque chose.
pub fn is_open(text: &str) -> bool { matches!(ending(text), Ending::Open | Ending::Hesitating) }

/// Le texte dicté peut contenir plusieurs phrases : « écris-lui que... ».
fn dictates(first: &[String]) -> bool {
    first.iter().take(9).any(|w| matches!(w.as_str(), "ecris" | "ecrire" | "note" | "noter" | "reponds" | "repondre" | "redige" | "dicte" | "envoie" | "traduis"))
}

/// Silence à attendre avant de considérer la demande comme finie.
/// `usual` : le silence réglé dans l'appli. `noting` : il dicte une liste d'ordres.
pub fn silence_ms(text: &str, usual: u64, noting: bool) -> u64 {
    let all = words(text);
    let scale = |ms: u64| ms * usual.max(300) / USUAL_MS;
    match ending(text) {
        Ending::Done if !noting && all.len() <= 9 && crate::daily::is_whole(text) => scale(LOCAL_MS),
        Ending::Hesitating => scale(2_100),
        Ending::Open => scale(1_800),
        Ending::Announced => scale(1_500),
        // Plus la demande est longue, plus il respire entre deux phrases, et moins une demi-seconde se remarque.
        Ending::Maybe => scale(if all.len() > 14 { 1_150 } else { USUAL_MS }),
        Ending::Done => scale(match all.len() {
            0..=10 => QUICK_MS,
            11..=22 => 700,
            _ => 950,
        } + if dictates(&all) && all.len() > 4 { 320 } else { 0 } + if noting { 250 } else { 0 }),
    }
}

/// Combien de temps garder un bout de phrase en attendant la suite.
pub const HOLD_MS: u64 = 5_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fate {
    /// À faire tout de suite.
    Send,
    /// Attendre la suite. Si rien ne vient, l'envoyer quand même.
    HoldThenSend,
    /// Attendre la suite. Si rien ne vient, l'oublier : il n'y avait rien à faire.
    HoldThenDrop,
}

/// Ce qu'on fait d'une phrase une fois le silence écoulé.
pub fn fate(text: &str) -> Fate {
    if !is_open(text) { return Fate::Send; }
    // « Ouvre Opera et... » : le début suffit pour agir.
    let kept = without_tail(text);
    let real = words(&kept);
    let asks = kept.contains('?') || real.iter().any(|w| crate::french::is_order(w));
    if asks && real.len() >= 2 && !is_open(&kept) && !crate::french::is_unfinished(&kept) { return Fate::HoldThenSend; }
    Fate::HoldThenDrop
}

/// La phrase sans ses derniers mots en suspens : « ouvre Opera et euh » devient « ouvre Opera ».
pub fn without_tail(text: &str) -> String {
    let mut kept: Vec<&str> = text.split_whitespace().collect();
    while let Some(last) = kept.last() {
        let w = words(last);
        let done = last.ends_with(['.', '!', '?']) && !last.ends_with("..");
        let hum = w.iter().all(|w| HUM.contains(&w.as_str()));
        if hum || (!done && w.last().is_some_and(|w| OPEN_WORDS.contains(&w.as_str()) || matches!(w.as_str(), "apres" | "en" | "la"))) { kept.pop(); } else { break; }
    }
    kept.join(" ").trim_end_matches([',', '…', ' ', ':']).trim_end_matches("..").to_string()
}

/// Recolle deux bouts d'une même demande.
pub fn join(first: &str, next: &str) -> String {
    let mut a = first.trim().to_string();
    // Le « euh » et les points de suspension du premier bout ne servent plus.
    loop {
        let before = a.len();
        a = a.trim_end_matches(['…', ' ']).to_string();
        while a.ends_with("..") { a.truncate(a.trim_end_matches('.').len()); }
        if let Some((head, last)) = a.rsplit_once(' ') && words(last).iter().all(|w| HUM.contains(&w.as_str())) && !words(last).is_empty() { a = head.trim_end().to_string(); }
        if a.len() == before { break; }
    }
    let b = next.trim();
    if a.is_empty() { return b.to_string(); }
    if b.is_empty() { return a; }
    if is_open(&a) { a = a.trim_end_matches(['.', '!', '?', ' ']).to_string(); }
    format!("{a} {b}")
}

const LINKS: &[&str] = &["et", "mais", "ou", "puis", "ensuite", "apres", "avec", "sur", "dans", "pour", "parce", "sauf", "sans", "aussi", "enfin", "plutot", "genre", "qui", "que", "dont", "euh", "heu", "ainsi", "comme", "a", "au", "aux", "du", "de", "des", "chez", "and", "then", "but", "with", "also"];
const FIXES: &[&str] = &["non", "nan", "pardon", "je veux dire", "je voulais dire", "enfin non", "en fait", "ou plutot", "finalement", "pas"];

/// La nouvelle phrase prolonge-t-elle la précédente, déjà partie, au lieu d'être une autre demande ?
/// `gap_ms` : silence entre les deux.
pub fn continues(before: &str, next: &str, gap_ms: u64) -> bool {
    let b = words(next);
    let Some(first) = b.first() else { return true };
    let open = matches!(ending(before), Ending::Open | Ending::Hesitating | Ending::Announced);
    if open && gap_ms <= 6_000 { return true; }
    if gap_ms > 4_000 { return false; }
    if LINKS.contains(&first.as_str()) || FIXES.iter().any(|f| b.join(" ").starts_with(&format!("{f} "))) { return true; }
    // Un nom tout seul : « la musique sur Spotify ». Un verbe ou une question est une autre demande.
    let verb = |w: &String| crate::french::is_order(w) || matches!(w.as_str(), "est" | "es" | "c" | "tu" | "je" | "j" | "t" | "il" | "elle" | "on" | "merci" | "stop" | "oui" | "ok" | "ouais" | "top" | "go");
    let names = matches!(first.as_str(), "le" | "la" | "les" | "l" | "un" | "une" | "des" | "mon" | "ma" | "mes" | "ce" | "cette" | "ces" | "celui" | "celle");
    gap_ms <= 2_500 && (names || b.len() == 1) && b.len() <= 6 && !next.trim_end().ends_with('?') && !b.iter().any(verb)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (phrase telle que la reconnaissance la donne, silence attendu en ms). Les phrases sont inventées, sur le modèle
    /// d'une dictée hésitante. Afficher le tableau : `cargo test -p buadive-core listen -- --nocapture`.
    const TABLE: &[(&str, u64)] = &[
        // Courtes et finies : aussi vite que la version 14.
        ("Ouvre Opera.", 480), ("Mets la musique.", 480), ("Ferme Discord.", 480), ("Baisse le son.", 320), ("Quelle heure il est ?", 320), ("Combien font 12 fois 8 ?", 320), ("Coupe le son.", 480), ("Baisse un peu le son.", 320), ("Mets le son à 30.", 320), ("Ferme l'onglet.", 480),
        // Une suite est courante : le délai ne bouge pas.
        ("Descends.", 480), ("Mets en pause.", 480), ("Monte.", 480), ("Tu m'entends ?", 480),
        ("Vas-y.", 480), ("Ouvre-le.", 480), ("Ils sont pas côte à côte là.", 480), ("Va sur YouTube et mets une vidéo de chats.", 480), ("Mets en pause Spotify.", 320),
        ("C'est bon.", 480), ("Merci, c'est parfait.", 480), ("Ouvre Discord aussi.", 480), ("Tu en es où ?", 320), ("Comme tu veux.", 480), ("Efface tout et recommence.", 480),
        // Sans ponctuation : le délai habituel.
        ("Ouvre Opera", 780), ("Mets la vidéo en grand", 780),
        // La grammaire attend un mot.
        ("Ouvre", 1800), ("Ouvre la", 1800), ("Clique sur.", 1800), ("Tu vas.", 1800), ("Ensuite, tu vas...", 1800), ("Et ensuite", 1800), ("Ouvre Opera et", 1800), ("Ouvre Opera et.", 1800),
        ("Dans le dossier dans lequel", 1800), ("Cherche dans le dossier dans lequel il était.", 1800), ("Ce que je veux, c'est que pour.", 1800), ("Je voudrais que tu", 1800),
        ("Tu vas lancer.", 1800), ("Écris-lui que", 1800), ("Ouvre Discord, YouTube,", 1800), ("Fais-moi un dessin de.", 1800), ("Est-ce que t'es...", 1800), ("Finalement.", 1800), ("C'est un peu bateau...", 1800),
        ("Ok j'ai mon...", 1800), ("Mets la musique sur", 1800), ("Je veux que tu ouvres le", 1800),
        // Il cherche ses mots.
        ("Sky aussi euhm.", 2100), ("Ensuite euh.", 2100), ("Ouvre euh", 2100), ("Tu mets en pause, euh.", 2100), ("Non mais genre...", 2100), ("En fait.", 2100), ("Euh, en gros...", 2100),
        // Il annonce la suite.
        ("Dis, j'ai une question.", 1500), ("Écoute-moi.", 1500), ("Bon, je vais te dire plusieurs choses.", 1500), ("Attends.", 1500),
        // Longues : il respire entre deux phrases.
        ("Tu peux mettre la vidéo en pause, réduire la fenêtre et ouvrir mes téléchargements.", 700),
        ("Dans Discord tu envoies salut à Paul, ensuite tu lances la musique sur Spotify, et après tu mets la vidéo YouTube qui est à l'écran en pause.", 950),
        ("Écris à Paul que j'arrive dans dix minutes.", 800),
    ];

    #[test]
    fn a_table_of_spoken_french() {
        let mut wrong = 0;
        for (text, expected) in TABLE {
            let ms = silence_ms(text, USUAL_MS, false);
            println!("{ms:>5} ms  {:<11} {text}", format!("{:?}", ending(text)));
            if ms != *expected { wrong += 1; println!("            attendu {expected}"); }
        }
        assert_eq!(wrong, 0);
    }

    #[test]
    fn a_fragment_waits_and_is_forgotten_when_nothing_follows() {
        for t in ["Sky aussi euhm.", "Mm ouais, c'est un peu bateau...", "Ok j'ai mon...", "Et ensuite", "Est-ce que euh", "Euh.", "Tu vas."] { assert_eq!(fate(t), Fate::HoldThenDrop, "{t}"); }
        for t in ["Ouvre Opera et", "Ferme Discord et ensuite euh.", "Mets la musique, euh"] { assert_eq!(fate(t), Fate::HoldThenSend, "{t}"); }
        for t in ["Ouvre Opera.", "Ouvre Opera", "Tu m'entends ?", "Merci."] { assert_eq!(fate(t), Fate::Send, "{t}"); }
        assert_eq!(without_tail("Ferme Discord et ensuite euh."), "Ferme Discord");
        assert_eq!(without_tail("Ouvre Opera et"), "Ouvre Opera");
    }

    #[test]
    fn pieces_are_joined_without_their_hesitations() {
        assert_eq!(join("Ouvre Opera et euh...", "va sur YouTube."), "Ouvre Opera et va sur YouTube.");
        assert_eq!(join("Cherche dans le dossier dans lequel.", "il y a le devis"), "Cherche dans le dossier dans lequel il y a le devis");
        assert_eq!(join("Ouvre Opera.", "Et Discord."), "Ouvre Opera. Et Discord.");
        assert_eq!(join("", "Ouvre"), "Ouvre");
    }

    #[test]
    fn the_next_sentence_is_a_sequel_or_another_request() {
        assert!(continues("Ouvre Opera.", "Et va sur YouTube.", 1_500));
        assert!(continues("Lance la musique.", "Sur Spotify.", 1_200));
        assert!(continues("Ouvre Discord.", "Non, Spotify.", 1_500));
        assert!(continues("J'ai une question.", "Est-ce que tu peux dessiner ?", 4_500));
        assert!(continues("Tu vas lancer.", "La musique sur Spotify.", 3_000));
        assert!(!continues("Ouvre Opera.", "Mets la musique.", 1_500));
        assert!(!continues("Ouvre Opera.", "Tu m'entends ?", 1_500));
        assert!(!continues("Ouvre Opera.", "Et va sur YouTube.", 9_000));
        assert!(!continues("Ouvre Opera.", "Merci.", 1_000));
        assert!(continues("Cherche une vidéo.", "Le dernier de Paul.", 1_000));
        assert!(!continues("Ouvre Opera.", "Apporte de la rapidité.", 1_500));
    }
}
