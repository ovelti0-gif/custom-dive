//! Petits accidents de la parole : hésitations, et phrases reprises à la fin (« non, laisse tomber »).
use crate::french::fold;

/// Jamais un mot de la demande.
pub const NOISE: &[&str] = &["euh", "heu", "euhh", "heuu", "hmm", "mmh", "hum"];

/// La même phrase sans les hésitations. La ponctuation qui les suit part avec elles.
pub fn without_noise(raw: &str) -> std::borrow::Cow<'_, str> {
    let noise = |w: &str| NOISE.contains(&fold(w).trim_matches(|c: char| !c.is_alphanumeric()));
    if !raw.split_whitespace().any(noise) { return raw.into(); }
    raw.split_whitespace().filter(|w| !noise(w)).collect::<Vec<_>>().join(" ").into()
}

/// Ce que la reconnaissance entend de travers, quand le reste de la phrase ne laisse aucun doute :
/// « mais en pause » pour « mets en pause ». « Réveille-toi » au début ne demande rien de plus : il est déjà réveillé.
pub fn repaired(raw: &str) -> std::borrow::Cow<'_, str> {
    const VERB: &[&str] = &["mais", "met", "mes", "m'est", "m’est", "mai", "mets"];
    const NEXT: &[&[&str]] = &[&["en", "pause"], &["en", "veille"], &["en", "plein"], &["en", "route"], &["en", "sourdine"], &["en", "lecture"], &["pause"]];
    let words: Vec<&str> = raw.split_whitespace().collect();
    let plain = |w: &str| fold(w).trim_matches(|c: char| !c.is_alphanumeric()).to_string();
    let skip = match words.first().map(|w| plain(w)).as_deref() { Some("reveille-toi" | "reveilles-toi") if words.len() > 2 => 1, Some("reveille" | "reveilles") if words.len() > 3 && words.get(1).is_some_and(|w| plain(w) == "toi") => 2, _ => 0 };
    let mut out: Vec<String> = words[skip..].iter().map(|w| w.to_string()).collect();
    let mut changed = skip > 0;
    for i in 0..out.len() {
        let start = i == 0 || out[i - 1].ends_with([',', '.', '!', '?']) || matches!(plain(&out[i - 1]).as_str(), "et" | "puis" | "ok" | "bon" | "tu");
        if !start || !VERB.contains(&out[i].to_lowercase().as_str()) || plain(&out[i]) == "mets" { continue; }
        if NEXT.iter().any(|n| n.iter().enumerate().all(|(k, w)| out.get(i + 1 + k).is_some_and(|x| plain(x) == *w))) {
            out[i] = if out[i].starts_with(char::is_uppercase) || (i == 0 && raw.starts_with(char::is_uppercase)) { "Mets".into() } else { "mets".into() };
            changed = true;
        }
    }
    if changed { out.join(" ").into() } else { raw.into() }
}
#[test]
fn clear_mishearings_are_repaired_and_nothing_else() {
    assert_eq!(repaired("réveille-toi mais en pause Spotify"), "mets en pause Spotify");
    assert_eq!(repaired("Mais en pause la vidéo."), "Mets en pause la vidéo.");
    assert_eq!(repaired("Ouvre Discord et met en pause la musique"), "Ouvre Discord et mets en pause la musique");
    for t in ["Mais en fait non", "J'aime bien, mais la pause est longue", "Mets en pause", "Il est mais en pause", "Réveille-toi", "Mes photos en pause"] { assert_eq!(repaired(t), t); }
}

/// « Open my spot fire, please. No, no, sorry. » : tout est repris, il n'y a rien à faire.
/// Une correction (« non, plutôt Chrome ») n'est pas une reprise, la suite compte.
pub fn taken_back(raw: &str) -> bool {
    /// Assez clair tout seul.
    const CLEAR: &[&str] = &[
        "laisse tomber", "non laisse tomber", "non laisse", "non oublie", "oublie ca", "non oublie ca", "non rien", "non annule", "finalement non", "en fait non", "ah non pardon", "non pardon", "non desole",
        "non desolee", "non c est bon", "non non c est bon", "non c est bon laisse", "non laisse c est bon", "non non laisse tomber", "non non laisse", "non non rien", "no sorry", "no no sorry", "never mind", "no never mind", "no forget it", "non non pardon",
        "non non", "no no", "ah non laisse tomber", "bon laisse tomber", "bah laisse tomber", "non en fait laisse tomber", "en fait laisse tomber", "en fait rien", "non en fait rien",
    ];
    /// Ne compte qu'avec un autre.
    const WEAK: &[&str] = &["non", "no", "nan", "sorry", "pardon", "desole", "desolee", "rien", "ah non", "oh no", "annule", "oublie", "merci", "s il te plait", "stp"];
    if raw.trim_end().ends_with('?') { return false; }
    let folded = fold(raw);
    let parts: Vec<String> = folded.split([',', '.', '!', ';', '…'])
        .map(|p| p.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "))
        .filter(|p| !p.is_empty()).collect();
    let tail = parts.iter().rev().take_while(|p| CLEAR.contains(&p.as_str()) || WEAK.contains(&p.as_str())).count();
    // Rien avant : c'est une réponse, pas une reprise.
    if tail == 0 || tail == parts.len() { return false; }
    let tail = &parts[parts.len() - tail..];
    // Un « non » au moins : « c'est tout, merci, pardon » n'annule rien.
    let clear = tail.iter().any(|p| CLEAR.contains(&p.as_str()));
    let refusals = tail.iter().filter(|p| matches!(p.as_str(), "non" | "no" | "nan" | "ah non" | "oh no")).count();
    let others = tail.iter().filter(|p| matches!(p.as_str(), "sorry" | "pardon" | "desole" | "desolee" | "rien" | "annule" | "oublie")).count();
    // Le texte dicté peut finir ainsi : « écris à Paul, laisse tomber ».
    let dictates = ["ecris", "ecrire", "reponds", "repondre", "dis", "envoie", "envoyer", "tape", "note", "write", "type", "say", "reply", "tell", "send", "traduis", "message", "commente"]
        .iter().any(|v| parts[0].split(' ').any(|w| w == *v));
    if dictates { refusals >= 2 && others >= 1 } else { clear || refusals >= 2 || (refusals >= 1 && others >= 1) }
}

/// Une phrase qui parle d'un secret ne s'enregistre jamais.
pub fn sensitive(raw: &str) -> bool {
    let f = fold(raw).replace('-', " ");
    ["mot de passe", "mdp", "code secret", "code pin", "password", "code de verification", "code de confirmation", "carte bancaire", "carte bleue", "cryptogramme", "iban", "cle api", "api key"].iter().any(|s| f.contains(s))
        || f.chars().filter(char::is_ascii_digit).count() >= 6
}

#[test]
fn a_sentence_taken_back_does_nothing() {
    for t in ["Open my spot fire, please. No, no, sorry.", "Ouvre Opera, non laisse tomber.", "Mets la musique... non, non, pardon.", "Ferme Discord. En fait non.", "Cherche un film, non rien.",
        "Lance Spotify, non, pardon", "Ouvre YouTube. Non non c'est bon.", "Écris bonjour, non, non, pardon."] { assert!(taken_back(t), "{t}"); }
    for t in ["Non", "Non, non.", "Laisse tomber", "Ouvre Opera, non plutôt Chrome", "Ouvre Opera, non, Chrome.", "C'est bien, non ?", "Ouvre Opera, merci.", "Écris à Paul : laisse tomber.",
        "Réponds-lui, non laisse tomber", "Ferme Opera", "Dis-lui non, désolé.", "Ouvre Opera, non.", "Pardon, ouvre Opera."] { assert!(!taken_back(t), "{t}"); }
}

#[test]
fn hesitations_are_not_words() {
    assert_eq!(without_noise("Euh, ouvre, euh, la calculatrice heu."), "ouvre, la calculatrice");
    assert_eq!(without_noise("Ouvre Opera"), "Ouvre Opera");
}
