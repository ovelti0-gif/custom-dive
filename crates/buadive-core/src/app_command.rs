//! Spoken or typed commands that control BUA Dive itself, in English, Indonesian, Romanian and French.
//!
//! Only an utterance made up entirely of known commands and polite filler matches, so "stop
//! listening to music" and "hide the notch and open YouTube" still go to the model.
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppCommand {
    StopListening,
    HideOutput,
    StopSpeaking,
    HideNotch,
    ShowNotch,
    /// « Mets-toi en bas à droite. »
    PlaceNotch(crate::place::Corner),
    OpenWindow,
    /// « Pour les trucs simples utilise Sonnet, pour réfléchir utilise Opus. »
    Models(crate::gears::AutoOrder),
}
use AppCommand::*;

impl AppCommand {
    /// Name used by the model's `app_control` tool.
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "stop_listening" => Some(StopListening),
            "hide_notch" => Some(HideNotch),
            "show_notch" => Some(ShowNotch),
            "open_window" => Some(OpenWindow),
            _ => None,
        }
    }
}

static PHRASES: LazyLock<Vec<(String, AppCommand)>> = LazyLock::new(|| {
    let mut out = Vec::new();
    let mut out_fr: Vec<(&str, AppCommand)> = Vec::new();
    let mut add = |command, verbs: &[&str], objects: &[&str], after: &str| {
        for verb in verbs {
            for object in objects {
                out.push((format!("{verb} {object}{after}").trim_end().to_string(), command));
            }
        }
    };

    // "my mic" is left out because it usually means the one in a call.
    let mic = ["mic", "the mic", "your mic", "microphone", "the microphone", "your microphone"];
    let hush = ["stop", "quit", "pause", "no more", "dont", "do not"];
    add(StopListening, &hush[..4], &["listening", "listening to me"], "");
    add(StopListening, &hush[4..], &["listen", "listen to me"], "");
    add(StopListening, &["mute", "turn off", "switch off", "disable"], &mic, "");
    add(StopListening, &["turn", "switch"], &mic, " off");
    add(StopListening, &["mute"], &["yourself"], "");
    add(StopListening, &["turn off", "stop", "exit"], &["voice mode"], "");
    add(StopListening,
        &["berhenti", "stop", "jangan"],
        &["mendengarkan", "mendengar", "dengarkan", "dengerin", "dengar",
          "mendengarkan saya", "mendengarkan aku", "dengarkan saya", "dengarkan aku", "dengerin aku"], "");
    add(StopListening, &["matikan", "matiin", "nonaktifkan"],
        &["mic", "mik", "mikrofon", "microphone", "micnya", "miknya", "mikrofonnya", "mic nya", "mode suara"], "");

    // Spellings the speech models really produce for "notch".
    let notch: Vec<String> = ["notch", "noch", "nutch", "knotch"].iter()
        .flat_map(|n| ["", "the ", "your ", "this ", "that "].map(|the| format!("{the}{n}"))).collect();
    let notch: Vec<&str> = notch.iter().map(String::as_str).collect();
    add(HideNotch, &["hide", "close", "dismiss", "remove", "get rid of", "put away", "turn off"], &notch, "");
    add(HideNotch, &["put", "take"], &notch, " away");
    add(HideNotch, &["turn"], &notch, " off");
    add(HideNotch, &["hide"], &["yourself"], "");
    add(ShowNotch, &["show", "show me", "unhide", "bring back", "restore", "display", "open", "turn on"], &notch, "");
    add(ShowNotch, &["bring"], &notch, " back");
    add(ShowNotch, &["turn"], &notch, " on");

    // Qwen3-ASR writes "note" or "not" for an Indonesian "notch". "Tutup note" and "buka note"
    // are real requests, so those verbs need the exact word.
    let suffixed = |names: &[&str]| -> Vec<String> {
        names.iter().flat_map(|n| ["", "nya", " nya", " ini", " itu"].map(|s| format!("{n}{s}"))).collect()
    };
    let exact = suffixed(&["notch", "noch", "noc"]);
    let heard = suffixed(&["notch", "noch", "noc", "note", "not"]);
    let exact: Vec<&str> = exact.iter().map(String::as_str).collect();
    let heard: Vec<&str> = heard.iter().map(String::as_str).collect();
    add(HideNotch, &["sembunyikan", "sembunyiin", "umpetin", "hilangkan", "hilangin"], &heard, "");
    add(HideNotch, &["tutup", "matikan", "matiin"], &exact, "");
    add(ShowNotch, &["tampilkan", "tampilin", "munculkan", "munculin", "perlihatkan"], &heard, "");
    add(ShowNotch, &["buka"], &exact, "");

    add(OpenWindow, &["open", "show", "show me"],
        &["custom dive", "customdive", "bua dive", "buadive", "your window", "your settings", "the app window", "bua dive settings", "custom dive settings"], "");
    add(OpenWindow, &["buka", "tampilkan"],
        &["custom dive", "bua dive", "buadive", "aplikasi bua dive", "jendela bua dive", "jendela aplikasi", "pengaturan bua dive"], "");

    // Romanian, without diacritics. "notch-ul" arrives here as "notch ul".
    let notch_ro: Vec<String> = ["notch", "noch", "nutch"].iter()
        .flat_map(|n| ["", "ul", " ul", " ul asta"].map(|s| format!("{n}{s}"))).collect();
    let notch_ro: Vec<&str> = notch_ro.iter().map(String::as_str).collect();
    add(StopListening, &["nu mai", "nu ma mai"], &["asculta"], "");
    add(StopListening, &["opreste", "opreste te din"], &["ascultarea", "ascultat"], "");
    add(StopListening, &["opreste", "inchide", "dezactiveaza"], &["microfonul", "microfon", "modul vocal"], "");
    add(HideNotch, &["ascunde", "inchide"], &notch_ro, "");
    add(ShowNotch, &["arata", "arata mi", "afiseaza"], &notch_ro, "");
    add(OpenWindow, &["deschide", "arata"],
        &["custom dive", "bua dive", "buadive", "aplicatia bua dive", "fereastra bua dive", "setarile bua dive"], "");
    // « Cache-toi », « mets-toi en bas à droite ».
    for hide in ["cache toi", "te cacher", "cache toi un peu", "enleve toi", "enleve toi de la", "enleve toi de lecran", "disparais", "disparait", "disparais de lecran", "va te cacher", "fais toi oublier", "degage de lecran", "pousse toi", "go away", "disappear", "get out of the way", "go hide", "get off my screen"] { add(HideNotch, &[hide], &[""], ""); }
    for show in ["montre toi", "remontre toi", "te montrer", "reapparais", "reapparait", "refais surface", "affiche toi", "show yourself", "come back", "reappear"] { add(ShowNotch, &[show], &[""], ""); }
    for (place, corner) in crate::place::PLACES { add(PlaceNotch(*corner), crate::place::VERBS, &[place], ""); }
    // French, without accents or apostrophes: "arrête d'écouter" arrives here as "arrete decouter".
    // "Coupe le micro" often means the one in a call, so that verb needs "ton".
    let notch_fr: Vec<String> = ["notch", "noch", "encoche"].iter()
        .flat_map(|n| ["", "le ", "la ", "l", "ton ", "cette "].map(|the| format!("{the}{n}"))).collect();
    let notch_fr: Vec<&str> = notch_fr.iter().map(String::as_str).collect();
    add(StopListening, &["arrete", "arreter", "arretes", "arretez"], &["decouter", "de mecouter", "lecoute"], "");
    add(StopListening, &["necoute", "ne mecoute"], &["plus", "pas"], "");
    add(StopListening, &["coupe", "couper", "coupes", "desactive", "desactiver", "eteins", "eteindre", "ferme"],
        &["ton micro", "ton microphone"], "");
    add(StopListening, &["desactive", "desactiver", "eteins", "eteindre"], &["le micro", "le microphone", "le mode vocal"], "");
    // « Tu peux t'arrêter là » : l'utilisateur a fini, le micro se ferme et l'encoche redevient un rond.
    for phrase in [
        "tarreter la", "tu peux tarreter", "tu peux tarreter la", "arrete toi la", "on sarrete la", "on peut sarreter la", "stop la",
        "repose toi", "te reposer", "tu peux te reposer", "va dormir", "dors", "mets toi en veille", "te mettre en veille", "mets en veille", "mettre en veille", "mettez en veille", "mettons en veille", "en veille", "passe en veille", "remets toi en veille", "toi en veille", "veille",
        // Ce que la reconnaissance entend pour « en veille ».
        "mets toi envahi", "te mettre envahi", "mettre envahi", "mets envahi", "mettons envahi", "mets toi en vieille", "mets toi en vielle", "mets toi en ville", "mets toi en vrille", "te mettre en vieille", "te mettre en vielle", "mettre en vieille", "mettre en vielle", "mets toi en petit",
        "remets toi en petit", "te remettre en petit", "remets toi en rond", "au revoir", "a plus", "a plus tard", "bonne nuit", "a tout a lheure",
        "go to sleep", "thats all", "that is all", "thats all for now", "that will be all", "thatll be all", "bye", "bye bye", "goodbye", "good night", "see you later", "im done with you", "i dont need you anymore", "ignore me", "im not talking to you", "i wasnt talking to you", "you can rest", "take a break",
        "cest tout", "ce sera tout", "cest tout pour linstant", "cest tout pour le moment", "jai plus besoin de toi", "je nai plus besoin de toi",
        "jai plus besoin", "cest fini pour linstant", "ferme ton micro", "coupe toi",
        "mute moi", "me mute", "me muter", "mets moi en mute", "me mettre en mute", "mute mon micro", "coupe mon micro", "couper mon micro", "mute toi", "te mute",
        "mets toi en pause", "te mettre en pause", "ignore moi", "necoute pas ce que je dis", "je te parle pas", "je ne te parle pas", "je parle pas a toi",
        "cest pas a toi que je parle", "je parle a quelquun dautre",
    ] { out_fr.push((phrase, StopListening)); }
    add(HideNotch, &["cache", "cacher", "masque", "masquer", "enleve", "enlever", "ferme", "fermer"], &notch_fr, "");
    add(ShowNotch, &["montre", "montrer", "affiche", "afficher", "remets", "remettre"], &notch_fr, "");
    add(OpenWindow, &["ouvre", "ouvrir", "montre", "affiche", "afficher"],
        &["custom dive", "customdive", "bua dive", "buadive", "ta fenetre", "tes parametres", "tes reglages", "la fenetre de bua dive", "la fenetre de custom dive"], "");
    add(HideOutput, &["hide", "dismiss", "close"], &[
        "output", "the output", "the notch output", "notch output", "the reply", "reply", "the answer",
    ], "");
    out.extend(out_fr.into_iter().map(|(p, c)| (p.to_string(), c)));
    for phrase in ["done reading", "im done reading", "finished reading"] {
        out.push((phrase.into(), HideOutput));
    }
    for phrase in ["shush", "quiet", "be quiet", "stop speaking", "stop reading aloud"] {
        out.push((phrase.into(), StopSpeaking));
    }
    out
});

const LEADING: &[&str] = &[
    "hey", "ok", "okay", "oh", "alright", "so", "now", "please", "just", "also", "and", "then",
    "can you", "could you", "would you", "will you", "you can", "you could", "go ahead and",
    "i want you to", "i need you to", "id like you to", "i would like you to", "i want the app to",
    "ask the app to", "tell the app to", "have the app", "make the app", "buadive", "bua dive", "custom dive",
    "oke", "eh", "tolong", "ayo", "coba", "dan", "lalu", "terus", "kemudian", "sekalian", "sekarang",
    "bisa", "bisakah", "kamu", "bisa kamu", "bisakah kamu", "kamu bisa", "saya mau kamu", "aku mau kamu",
    "minta aplikasinya", "suruh aplikasinya", "minta aplikasi", "suruh aplikasi",
    "te rog", "va rog", "poti sa", "hai", "si", "apoi", "acum",
    "tu peux", "peux tu", "est ce que tu peux", "sil te plait", "stp", "svp", "et", "puis", "ensuite", "maintenant", "bon", "alors",
    "faut", "il faut", "essaie de", "merci", "cest bon", "super", "parfait", "nickel", "ouais", "oui", "bah", "sky", "vas y", "voila", "allez", "merci beaucoup",
];
const TRAILING: &[&str] = &[
    "please", "now", "right now", "for now", "for me", "for a while", "for a bit", "anymore",
    "any more", "again", "too", "as well", "thanks", "thank you", "ok", "okay", "oke",
    "dong", "deh", "ya", "dulu", "sekarang", "lagi", "sebentar", "saja", "aja", "juga", "tolong",
    "makasih", "terima kasih",
    "te rog", "va rog", "acum", "un pic", "putin", "din nou", "mersi", "multumesc",
    "sil te plait", "sil vous plait", "stp", "svp", "maintenant", "un peu", "pour linstant", "encore", "merci", "sky", "frere", "frerot", "merci beaucoup", "la", "cest bon",
];

struct Scan {
    commands: Vec<AppCommand>,
    /// Whatever is left once the known words are used up.
    rest: String,
    /// Ends in "and" or similar, so more is probably coming.
    dangling: bool,
}

/// L'encoche est cachée : « reviens » ou son nom seul la rappelle. Le reste du temps, « reviens » peut parler d'une page.
static HIDDEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn set_hidden(on: bool) { HIDDEN.store(on, std::sync::atomic::Ordering::Relaxed); }
pub fn is_hidden() -> bool { HIDDEN.load(std::sync::atomic::Ordering::Relaxed) }
fn called_back(raw: &str) -> bool {
    let text = crate::french::fold(raw);
    let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty() && !matches!(*w, "hey" | "ok" | "allez" | "stp" | "s" | "il" | "te" | "plait" | "please" | "now" | "maintenant" | "tu" | "peux")).collect();
    !words.is_empty() && words.len() <= 3 && words.iter().all(|w| matches!(*w, "reviens" | "revient" | "revenir" | "sky" | "skai" | "back" | "come" | "t" | "es" | "ou")) && (words.iter().any(|w| matches!(*w, "sky" | "skai")) || words.iter().any(|w| matches!(*w, "reviens" | "revient" | "revenir" | "come")))
}

/// Longest entry that `text` starts with, up to a word boundary.
fn longest<'a>(text: &str, entries: impl Iterator<Item = &'a str>) -> Option<usize> {
    entries
        .filter(|e| text.strip_prefix(*e).is_some_and(|rest| rest.is_empty() || rest.starts_with(' ')))
        .map(str::len)
        .max()
}

fn scan(raw: &str) -> Scan {
    let text = crate::french::fold(&crate::romanian::fold(raw)).replace(['\'', '’'], "");
    let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let mut rest = words.join(" ");
    let mut commands = Vec::new();
    let mut after_command = false;
    let mut dangling = false;
    loop {
        // On its own this can be a real note. After another app command it is a misheard notch.
        if after_command && longest(&rest, ["hide the note"].into_iter()).is_some() {
            rest = rest.replacen("note", "notch", 1);
        }
        let phrase = longest(&rest, PHRASES.iter().map(|(p, _)| p.as_str()));
        let used = if let Some(len) = phrase {
            commands.extend(PHRASES.iter().find(|(p, _)| p == &rest[..len]).map(|(_, c)| *c));
            dangling = false;
            len
        } else {
            let trailing = if after_command { TRAILING } else { &[] };
            match longest(&rest, trailing.iter().chain(LEADING).copied()) {
                Some(len) => {
                    dangling = !trailing.contains(&&rest[..len]);
                    len
                }
                None => return Scan { commands, rest, dangling },
            }
        };
        after_command |= phrase.is_some();
        rest = rest[used..].trim_start().to_string();
    }
}

/// « Ok, arrête-toi Sky », « c'est bon, plus besoin d'écouter » : on le congédie, quelle que soit la
/// tournure. Une phrase courte, une idée d'arrêt qui le vise lui, et aucun autre objet.
fn farewell(raw: &str) -> bool {
    const IDEAS: &[&str] = &[
        "toi en pause", "te mettre en pause", "te mets en pause", "toi en veille", "te mettre en veille", "te mets en veille", "toi en petit", "te mettre en petit",
        "arrete toi", "tarreter", "tarretes", "tarrete", "te reposer", "repose toi", "tais toi", "te taire", "toi en mute", "mute moi", "me mute", "te mute", "mute toi",
        "pas mecouter", "plus mecouter", "pas ecouter", "plus ecouter", "necoute plus", "ecoute plus", "necoute pas", "ecoute pas", "mecoute pas", "mecoute plus", "arrete decouter", "arrete de mecouter",
        "cest tout pour", "ca sera tout", "ce sera tout", "plus besoin de toi", "laisse moi tranquille", "va dormir",
    ];
    const OTHER: &[&str] = &[
        "video", "musique", "son", "morceau", "chanson", "youtube", "spotify", "discord", "opera", "chrome", "paint", "page", "onglet", "fenetre", "film", "jeu", "partie", "map",
        "dis", "ecris", "envoie", "reponds", "message", "cherche", "ouvre", "ferme", "mets le", "mets la", "lance", "joue", "dessine", "quand", "apres", "si", "pourquoi", "dessiner", "ecrire", "cliquer", "taper",
        "pas de", "ne tarrete", "tarrete pas", "tarretes pas", "tarreter a", "tarreter de", "tarreter sur",
    ];
    let text = crate::french::fold(&raw.to_lowercase()).replace(['\'', '’'], "");
    let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    if words.is_empty() || words.len() > 14 { return false; }
    let text = format!(" {} ", words.join(" "));
    let has = |list: &[&str]| list.iter().any(|w| text.contains(&format!(" {w} ")));
    let object = text.replace(" ce que je dis ", " ");
    has(IDEAS) && !OTHER.iter().any(|w| object.contains(&format!(" {w} ")))
}

/// The app commands in a complete utterance, in order, or `None` if it asks for anything else.
pub fn parse(raw: &str) -> Option<Vec<AppCommand>> {
    if let Some(order) = crate::gears::parse(raw) { return Some(vec![Models(order)]); }
    if HIDDEN.load(std::sync::atomic::Ordering::Relaxed) && called_back(raw) { return Some(vec![ShowNotch]); }
    if farewell(raw) { return Some(vec![StopListening]); }
    let scan = scan(raw);
    (scan.rest.is_empty() && !scan.dangling && !scan.commands.is_empty()).then_some(scan.commands)
}

/// Whether unfinished speech could still turn out to be only app commands. Until that is settled
/// it must not start a task, and "stop listening" must not act before "... to music" is heard.
pub fn may_become(raw: &str) -> bool {
    if crate::gears::may_become(raw) { return true; }
    let scan = scan(raw);
    if scan.rest.is_empty() {
        return raw.chars().any(char::is_alphanumeric);
    }
    let trailing = if scan.commands.is_empty() { &[] } else { TRAILING };
    PHRASES.iter().map(|(p, _)| p.as_str())
        .chain(LEADING.iter().chain(trailing).copied())
        .any(|entry| entry.starts_with(&scan.rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_variations_map_to_app_commands() {
        for (text, want) in [
            ("Hide the output, please.", vec![HideOutput]),
            ("Done reading.", vec![HideOutput]),
            ("Quiet!", vec![StopSpeaking]),
            ("Shush and hide the reply.", vec![StopSpeaking, HideOutput]),
            ("Stop listening.", vec![StopListening]),
            ("You can stop listening now.", vec![StopListening]),
            ("Don't listen any more.", vec![StopListening]),
            ("Turn the mic off, please", vec![StopListening]),
            ("Mute yourself", vec![StopListening]),
            ("Hide the notch.", vec![HideNotch]),
            ("Can you please hide the notch for now?", vec![HideNotch]),
            ("Please get rid of the notch.", vec![HideNotch]),
            ("Unhide the nutch.", vec![ShowNotch]),
            ("Bring the notch back", vec![ShowNotch]),
            ("Show the notch again.", vec![ShowNotch]),
            ("Open BUA Dive.", vec![OpenWindow]),
            ("Could you ask the app to stop listening and hide the notch?", vec![StopListening, HideNotch]),
            ("Stop listening and hide the note.", vec![StopListening, HideNotch]),
            ("Hide the notch, then stop listening", vec![HideNotch, StopListening]),
            ("Berhenti mendengarkan.", vec![StopListening]),
            ("Bisa tolong berhenti mendengarkan sekarang.", vec![StopListening]),
            ("Jangan dengarkan lagi.", vec![StopListening]),
            ("Matiin mic dulu ya", vec![StopListening]),
            ("Tolong sembunyikan notchnya ya", vec![HideNotch]),
            ("tolong sembunyikan note dulu", vec![HideNotch]),
            ("Berhenti dengerin dan sembunyikan note", vec![StopListening, HideNotch]),
            ("Munculkan notnya lagi.", vec![ShowNotch]),
            ("Buka jendela aplikasi.", vec![OpenWindow]),
            ("Nu mai asculta.", vec![StopListening]),
            ("Te rog oprește microfonul", vec![StopListening]),
            ("Ascunde notch-ul, te rog.", vec![HideNotch]),
            ("Nu mai asculta și ascunde notch-ul", vec![StopListening, HideNotch]),
            ("Arată notch-ul din nou", vec![ShowNotch]),
            ("Deschide BUA Dive", vec![OpenWindow]),
            ("Arrête d'écouter.", vec![StopListening]),
            ("Arrête de m’écouter, s'il te plaît", vec![StopListening]),
            ("N'écoute plus", vec![StopListening]),
            ("Tu peux couper ton micro ?", vec![StopListening]),
            ("Cache le notch", vec![HideNotch]),
            ("Affiche l'encoche", vec![ShowNotch]),
            ("Cache-toi", vec![HideNotch]),
            ("Sky, enlève-toi", vec![HideNotch]),
            ("Disparais s'il te plaît", vec![HideNotch]),
            ("Montre-toi", vec![ShowNotch]),
            ("Mets-toi en bas à droite", vec![PlaceNotch(crate::place::Corner::BottomRight)]),
            ("Tu peux te mettre en haut à gauche ?", vec![PlaceNotch(crate::place::Corner::TopLeft)]),
            ("Remets-toi à ta place", vec![PlaceNotch(crate::place::Corner::Top)]),
            ("Move yourself to the bottom left please", vec![PlaceNotch(crate::place::Corner::BottomLeft)]),
            ("Ouvre tes paramètres", vec![OpenWindow]),
        ] {
            assert_eq!(parse(text), Some(want), "{text}");
            assert!(may_become(text), "{text}");
        }
    }

    #[test]
    fn requests_about_anything_else_are_left_to_the_model() {
        for text in [
            "",
            "Okay",
            "Can you",
            "Stop",
            "Berhenti",
            "Stop listening to music",
            "Berhenti mendengarkan musik",
            "Don't stop listening",
            "Jangan berhenti mendengarkan",
            "Don't hide the notch",
            "How do I hide the notch",
            "Mute my mic",
            "Mute the video",
            "Reviens",
            "Cache la fenêtre",
            "Mets la fenêtre en bas à droite",
            "Enlève-toi une épine du pied",
            "Hide the note",
            "Stop listening and hide the notes",
            "Hide the taskbar",
            "Tutup note",
            "Nu mai asculta muzica",
            "Oprește",
            "Ascunde bara de activități",
            "Ascunde notch-ul și deschide YouTube",
            "Arrête d'écouter la musique",
            "Coupe le micro",
            "Écoute",
            "Cache la barre des tâches",
            "Cache le notch et ouvre YouTube",
            "Ouvre les paramètres",
            "Open settings",
            "Hide the notch and open YouTube",
            "Stop listening and",
        ] {
            assert_eq!(parse(text), None, "{text}");
        }
    }

    #[test]
    fn unfinished_app_commands_are_recognised_without_holding_back_other_requests() {
        for text in ["Hide", "Hide the no", "Could you ask the app", "Stop listening and hide the", "Hide the notch for", "Berhenti dengerin dan"] {
            assert!(may_become(text), "{text}");
        }
        for text in ["", "Open YouTube", "Open calculator", "Close the tab", "Scroll down", "Show me the weather",
            "Stop listening to music", "Hide the notch and open YouTube", "Buka YouTube", "Can you find",
            "Deschide YouTube", "Oprește muzica", "Arată-mi vremea"] {
            assert!(!may_become(text), "{text}");
        }
    }

    #[test]
    fn tool_names_are_known() {
        assert_eq!(AppCommand::from_id("hide_notch"), Some(HideNotch));
        assert_eq!(AppCommand::from_id("start_listening"), None, "the model must not turn the mic on");
    }

    #[test]
    fn french_goodbyes_close_the_microphone() {
        for p in ["C'est bon, tu peux t'arrêter là.", "Ok merci, c'est tout pour l'instant", "Vas-y, tu peux te mettre en veille", "Merci Sky, tu peux t'arrêter là", "Au revoir", "Bah c'est bon, j'ai plus besoin de toi", "Mute-moi", "Vas-y, mute-moi", "Sky, mets-toi en pause", "Tu peux couper mon micro ?", "C'est pas à toi que je parle", "Ok, arrête-toi Sky", "Enfin tu sais, mets-toi en pause", "Ok, tu peux te mettre en pause.", "Bah, pas écouter", "Vas-y c'est bon tu peux arrêter de m'écouter", "N'écoute plus ce que je dis", "Ça sera tout, tu peux te mettre en veille"] {
            assert_eq!(parse(p), Some(vec![StopListening]), "{p}");
        }
        for p in ["C'est bon", "Merci", "Tu peux t'arrêter à la page 3", "Dors bien écrit dans le message", "Dis au revoir à Lucas sur Discord", "Coupe mon micro sur Discord", "Mets la vidéo en pause", "Mute le son", "Arrête-toi à la page 3", "Ne t'arrête pas", "Dis à Lucas de t'écouter", "Pourquoi tu t'arrêtes ?", "Quand t'as fini mets-toi en pause", "Arrête-toi de dessiner"] { assert_eq!(parse(p), None, "{p}"); }
    }
}
