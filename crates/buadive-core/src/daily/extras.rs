//! Petits services faits sur place : dictée, textes à soi, historique copié, texte à l'écran, aller à un moment, notifications.
use super::pattern::Pattern;
use super::parse::Phrase;
use crate::french::fold;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::LazyLock;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Extra {
    /// Copier le texte visible de la fenêtre devant. Vrai : le texte est dans une image.
    CopyScreen(bool),
    Dictate(bool),
    /// Une phrase dictée, mise au propre.
    Dictated(String),
    /// « Efface la dernière phrase. »
    Unsay,
    /// Enregistrer un texte sous un nom. `None` : ce qui vient d'être copié.
    Keep { name: String, text: Option<String> },
    Put(String),
    Drop(String),
    Mine,
    /// Historique : le montrer, recopier et coller l'un d'eux (1 = le plus récent), l'effacer, l'éteindre.
    Copied, PasteCopied(usize), ForgetCopied, KeepCopied(bool),
    /// Aller à un moment d'une vidéo ou d'une musique.
    Seek(Seek),
    Notices, ReadNotices(bool),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seek { By(i32), To(u32) }
use Extra::*;

static DICTATING: AtomicBool = AtomicBool::new(false);
pub fn dictating() -> bool { DICTATING.load(Ordering::Relaxed) }
pub fn set_dictating(on: bool) { DICTATING.store(on, Ordering::Relaxed); }

static P: LazyLock<Vec<(Pattern, Extra)>> = LazyLock::new(|| {
    let mut v = Vec::new();
    let mut add = |e: Extra, l: &[&'static str]| for p in l { v.push((Pattern::new(p), e.clone())); };
    add(CopyScreen(false), &["(copie|recupere|prends) [moi] [tout] (le texte|le texte affiche|ce qui est ecrit|tout le texte) (a l ecran|de l ecran|de la fenetre|de cette fenetre|de cette page|sur l ecran|la|dans cette fenetre)", "(copy|grab|get) [all] [the] text (on|from|off) (the screen|my screen|this window|the window|this page|screen)"]);
    add(CopyScreen(true), &["(copie|recupere|prends|lis et copie) [moi] (le texte|ce qui est ecrit) (de l image|dans l image|de cette image|sur l image|sur cette image|de la photo|de la video|dans la video)", "(copy|grab|get) [the] text (from|in|off|on) (the image|this image|the picture|this picture|the photo|the video)"]);
    add(Dictate(true), &["(mode dictee|la dictee|dictee)", "(lance|active|demarre|commence|passe en|mets) [le|la] (mode dictee|dictee)", "(ecris|tape|note) [tout] (ce que je dis|ce que je vais dire|ce que je te dicte|sous ma dictee)", "je (vais te dicter|te dicte) [un texte|quelque chose|un message|un truc]", "(start|begin|turn on) [the] (dictation|dictating|dictation mode)", "(type|write) [down] what i say", "take dictation", "dictation [mode]"]);
    add(Mine, &["(montre|liste|affiche|c est quoi) [moi] (mes textes|mes textes enregistres|mes raccourcis de texte)", "(show|list) [me] my (texts|snippets|saved texts)"]);
    add(Copied, &["(montre|affiche|c est quoi|liste) [moi] (ce que j ai copie|l historique du presse papier|l historique du presse papiers|mes copies|l historique copie|mon presse papier)", "(qu est ce que|c est quoi ce que) j ai copie [avant|tout a l heure|recemment]", "(show|what s in) [me] (my clipboard|my clipboard history|the clipboard history|what i copied)", "what did i copy [before|earlier]"]);
    add(PasteCopied(2), &["(colle|recolle|remets|mets) [moi] (ce que j avais copie avant|la copie d avant|l avant dernier|l avant derniere copie|le texte copie avant|celui d avant)", "paste (the previous one|what i copied before|the one before|the previous copy|the second to last)"]);
    add(ForgetCopied, &["(efface|vide|oublie|supprime) (l historique du presse papier|l historique du presse papiers|mes copies|ce que j ai copie|l historique copie)", "(clear|erase|forget|delete) (my clipboard history|the clipboard history|what i copied|my copies)"]);
    add(KeepCopied(false), &["(arrete de retenir|ne retiens plus|retiens plus) (ce que je copie|mes copies)", "(desactive|coupe|eteins) (l historique du presse papier|l historique du presse papiers|l historique copie)", "(stop remembering|don t remember) what i copy", "(turn off|disable) [the|my] clipboard history"]);
    add(KeepCopied(true), &["(retiens|garde) (ce que je copie|mes copies)", "(active|allume|remets) (l historique du presse papier|l historique du presse papiers|l historique copie)", "remember what i copy", "(turn on|enable) [the|my] clipboard history"]);
    add(Notices, &["(resume|resumes|lis|montre|liste) [moi] (mes notifications|les notifications|mes notifs|les notifs)", "(j ai recu quoi|j ai quoi) comme (notifications|notifs)", "(j ai rate quoi|j ai loupe quoi)", "(summarize|read|show|list) [me] my notifications", "what did i miss"]);
    add(ReadNotices(true), &["(active|allume) (le resume des notifications|la lecture des notifications|le resume des notifs)", "(tu peux|tu as le droit de) lire mes (notifications|notifs)", "(turn on|enable) [the] (notification summary|notification summaries)", "you can read my notifications"]);
    add(ReadNotices(false), &["(desactive|coupe|eteins|arrete) (le resume des notifications|la lecture des notifications|le resume des notifs)", "(ne lis plus|arrete de lire) mes (notifications|notifs)", "(turn off|disable) [the] (notification summary|notification summaries)", "stop reading my notifications"]);
    v
});

pub fn hear(raw: &str) -> Option<Extra> {
    if dictating() { return Some(during(raw)); }
    if raw.chars().count() > 4_000 { return None; }
    if let Some(e) = own(raw) { return Some(e); }
    if raw.chars().count() > 140 { return None; }
    let whole = Phrase::new(raw);
    let mut p = Phrase::new(raw);
    p.trim();
    if let Some((_, e)) = P.iter().find(|(pat, _)| pat.is(&whole.words())).or_else(|| P.iter().find(|(pat, _)| pat.is(&p.words()))) { return Some(e.clone()); }
    let w = p.words();
    // « Colle le troisième que j'ai copié »
    if let ["colle" | "recolle" | "paste", "le" | "la" | "the", n, rest @ ..] = &w[..] && let Some(n) = rank(n) && (rest.is_empty() && n > 1 || matches!(rest.join(" ").as_str(), "que j ai copie" | "copie" | "de l historique" | "one" | "i copied" | "one i copied" | "copy")) { return Some(PasteCopied(n)); }
    seek(&w).map(Seek)
}
fn rank(w: &str) -> Option<usize> { Some(match w { "premier" | "premiere" | "1er" | "first" => 1, "deuxieme" | "second" | "seconde" | "2e" => 2, "troisieme" | "3e" | "third" => 3, "quatrieme" | "4e" | "fourth" => 4, "cinquieme" | "5e" | "fifth" => 5, _ => return None }) }

// ----- Dictée -----

fn during(raw: &str) -> Extra {
    let l = Phrase::new(raw).words().join(" ");
    const END: &[&str] = &["fin de dictee", "fin de la dictee", "fin dictee", "arrete la dictee", "stop dictee", "stop la dictee", "c est fini la dictee", "termine la dictee", "quitte la dictee", "coupe la dictee", "arrete d ecrire", "end dictation", "stop dictation", "stop dictating", "stop typing", "dictation off", "stop", "arrete", "arrete toi", "stop sky"];
    if END.contains(&l.as_str()) { return Dictate(false); }
    if ["efface la derniere phrase", "enleve la derniere phrase", "efface ca", "non efface", "annule la derniere phrase", "delete that", "scratch that", "delete the last sentence"].contains(&l.as_str()) { return Unsay; }
    Dictated(clean(raw))
}

/// La parole mise au propre : hésitations et mots répétés enlevés, ponctuation dite remplacée. Aucun mot changé.
pub fn clean(raw: &str) -> String {
    const NOISE: &[&str] = &["euh", "heu", "euhh", "hum", "hmm", "mmh", "uh", "um", "erm", "uhm"];
    // Seulement les expressions qui ne veulent rien dire d'autre. « Point » seul peut être un mot : il compte en fin de phrase.
    const SAID: &[(&str, &str)] = &[("point d interrogation", "?"), ("point d exclamation", "!"), ("point virgule", ";"), ("deux points", ":"), ("points de suspension", "..."), ("a la ligne", "\n"), ("nouvelle ligne", "\n"), ("retour a la ligne", "\n"), ("nouveau paragraphe", "\n\n"), ("ouvre les guillemets", "«"), ("ferme les guillemets", "»"), ("ouvre la parenthese", "("), ("ferme la parenthese", ")"), ("virgule", ","),
        ("question mark", "?"), ("exclamation mark", "!"), ("exclamation point", "!"), ("semicolon", ";"), ("new line", "\n"), ("new paragraph", "\n\n"), ("open parenthesis", "("), ("close parenthesis", ")"), ("comma", ","), ("full stop", ".")];
    let raw = raw.replace("à la ligne", " à la ligne ");
    // Les mots tels quels, et leur forme pliée pour comparer.
    let words: Vec<(&str, String)> = raw.split_whitespace().map(|w| (w, fold(w).replace(['’', '\'', '-'], " ").trim_matches(|c: char| !c.is_alphanumeric()).to_string())).collect();
    let mut out = String::new();
    let mut last = String::new();
    let mut i = 0;
    'words: while i < words.len() {
        if NOISE.contains(&words[i].1.as_str()) { i += 1; continue; }
        for (said, mark) in SAID {
            let n = (1..=3.min(words.len() - i)).find(|n| words[i..i + n].iter().map(|w| w.1.as_str()).collect::<Vec<_>>().join(" ") == *said);
            if let Some(n) = n { mark_on(&mut out, mark); last.clear(); i += n; continue 'words; }
        }
        // « Point » à la toute fin, ou avant un mot qui commence une phrase.
        if matches!(words[i].1.as_str(), "point" | "period") && !out.is_empty() && (i + 1 == words.len() || words[i + 1].0.chars().next().is_some_and(char::is_uppercase) && !matches!(last.as_str(), "le" | "un" | "ce" | "mon" | "ton" | "du" | "au" | "the" | "a" | "this")) { mark_on(&mut out, "."); last.clear(); i += 1; continue; }
        // « Je je veux » : le mot buté. « Nous nous » et « vous vous » sont corrects.
        if words[i].1 == last && !last.is_empty() && !matches!(last.as_str(), "nous" | "vous" | "tres" | "non" | "oui" | "bien" | "very" | "no" | "had" | "that") && !last.chars().all(|c| c.is_ascii_digit()) { i += 1; continue; }
        if !out.is_empty() && !out.ends_with(['\n', '(', ' ']) { out.push(if out.ends_with('«') { '\u{a0}' } else { ' ' }); }
        out.push_str(words[i].0);
        last = if words[i].0.ends_with([',', '.', '!', '?', ';', ':']) { String::new() } else { words[i].1.clone() };
        i += 1;
    }
    capitals(out.trim_matches([' ', ',']))
}
fn mark_on(out: &mut String, mark: &str) {
    let french = !crate::persona::english();
    if mark.starts_with('\n') { while out.ends_with([' ', ',']) { out.pop(); } out.push_str(mark); return; }
    if matches!(mark, "«" | "(") { if !out.is_empty() && !out.ends_with(['\n', ' ']) { out.push(' '); } out.push_str(mark); return; }
    // La reconnaissance a parfois déjà mis une virgule ou un point là où il dit la ponctuation.
    while out.ends_with([' ', ',', '.', ';', ':', '?', '!']) { out.pop(); }
    if french && matches!(mark, "?" | "!" | ";" | ":" | "»") { out.push('\u{a0}'); }
    out.push_str(mark);
}
fn capitals(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut start = true;
    let chars: Vec<char> = text.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if start && c.is_alphabetic() { out.extend(c.to_uppercase()); start = false; continue; }
        // « 3.5 » ou « site.fr » : pas une fin de phrase. « ... » non plus.
        if matches!(c, '.' | '!' | '?') && chars.get(i + 1).is_none_or(|n| n.is_whitespace()) && !(c == '.' && i > 0 && chars[i - 1] == '.') || c == '\n' { start = true; } else if c.is_alphanumeric() { start = false; }
        out.push(c);
    }
    out
}

// ----- Textes à soi -----

fn own(raw: &str) -> Option<Extra> {
    let (head, body) = raw.split_once(':').map_or((raw, None), |(h, b)| (h, Some(b.trim())));
    let head = head.trim().trim_end_matches(['.', '!', '?', ' ']);
    if head.chars().count() > 90 { return None; }
    let mut p = Phrase::new(head);
    p.trim();
    let n = p.words().len();
    let name = |p: &Phrase, i: usize| { let t = p.text(i, n); (i < n && n - i <= 4).then(|| t.to_lowercase()) };
    // « Retiens ce texte sous le nom signature : Cordialement, ... »
    const KEEP: &[&str] = &["retiens ce texte sous le nom", "retiens ce texte comme", "enregistre ce texte sous le nom", "enregistre ce texte comme", "garde ce texte sous le nom", "retiens mon texte", "enregistre mon texte", "nouveau texte", "save this text as", "remember this text as", "save my text"];
    const KEEP_COPY: &[&str] = &["enregistre ce que j ai copie sous le nom", "enregistre ce que j ai copie comme", "retiens ce que j ai copie sous le nom", "retiens ce que j ai copie comme", "garde ce que j ai copie sous le nom", "save what i copied as", "save my clipboard as"];
    let at = p.at(0, KEEP);
    if at > 0 && let Some(body) = body.filter(|b| !b.is_empty()) { return Some(Keep { name: name(&p, at)?, text: Some(body.to_string()) }); }
    if body.is_some() { return None; }
    let at = p.at(0, KEEP_COPY);
    if at > 0 { return Some(Keep { name: name(&p, at)?, text: None }); }
    let at = p.at(0, &["ecris mon texte", "mets mon texte", "colle mon texte", "insere mon texte", "tape mon texte", "write my text", "insert my text", "paste my text", "type my text"]);
    if at > 0 { return Some(Put(name(&p, at)?)); }
    let at = p.at(0, &["supprime mon texte", "efface mon texte", "oublie mon texte", "delete my text", "forget my text"]);
    if at > 0 { return Some(Drop(name(&p, at)?)); }
    // « Mets ma signature » : seulement un nom qui existe.
    let at = p.at(0, &["ecris ma", "ecris mon", "mets ma", "mets mon", "colle ma", "colle mon", "insere ma", "insere mon", "insert my", "paste my", "type my"]);
    if at > 0 && let Some(n) = name(&p, at) && crate::snippets::find(&n).is_some() { return Some(Put(n)); }
    None
}

// ----- Un moment de la vidéo -----

fn number(w: &str) -> Option<u32> { const N: &[&str] = &["zero", "une", "deux", "trois", "quatre", "cinq", "six", "sept", "huit", "neuf", "dix"]; const E: &[&str] = &["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"]; w.parse().ok().or_else(|| match w { "un" | "a" => Some(1), "quinze" | "fifteen" => Some(15), "vingt" | "twenty" => Some(20), "trente" | "thirty" => Some(30), "quarante" | "forty" => Some(40), "cinquante" | "fifty" => Some(50), _ => N.iter().position(|x| *x == w).or_else(|| E.iter().position(|x| *x == w)).map(|n| n as u32) }) }
/// « 3 minutes 20 », « 1 h 02 », « 3 min et 20 secondes ». La phrase entière doit être une durée.
fn span(w: &[&str]) -> Option<u32> {
    let mut w: Vec<String> = w.iter().filter(|x| !matches!(**x, "et" | "and" | "environ" | "about")).flat_map(|x| {
        let cut = x.find(|c: char| !c.is_ascii_digit()).filter(|i| *i > 0);
        match cut { Some(i) => { let (a, b) = x.split_at(i); let tail = b.find(|c: char| c.is_ascii_digit()).filter(|j| *j > 0); match tail { Some(j) => vec![a.to_string(), b[..j].to_string(), b[j..].to_string()], None => vec![a.to_string(), b.to_string()] } } None => vec![x.to_string()] }
    }).collect();
    if w.last().is_some_and(|l| l == "demie" || l == "half") { w.pop(); let t = span(&w.iter().map(String::as_str).collect::<Vec<_>>())?; return Some(t + if t < 3600 { 30 } else { 1800 }); }
    let (mut total, mut i, mut unit) = (0u32, 0, 0u32);
    while i < w.len() {
        let n = number(&w[i])?;
        let u = w.get(i + 1).and_then(|u| match u.as_str() { "h" | "heure" | "heures" | "hour" | "hours" => Some(3600), "min" | "mn" | "m" | "minute" | "minutes" => Some(60), "s" | "sec" | "seconde" | "secondes" | "second" | "seconds" | "secs" => Some(1), _ => None });
        match u { Some(u) if unit == 0 || u < unit => { total += n * u; unit = u; i += 2; } None if unit > 1 && i + 1 == w.len() && n < 60 => { total += n * unit / 60; i += 1; unit = 1; } _ => return None }
    }
    (total > 0 && total < 12 * 3600).then_some(total)
}
fn seek(w: &[&str]) -> Option<Seek> {
    let l = w.join(" ");
    let media = ["dans la video", "de la video", "sur la video", "la video", "dans la musique", "dans le film", "in the video", "of the video", "the video"];
    let mut l = l.as_str();
    for m in media { if let Some(r) = l.strip_suffix(m) { l = r.trim_end(); break; } }
    let after = |list: &[&str]| list.iter().find_map(|p| l.strip_prefix(p).filter(|r| r.starts_with(' ')).map(|r| r.trim().split(' ').collect::<Vec<_>>()));
    if matches!(l, "avance un peu" | "avance" | "skip ahead" | "skip forward" | "fast forward") && (l != "avance" || w.len() > 1) { return Some(Seek::By(10)); }
    if matches!(l, "recule un peu" | "rewind" | "rewind a bit" | "skip back") { return Some(Seek::By(-10)); }
    if let Some(d) = after(&["avance de", "avance d", "saute", "passe", "skip ahead", "skip forward", "skip", "go forward", "fast forward", "forward"]).and_then(|d| span(&d)) { return Some(Seek::By(d as i32)); }
    if let Some(d) = after(&["recule de", "recule d", "reviens en arriere de", "reviens en arriere d", "retourne en arriere de", "go back", "rewind", "skip back", "back up"]).and_then(|d| span(&d)) { return Some(Seek::By(-(d as i32))); }
    // Le mot-clé sépare « va à 3 minutes 20 » de « va à la page 3 ».
    let to = after(&["va a", "va au", "vas a", "mets toi a", "mets a", "saute a", "avance a", "reviens a", "retourne a", "place toi a", "go to", "jump to", "skip to", "seek to"])?;
    span(&to).map(Seek::To)
}

#[cfg(test)]
mod tests {
    use super::*;
    static ONE: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

    #[test]
    fn dictation_is_cleaned_without_changing_words() {
        for (t, want) in [
            ("euh bonjour virgule je je voulais euh savoir si tout va bien point d'interrogation", "Bonjour, je voulais savoir si tout va bien\u{a0}?"),
            ("Salut Paul, à la ligne on se voit quand même demain. point", "Salut Paul\nOn se voit quand même demain."),
            ("nous nous sommes trompés point Ce n'est pas grave", "Nous nous sommes trompés. Ce n'est pas grave"),
            ("le point de vue est important", "Le point de vue est important"), ("j'ai 3.5 euros sur site.fr", "J'ai 3.5 euros sur site.fr"),
            ("première idée deux points ouvre les guillemets rien ferme les guillemets", "Première idée\u{a0}: «\u{a0}rien\u{a0}»"),
        ] { assert_eq!(clean(t), want, "{t}"); }
        assert_eq!(clean("euh"), "");
    }
    #[test]
    fn everything_said_while_dictating_is_text_until_the_end() {
        let _one = ONE.lock();
        assert_eq!(hear("Mode dictée"), Some(Dictate(true)));
        assert_eq!(hear("Je vais te dicter un texte"), Some(Dictate(true)));
        set_dictating(true);
        assert_eq!(hear("ouvre Discord"), Some(Dictated("Ouvre Discord".into())));
        assert_eq!(hear("Efface la dernière phrase"), Some(Unsay));
        assert_eq!(hear("Stop"), Some(Dictate(false)));
        assert_eq!(hear("Fin de la dictée."), Some(Dictate(false)));
        set_dictating(false);
    }
    #[test]
    fn a_moment_is_understood_and_nothing_else() {
        let _one = ONE.lock();
        for (t, want) in [("Va à 3 minutes 20", Seek::To(200)), ("Va à 1h02 dans la vidéo", Seek::To(3720)), ("Avance de 30 secondes", Seek::By(30)), ("Recule de dix secondes", Seek::By(-10)), ("Recule d'une minute", Seek::By(-60)), ("Avance un peu la vidéo", Seek::By(10)), ("Go to 2 minutes and 15 seconds", Seek::To(135)), ("Skip ahead 30 seconds", Seek::By(30)), ("Go back 10 seconds", Seek::By(-10)), ("Avance de 2 minutes et demie", Seek::By(150)), ("Va à 45 s", Seek::To(45))] { assert_eq!(hear(t), Some(Extra::Seek(want)), "{t}"); }
        for t in ["Va à la page 3", "Va à Paris", "Avance", "Recule", "Go back", "Go to Gmail", "Attends 30 secondes", "Va à la ligne 20", "Passe à autre chose", "Mets 3 minutes au four", "Va au moment où il parle du prix"] { assert_eq!(hear(t), None, "{t}"); }
    }
    #[test]
    fn small_services_are_understood() {
        let _one = ONE.lock();
        for (t, want) in [("Copie le texte à l'écran", CopyScreen(false)), ("Copy the text from this image", CopyScreen(true)), ("Récupère le texte de l'image", CopyScreen(true)), ("Montre ce que j'ai copié", Copied), ("Colle ce que j'avais copié avant", PasteCopied(2)), ("Colle le troisième que j'ai copié", PasteCopied(3)), ("Clear my clipboard history", ForgetCopied), ("Ne retiens plus ce que je copie", KeepCopied(false)),
            ("Résume mes notifications", Notices), ("What did I miss?", Notices), ("Active le résumé des notifications", ReadNotices(true)), ("Retiens ce texte sous le nom signature : Cordialement, moi", Keep { name: "signature".into(), text: Some("Cordialement, moi".into()) }), ("Enregistre ce que j'ai copié comme réponse client", Keep { name: "réponse client".into(), text: None }), ("Écris mon texte signature", Put("signature".into())), ("Supprime mon texte signature", Drop("signature".into())), ("Montre mes textes", Mine)] {
            assert_eq!(hear(t), Some(want), "{t}");
        }
        for t in ["Copie le texte de la chanson", "Colle", "Colle ça ici", "Écris un texte sur les chats", "Écris mon CV", "Note ce que je dois acheter : du lait", "Copie", "Lis mes mails"] { assert_eq!(hear(t), None, "{t}"); }
    }
}
