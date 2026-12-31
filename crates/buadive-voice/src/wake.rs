//! « Sky » : on l'appelle, ou on parle de lui ? Le nom doit ouvrir la phrase, puis la suite tranche.
//! Dans le doute, la phrase finie réveille ; le réveil avant la fin demande d'être sûr.
use buadive_core::french::fold;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Call {
    /// Un ordre, une question, ou le nom seul.
    Sure(String),
    /// Peut-être un appel.
    Maybe(String),
    /// On parle de Sky, ou d'autre chose.
    No,
}

const NAMES: &[&str] = &["sky", "skye", "skai", "skay", "skaille", "scaille", "scai"];
/// Le nom collé au « hey ».
const GLUED: &[&str] = &["heysky", "eskai", "eskaille", "haskai", "hesky", "esky"];
const HEY: &[&str] = &["hey", "he", "hei", "ey", "hay", "eh"];
/// « Et Sky » est souvent un « hey Sky » mal entendu, mais pas toujours.
const GREET: &[&str] = &["e", "et", "ok", "okay", "dis", "salut", "allo", "coucou", "bonjour", "bonsoir"];
const LEAD: &[&str] = &["bon", "alors", "euh", "heu", "hum", "ah", "oh", "bah", "ben", "donc", "non", "oui", "merci", "vas", "y", "du", "coup", "attends"];

/// Mots sans information entre le nom et la demande.
const SOFT: &[&str] = &["euh", "heu", "hum", "bon", "alors", "donc", "bah", "ben", "stp", "svp", "du coup", "s il te plait", "s il vous plait", "vas y", "maintenant", "allez", "frere", "mec"];

/// Débuts de demande ou de question.
const ASKS: &[&str] = &[
    "tu", "t", "toi", "est ce", "es tu", "as tu", "peux tu", "peut tu", "peus tu", "pourrais tu", "veux tu", "sais tu", "vois tu", "que penses tu", "dis moi", "dis",
    "comment", "combien", "pourquoi", "quand", "quel", "quelle", "quels", "quelles", "qu est ce", "qu en", "ou est", "ou sont", "ou en", "c est quoi", "c est qui", "c est ou", "c est quand", "c est combien",
    "il est quelle", "il y a quoi", "il fait quel", "il fait combien", "il faut que", "faut que", "il faudrait", "faudrait", "faut",
    "je veux", "je voudrais", "j aimerais", "je cherche", "j ai besoin", "j ai envie", "je peux", "on peut", "on va", "on fait", "on joue", "on regarde", "aide", "a l aide", "va y", "au secours",
    "stop", "pause", "merci", "non", "oui", "ok", "bonjour", "bonsoir", "salut", "bonne nuit", "au revoir", "mode", "plus fort", "moins fort", "volume", "zoom",
    // Anglais mêlé au français.
    "open", "close", "play", "search", "go", "show", "what", "how", "why", "can you", "could you", "please", "scroll", "mute", "next", "write", "type", "draw", "turn", "set", "find", "click", "tell",
];

/// Ordres qui ne se confondent pas avec « Sky fait », « Sky met ».
const ORDERS: &[&str] = &[
    "ouvre", "rouvre", "ferme", "lance", "relance", "demarre", "mets", "remets", "met", "remet", "fais", "fait", "refais", "refait", "cherche", "recherche", "trouve", "regarde", "ecoute", "ecris", "tape", "reponds",
    "envoie", "dessine", "colorie", "peins", "ajoute", "enleve", "supprime", "efface", "clique", "appuie", "monte", "baisse", "augmente", "diminue", "descends", "remonte", "coupe", "copie", "colle", "montre",
    "affiche", "cache", "reduis", "agrandis", "range", "place", "deplace", "passe", "change", "corrige", "modifie", "remplace", "traduis", "resume", "explique", "raconte", "donne", "rappelle", "lis", "joue", "rejoue", "continue",
    "arrete", "attends", "reviens", "retourne", "actualise", "recharge", "quitte", "reprends", "recommence", "laisse", "annule", "oublie", "retiens", "note", "apprends", "active", "desactive", "allume", "eteins",
    "enregistre", "sauvegarde", "telecharge", "installe", "verifie", "teste", "essaie", "essaye", "compare", "prepare", "organise", "cree", "remplis", "selectionne", "tourne", "bouge", "sors", "viens", "reveille", "dors", "tais", "prends", "garde", "va", "vas", "defile", "devine",
];
/// Après un ordre, ces mots montrent plutôt un récit : « Sky fait n'importe quoi ».
const STORY: &[&str] = &["pas", "rien", "jamais", "toujours", "souvent", "trop", "mal", "mieux", "tres", "vraiment", "n", "ne", "du temps", "longtemps", "etre", "avoir", "falloir", "bien", "chier", "que", "quand", "tout seul", "deja", "encore", "des fois", "parfois", "plutot"];
/// « Sky met », « Sky fait », « Sky va », « Sky ouvre » : la même chose à l'oreille que l'ordre.
const TWINS: &[&str] = &["met", "remet", "fait", "refait", "va", "ouvre", "ferme", "lance", "cherche", "trouve", "regarde", "ecoute", "tape", "dessine", "clique", "monte", "coupe", "passe", "change", "joue", "arrete", "marche", "laisse", "oublie", "explique", "donne", "prends", "continue", "essaie"];

/// Verbes et mots qui suivent un nom dont on parle.
const ABOUT: &[&str] = &[
    "est", "etait", "sera", "serait", "a", "avait", "aura", "aurait", "peut", "pouvait", "pourra", "pourrait", "veut", "voulait", "doit", "devrait", "sait", "savait", "vient", "marche", "marchait", "fonctionne", "bug", "bugue", "beug", "plante", "comprend", "comprenait", "repond",
    "reagit", "rame", "parle", "reste", "devient", "semble", "commence", "utilise", "coute", "tient", "dit", "faisait", "allait", "mettait", "ouvrait", "arrive", "s", "se", "n", "ne", "m", "me", "nous", "lui", "y", "en",
    "et", "ou", "de", "du", "des", "d", "dans", "sur", "avec", "sans", "par", "pour", "contre", "qui", "que", "dont", "comme", "aussi", "non plus", "mais", "car", "parce",
    "sport", "sports", "news", "tv", "box", "blue", "team", "is", "was", "has", "and", "of", "will", "can t",
];
/// Il parle de quelqu'un ou de quelque chose, sauf si la phrase est une question.
const SOMEONE: &[&str] = &["il", "elle", "ils", "elles", "on", "ca", "c", "ce", "cette", "celui"];
const NOUNS: &[&str] = &["le", "la", "les", "l", "un", "une", "mon", "ma", "mes", "ton", "ta", "son", "sa", "notre", "je", "j"];
const QUESTION: &[&str] = &["quoi", "qui", "quel", "quelle", "quels", "quelles", "combien", "comment", "pourquoi", "quand", "ou"];

fn starts(text: &str, with: &str) -> bool {
    text.strip_prefix(with).is_some_and(|r| r.is_empty() || r.starts_with(' '))
}

/// Réveil avant la fin de la phrase : il faut un ordre clair, et que le dernier mot, peut-être
/// coupé, ne puisse pas en faire un récit (« Sky ouvre tou… jours Opera »).
pub(crate) fn early(transcript: &str) -> bool {
    let Call::Sure(rest) = call(transcript) else { return false };
    let folded = fold(&rest);
    let all: Vec<&str> = folded.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    if all.len() < 2 { return false }
    !(TWINS.contains(&all[0]) && STORY.iter().any(|s| s.starts_with(&all[1..].join(" "))))
}

pub(crate) fn call(transcript: &str) -> Call {
    let words: Vec<&str> = transcript.split_whitespace().collect();
    let plain = |w: &str| fold(w.trim_matches(|c: char| !c.is_alphanumeric()));
    let is_name = |w: &&str| NAMES.contains(&plain(w).as_str());
    let Some(first) = words.first().map(|w| plain(w)) else { return Call::No };
    let (mut hey, mut leads) = (false, 0);
    let mut at = if GLUED.contains(&first.as_str()) {
        hey = true;
        1
    } else if words.first().is_some_and(is_name) {
        0
    } else if HEY.contains(&first.as_str()) || GREET.contains(&first.as_str()) {
        let Some(second) = words.get(1) else { return Call::No };
        let name = plain(second);
        // Après « hey », la reconnaissance écrit aussi « Skype » ou « Kai ».
        if !is_name(second) && !matches!(name.as_str(), "skype" | "skydive" | "kai") { return Call::No }
        if name == "kai" && !HEY.contains(&first.as_str()) { return Call::No }
        hey = HEY.contains(&first.as_str());
        2
    } else {
        // « Bon, Sky, ouvre Opera ».
        leads = words.iter().take_while(|w| LEAD.contains(&plain(w).as_str())).count();
        if leads == 0 || leads > 3 || !words.get(leads).is_some_and(is_name) { return Call::No }
        leads
    };
    // « Sky, Sky, ouvre Opera ».
    while words.get(at).is_some_and(is_name) { at += 1; }
    let paused = words[at - 1].ends_with([',', '!', '?', '.', ':', '…']);
    let rest = words[at..].join(" ").trim_start_matches([',', ':', '-', '!', '?', '.', '…', ' ']).trim().to_string();
    let folded = fold(&rest);
    let all: Vec<&str> = folded.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let mut text = all.join(" ");
    while let Some(next) = SOFT.iter().find(|s| starts(&text, s)).map(|s| text[s.len()..].trim_start().to_string()) { text = next; }
    if text.is_empty() {
        return if leads > 1 { Call::No } else { Call::Sure(rest) };
    }
    let asks = transcript.trim_end().ends_with('?');
    let sure = |rest: String| Call::Sure(rest);
    if hey || ASKS.iter().any(|a| starts(&text, a)) { return sure(rest); }
    let (verb, after) = text.split_once(' ').unwrap_or((&text, ""));
    if ORDERS.contains(&verb) {
        let story = TWINS.contains(&verb) && STORY.iter().any(|s| starts(after, s));
        return match (story, paused || asks) {
            (false, _) => sure(rest),
            (true, true) => Call::Maybe(rest),
            (true, false) => Call::No,
        };
    }
    if SOMEONE.contains(&verb) {
        return if asks || after.split(' ').any(|w| QUESTION.contains(&w)) { Call::Maybe(rest) } else { Call::No };
    }
    if ABOUT.contains(&verb) {
        // « Sky, qui a gagné le match ? », « Sky, dans Opera, ferme l'onglet ».
        let place = paused && matches!(verb, "dans" | "sur" | "avec" | "pour" | "qui" | "que" | "en" | "a");
        return if place || (asks && matches!(verb, "qui" | "que")) { Call::Maybe(rest) } else { Call::No };
    }
    if NOUNS.contains(&verb) && !paused && !asks && all.len() > 5 { return Call::No; }
    if leads > 0 && !paused { return Call::No; }
    Call::Maybe(rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Phrase, demande attendue, et réveil dès le début ou seulement une fois finie.
    pub(crate) const CALLS: &[(&str, &str, bool)] = &[
        ("Sky.", "", true), ("Sky ?", "", true), ("Hey Sky !", "", true), ("Skaï !", "", true), ("Dis Sky", "", true),
        ("Sky, ouvre Opera", "ouvre Opera", true), ("Sky ouvre Opera", "ouvre Opera", true), ("Sky ouvre-moi YouTube et Discord", "ouvre-moi YouTube et Discord", true),
        ("Hé, Skaï, ouvre Discord et regarde ma notification.", "ouvre Discord et regarde ma notification.", true),
        ("Eh Skype, réduis tout", "réduis tout", true), ("Hey Kai, mets pause", "mets pause", true),
        ("Skaï tu m'entends ?", "tu m'entends ?", true), ("Sky tu peux monter le son", "tu peux monter le son", true),
        ("Sky, euh, mets la musique", "euh, mets la musique", true), ("Sky Sky mets pause", "mets pause", true),
        ("Bon, Sky, ferme Opera", "ferme Opera", true), ("Euh Sky, lance Spotify", "lance Spotify", true), ("Ok Sky, dessine un chat", "dessine un chat", true),
        ("Alors Sky tu fais quoi ?", "tu fais quoi ?", true), ("Merci Sky, tu peux t'arrêter là", "tu peux t'arrêter là", true),
        ("Sky c'est quoi la météo", "c'est quoi la météo", true), ("Sky, il est quelle heure ?", "il est quelle heure ?", true),
        ("Sky est-ce que mon téléchargement est fini ?", "est-ce que mon téléchargement est fini ?", true),
        ("Sky peux-tu fermer Discord", "peux-tu fermer Discord", true), ("Sky, pourquoi mon PC rame ?", "pourquoi mon PC rame ?", true),
        ("Sky, qu'est-ce qui ralentit mon PC ?", "qu'est-ce qui ralentit mon PC ?", true), ("Sky fait un dessin de maison", "fait un dessin de maison", true),
        ("Sky va sur YouTube", "va sur YouTube", true), ("Sky met la vidéo en plein écran", "met la vidéo en plein écran", true),
        ("Sky je veux regarder un film", "je veux regarder un film", true), ("Sky, il faut que tu ouvres Opera", "il faut que tu ouvres Opera", true),
        ("Sky mode travail", "mode travail", true), ("Sky open Spotify please", "open Spotify please", true), ("Sky stop", "stop", true),
        ("Sky, combien de RAM j'utilise ?", "combien de RAM j'utilise ?", true), ("Sky remets comme avant", "remets comme avant", true),
        // Moins clair : la fin de la phrase décide, et elle réveille.
        ("Sky, qui a gagné le match hier ?", "qui a gagné le match hier ?", false), ("Sky, la météo de demain", "la météo de demain", false),
        ("Sky la météo", "la météo", false), ("Sky, YouTube", "YouTube", false), ("Sky, dans Opera, ferme l'onglet", "dans Opera, ferme l'onglet", false),
        ("Sky, il se passe quoi dans le monde ?", "il se passe quoi dans le monde ?", false), ("Sky, l'actu sur l'IA en 4", "l'actu sur l'IA en 4", false),
        ("Sky, clique pas là", "clique pas là", false), ("Sky, j'ai un problème avec Paint", "j'ai un problème avec Paint", false),
    ];

    pub(crate) const ASIDES: &[&str] = &[
        "Sky est une chaîne de télé", "Sky est trop fort", "Sky, il est vraiment rapide", "Sky il a encore ouvert Opera", "Sky a fait un beau dessin",
        "Sky marche pas bien aujourd'hui", "Sky bug encore", "Sky peut ouvrir des applis tout seul", "Sky fait n'importe quoi", "Sky va bien marcher tu verras",
        "Sky met du temps à dessiner", "Sky ouvre toujours Opera", "Sky comprend rien", "Sky et Claude c'est pareil", "Sky qui dessine c'est marrant", "Sky dans la version 13 il faisait ça",
        "Sky c'est mon assistant", "Sky c'est un truc que j'ai fait avec Claude", "Sky le truc que j'ai fait avec mon pote hier", "Sky Sports a annoncé un transfert", "Sky répond pas",
        "Et Sky il marche comme ça", "Bon Sky est lent", "Alors Sky c'est une IA", "Bah Sky, il a planté", "Du coup Sky va être plus rapide", "Ok Sky est mort",
        "Je parle de Sky", "J'ai montré Sky à mon frère", "Tu connais Sky ?", "Regarde, Sky ouvre Opera", "Avec Sky je peux tout faire", "Mon assistant Sky ouvre des pages",
        "Demande à Sky", "Le ciel, sky en anglais", "J'ai vu Skydive hier", "Skype est mort", "Le ski", "Skyrim c'est bien", "Et ce qui compte", "Hey, ça va ?", "Dis donc", "Bon, on y va",
        "J'ai un indice, Kai, j'ai un indice, remets-toi en veille", "Open my spot fire, please. No, no, sorry", "Stop", "Ouvre Opera",
    ];

    #[test]
    fn called_or_talked_about() {
        let mut wrong = Vec::new();
        for (text, want, early) in CALLS {
            let got = call(text);
            let want = if *early { Call::Sure(want.to_string()) } else { Call::Maybe(want.to_string()) };
            if got != want { wrong.push(format!("{text:?} -> {got:?}")); }
        }
        for text in ASIDES {
            let got = call(text);
            if got != Call::No { wrong.push(format!("{text:?} (on parle de lui) -> {got:?}")); }
        }
        assert!(wrong.is_empty(), "{} sur {} :\n{}", wrong.len(), CALLS.len() + ASIDES.len(), wrong.join("\n"));
    }

    #[test]
    fn a_clear_order_wakes_before_its_end() {
        for text in ["Sky, ouvre Op", "Sky ouvre Opera", "Sky mets la", "Hey Sky, tu peux", "Sky dessine un"] { assert!(early(text), "{text}"); }
    }

    /// Un réveil avant la fin ne doit jamais partir sur le début d'un aparté.
    #[test]
    fn asides_never_wake_while_they_are_spoken() {
        for text in ASIDES {
            let words: Vec<&str> = text.split(' ').collect();
            for n in 1..=words.len() {
                let part = words[..n].join(" ");
assert!(!early(&part), "{part:?}");
            }
        }
    }
}
