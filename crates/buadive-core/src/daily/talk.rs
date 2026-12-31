//! Il parle pendant qu'une action tourne. Trier la phrase sur place : question, remarque, « quand tu auras fini », ou vrai changement.
//! Seul un vrai changement touche à l'action. « Stop » est traité bien avant, sans passer ici.
use crate::french::{fold, is_order};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sort {
    /// Change l'action en cours, ou demande autre chose tout de suite : la tâche s'en occupe.
    Order,
    /// Autre chose, ailleurs, pendant une action longue : l'action se met en pause, puis reprend au même endroit.
    Detour,
    /// À faire après. Le texte sans « quand tu auras fini ».
    Later(String),
    /// Une question, ou une phrase dont le sens n'est pas clair : une petite réponse à côté.
    Ask,
    /// « C'est beau », « merci » : un mot suffit.
    Praise,
}

/// Actions longues qui tiennent la souris (dessin, jeu).
static FRONT: AtomicUsize = AtomicUsize::new(0);
pub struct Front(());
impl Front { pub fn hold() -> Self { FRONT.fetch_add(1, Ordering::Relaxed); Self(()) } }
impl Drop for Front { fn drop(&mut self) { FRONT.fetch_sub(1, Ordering::Relaxed); } }
pub fn front() -> bool { FRONT.load(Ordering::Relaxed) > 0 }

/// Il commence à parler pendant une action : la petite conversation se prépare. Branché par l'agent.
static VOICE: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();
pub fn on_voice(f: impl Fn() + Send + Sync + 'static) { let _ = VOICE.set(Box::new(f)); }
pub fn voice_heard() { if let Some(f) = VOICE.get() { f(); } }

/// Cette phrase, dite pendant une action, se traite à côté.
pub fn beside(text: &str) -> bool { sort(text, front()) != Sort::Order }

const AFTER: &[&str] = &["quand tu auras fini", "quand tu as fini", "quand t auras fini", "quand t as fini", "quand tu auras termine", "quand t as termine", "quand c est fini", "quand ce sera fini", "des que tu as fini", "des que t as fini", "des que c est fini", "une fois que tu as fini", "une fois que t as fini", "une fois que c est fini", "une fois fini", "une fois termine",
    "quand le dessin est fini", "quand le dessin sera fini", "apres le dessin", "apres ce dessin", "apres la partie", "apres ca", "juste apres", "when you re done", "when you are done", "when you finish", "once you re done", "once it s done", "after that", "after this"];
/// Fermer l'action, ou la tenir : jamais une question.
const PRAISE: &[&str] = &["beau", "belle", "magnifique", "super", "genial", "geniale", "parfait", "parfaite", "top", "incroyable", "impressionnant", "stylé", "style", "cool", "nickel", "excellent", "bravo", "merci", "propre", "joli", "jolie", "bien", "nice", "great", "beautiful", "awesome", "perfect", "thanks", "love", "adore", "aime"];
const CRITIC: &[&str] = &["moche", "rate", "ratee", "trop", "pas", "mais", "manque", "plus", "moins", "plutot", "bizarre", "nul", "nulle", "faux", "erreur", "non", "ugly", "wrong", "not", "but", "more", "less", "instead", "rather", "oublie"];
const ASKS: &[&str] = &["c est quoi", "c est qui", "c est ou", "qu est ce", "est ce que", "est ce qu", "pourquoi", "comment", "combien", "quand", "quel", "quelle", "quels", "quelles", "qui", "a quoi", "de quoi", "tu penses", "tu crois", "tu connais", "tu trouves", "tu sais", "tu aimes", "tu preferes", "tu m ecoutes", "tu m entends", "tu es la", "t es la", "tu as fini", "t as fini", "tu en es", "t en es", "ca va",
    "what", "why", "how", "when", "where", "who", "which", "do you", "are you", "is it", "is that", "can you hear", "did you"];
/// « Tu peux me dire... » : une réponse, pas une action.
const TELLS: &[&str] = &["dire", "expliquer", "repondre", "rappeler", "dis", "explique", "rappelle", "raconte", "raconter", "tell", "explain"];

pub fn sort(text: &str, front: bool) -> Sort {
    let folded = fold(text).replace(['\'', '’', '-'], " ");
    let words: Vec<&str> = folded.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    if words.is_empty() || words.len() > 60 { return Sort::Order; }
    let line = format!(" {} ", words.join(" "));
    let has = |p: &str| line.contains(&format!(" {p} "));

    if let Some(after) = AFTER.iter().filter(|p| has(p)).max_by_key(|p| p.len()) {
        // La demande elle-même, avec ses mots d'origine.
        let n = after.split(' ').count();
        let at = (0..words.len()).find(|i| words[*i..].join(" ").starts_with(after)).unwrap_or(0);
        let rest = without(text, at, n);
        if rest.split_whitespace().count() >= 2 && rest.split(|c: char| !c.is_alphanumeric()).any(|w| !w.is_empty() && is_order(w) || matches!(fold(w).as_str(), "tu" | "you" | "je" | "draw")) { return Sort::Later(rest); }
    }
    let orders = |w: &[&str]| w.iter().enumerate().any(|(i, x)| is_order(x) && !TELLS.contains(x) && !(i > 0 && matches!(w[i - 1], "je" | "j" | "il" | "elle" | "ca" | "qui" | "on" | "ils" | "elles" | "a" | "de" | "pour" | "tu" | "t")));
    let starts = |list: &[&str]| { let lead: Vec<&str> = words.iter().copied().skip_while(|w| matches!(*w, "euh" | "et" | "mais" | "bon" | "dis" | "hey" | "ah" | "oh" | "ok" | "du" | "coup" | "en" | "fait" | "au" | "attends" | "and" | "so" | "but")).collect(); let l = format!("{} ", lead.join(" ")); list.iter().any(|p| l.starts_with(&format!("{p} "))) };
    // « Tu peux ouvrir... ? », « est-ce que tu peux mettre... ? » : des ordres polis.
    let polite = words.windows(2).position(|w| matches!(w, ["tu", "peux" | "pourrais" | "vas" | "veux"] | ["peux" | "pourrais", "tu"] | ["can" | "could" | "would", "you"])).map(|i| &words[(i + 2).min(words.len())..]);
    if let Some(rest) = polite {
        let verb = rest.iter().find(|w| !matches!(**w, "me" | "m" | "moi" | "le" | "la" | "les" | "l" | "aussi" | "juste" | "just" | "please"));
        if verb.is_some_and(|v| TELLS.contains(v)) { return Sort::Ask; }
        if verb.is_some_and(|v| is_order(v) || v.ends_with("er") || v.ends_with("ir") || v.ends_with("re")) || matches!(words.first(), Some(&"can" | &"could" | &"would")) && !has("hear") { return if front && elsewhere(&words) { Sort::Detour } else { Sort::Order }; }
    }
    if starts(TELLS) { return Sort::Ask; }
    let asks = text.trim_end().ends_with('?') || starts(ASKS);
    if asks && !orders(&words[..words.len().min(3)]) { return Sort::Ask; }
    if orders(&words) { return if front && elsewhere(&words) { Sort::Detour } else { Sort::Order }; }
    if words.len() <= 9 && PRAISE.iter().any(|p| words.contains(p)) && !CRITIC.iter().any(|c| words.contains(c)) { return Sort::Praise; }
    // Une phrase sans ordre pendant un long dessin : la petite conversation dit si elle change quelque chose.
    // Pendant une tâche courte, « le deuxième », « en bleu » complètent la demande.
    if front && !CRITIC.iter().any(|c| words.contains(c)) && words.len() >= 4 { Sort::Ask } else { Sort::Order }
}

/// Ouvrir une appli, une page, un dossier : rien à voir avec l'image ou la partie en cours.
fn elsewhere(words: &[&str]) -> bool {
    const GO: &[&str] = &["ouvre", "ouvrir", "lance", "lancer", "va", "aller", "cherche", "chercher", "ferme", "fermer", "reduis", "affiche", "open", "launch", "close", "search", "go"];
    const HERE: &[&str] = &["dessin", "dessine", "dessiner", "toile", "image", "trait", "traits", "couleur", "couleurs", "paint", "pinceau", "crayon", "partie", "jeu", "ca", "le", "drawing", "canvas", "picture", "game", "it", "that", "nouveau", "nouvelle", "autre"];
    words.iter().any(|w| GO.contains(w)) && !words.iter().any(|w| HERE.contains(w))
}

/// Retire `n` mots à partir du mot `at`, sans toucher au reste.
fn without(text: &str, at: usize, n: usize) -> String {
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut open = None;
    for (i, c) in text.char_indices() {
        match (c.is_alphanumeric(), open) { (true, None) => open = Some(i), (false, Some(s)) => { spans.push((s, i)); open = None; } _ => {} }
    }
    if let Some(s) = open { spans.push((s, text.len())); }
    let (Some(a), Some(b)) = (spans.get(at), spans.get(at + n - 1)) else { return text.trim().into() };
    let (head, tail) = (text[..a.0].trim_end_matches([' ', ',', ';']), text[b.1..].trim_start_matches([' ', ',', ';', '.', ':', '\'', '’']));
    let head = match head.trim().to_lowercase().as_str() { "et" | "puis" | "ok" | "and" | "bon" => "", _ => head };
    format!("{head} {tail}").trim().trim_start_matches([',', '.', ' ']).to_string()
}

#[test]
fn speech_during_an_action_is_sorted_without_a_model() {
    use Sort::*;
    for t in ["Tu en es où ?", "C'est quoi ce que tu dessines en haut ?", "Pourquoi tu as choisi du violet ?", "Tu m'écoutes ?", "Est-ce que tu connais Van Gogh ?", "Tu peux me dire combien de temps il reste ?", "Tu trouves ça joli ?", "What are you drawing?", "Dis, il fait quel temps à Paris ?", "Tu penses que ça va être bien ?", "Explique-moi ce que tu fais"] { assert_eq!(sort(t, true), Ask, "{t}"); }
    for t in ["Non, en bleu plutôt", "Ferme le dessin", "Ouvre une nouvelle toile", "Fais la lune plus grosse", "Est-ce que tu peux mettre la lune à gauche ?", "La lune est ratée", "Refais-le en partant de ce dessin", "Mets plus d'étoiles, tu peux ?", "Change la couleur du ciel", "C'est moche"] { assert_eq!(sort(t, true), Order, "{t}"); }
    for t in ["Ouvre Spotify", "Tu peux ouvrir Discord ?", "Can you open Discord?", "Cherche une recette de crêpes sur Internet"] { assert_eq!((sort(t, true), sort(t, false)), (Detour, Order), "{t}"); }
    for t in ["C'est magnifique !", "Merci, c'est super", "J'adore", "Trop cool".trim_start_matches("Trop "), "That's beautiful"] { assert_eq!(sort(t, true), Praise, "{t}"); }
    assert_eq!(sort("Quand tu auras fini, ouvre Discord.", true), Later("ouvre Discord.".into()));
    assert_eq!(sort("Ouvre Discord quand t'as fini", false), Later("Ouvre Discord".into()));
    assert_eq!(sort("Et après ça, tu dessines un chat", true), Later("tu dessines un chat".into()));
    assert_eq!(sort("When you're done, open Discord", true), Later("open Discord".into()));
    assert_eq!(sort("Tu as fini ?", true), Ask);
    // Une tâche courte : un complément reste un complément.
    assert_eq!(sort("Le deuxième de la liste en partant du haut", false), Order);
    assert_eq!(sort("Ma sœur arrive ce soir avec les enfants", true), Ask);
}
