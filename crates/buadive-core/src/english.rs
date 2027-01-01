//! Les façons courantes de demander la même chose en anglais, ramenées à la forme que les gestes locaux connaissent.
//! Comme pour le français, la phrase entière doit correspondre : au moindre mot en trop, elle va au modèle.
use crate::daily::pattern::Pattern;
use std::sync::LazyLock;

/// Politesse et petits mots avant la demande. Les plus longs d'abord n'est pas nécessaire : on recommence jusqu'au bout.
pub(crate) const FILLERS: &[&str] = &[
    "please", "can you", "could you", "would you", "will you", "can you please", "could you please", "hey", "hey sky", "sky", "ok sky", "okay sky", "alright", "just", "go ahead and", "i want you to", "i need you to",
    "i d like you to", "i would like you to", "you can", "now", "yo", "bro", "dude", "man", "well", "um", "uh", "actually", "quickly", "real quick", "do me a favor and", "let s", "would you mind", "help me", "i want to", "i d like to", "can we", "could we", "yeah", "yes", "and", "then", "so", "oh",
];
pub(crate) const TRAILERS: &[&str] = &["please", "for me", "thanks", "thank you", "now", "right now", "real quick", "quickly", "bro", "man", "dude", "sky", "will you", "would you", "can you", "if you can", "thanks a lot", "okay", "ok", "for a second", "for a sec", "for a minute", "again please"];

const FORMS: &[(&str, &[&str])] = &[
    ("go back", &["go back [a|one] [page]", "(go|take me|navigate|move) back [to] [a|one|the] [previous|last] [page]", "(go to|back to|return to) the (previous|last) page", "previous page"]),
    ("go forward", &["(go|navigate|move) forward [a|one] [page]", "(go to|show) the next page", "next page"]),
    ("refresh page", &["(refresh|reload) [this|the|that|it] [page|tab|website|site]"]),
    ("close tab", &["(close|shut|kill) [this|the|that|my] [current] tab", "close this page"]),
    ("new tab", &["[open|open up|give me|make|start|create] [a|another|one more] new tab", "open another tab"]),
    ("next tab", &["[go to|switch to|move to|show] [the] next tab", "(switch|change) (tab|tabs)"]),
    ("previous tab", &["[go to|go back to|switch to|switch back to|move to|show|back to] [the|my] (previous|last|other) tab", "go back a tab"]),
    ("reopen closed tab", &["(reopen|restore|bring back|open|undo close|get back) [the|my] (last|closed|last closed|previous) tab", "(reopen|restore|bring back|get back) (the|that) tab [i|that i] [just] [closed]"]),
    ("undo", &["undo [that|this|it|the|my] [last] [action|change|step|thing|edit]"]),
    ("redo", &["redo [that|it|the] [last] [action|change|step]"]),
    ("copy", &["copy [that|this|it|the selection|the selected text|the text|the selected|selection]"]),
    ("paste", &["paste [that|this|it|the text] [here|in|in here|there]"]),
    ("cut", &["cut (that|this|it|the selection|the text)"]),
    ("select all", &["select (all|everything) [on the page|on this page|here]", "(highlight|select) (all the text|the whole page|the whole thing)"]),
    ("save", &["save [this|the|my|it|that] [file|document|project|work|changes]", "save my (work|changes)"]),
    ("zoom in", &["zoom in [a|some] [bit|little|little bit|more]", "(make|get) (it|this|the page|the text) (bigger|larger)"]),
    ("zoom out", &["zoom out [a|some] [bit|little|little bit|more]", "(make|get) (it|this|the page|the text) smaller"]),
    ("reset zoom", &["(reset|undo) [the] zoom", "[set|put] [the] zoom [back] to (normal|100|100 percent)", "normal zoom", "actual size"]),
    ("find on page", &["(find|search) (on|in) [this|the] page", "open the (find bar|search bar)"]),
    ("press enter", &["(press|hit|push|tap|click) [the] (enter|return) [key|button]"]),
    ("press escape", &["(press|hit|push|tap|click) [the] (escape|esc) [key|button]"]),
    ("pause", &["pause [the|this|that|my] [music|song|video|track|playback|movie|it]", "(stop|hold) (the|this) (music|song|playback)", "stop playing [music|the music]", "put (it|the music|the video|the song) on pause"]),
    ("play", &["(unpause|resume) [the|this|my|it] [music|song|video|track|playback|movie]", "(play|start|continue) (the|my) (music|video|song|movie) [again]", "(keep|continue) playing", "press play", "hit play", "turn the music back on"]),
    ("next track", &["[play|go to|skip to|give me|put on|switch to] [the|a] next (song|track|one)", "skip [this|the|that|it] [song|track|one]", "(change|switch) [the|this] (song|track|music)", "[play] another (song|track)"]),
    ("previous track", &["[play|go to|go back to|skip to|put on|put] [the] (previous|last) (song|track) [again|back on]", "(go back|skip back) (a|one) (song|track)"]),
    ("fullscreen", &["[go|enter|make|put|switch to|turn on] [it|this|the video|that] [in|into|to] [a] (full screen|fullscreen) [mode]"]),
    ("exit fullscreen", &["(exit|leave|quit|close|get out of|turn off|stop) [the] (full screen|fullscreen) [mode]"]),
    ("minimize window", &["(minimize|minimise|shrink|hide) (this|the|that|my|the current) window", "(minimize|minimise) [this|it|that]"]),
    ("minimize all windows", &["(minimize|minimise|hide) (everything|all|all windows|all the windows|all my windows|every window)", "[show|show me|go to|take me to|back to|get me to] (the|my) desktop"]),
    ("maximize window", &["(maximize|maximise|enlarge) [this|the|that|my|it] [window]", "make (this|the) window (bigger|big|full size)"]),
    ("page down", &["[go|scroll|move] [one|a] page down", "(go|scroll|move) down (one|a) page"]),
    ("page up", &["[go|scroll|move] [one|a] page up", "(go|scroll|move) up (one|a) page"]),
    ("scroll down", &["(keep|continue) scrolling [down]", "scroll [the page] down [more|further|some more]", "scroll [some] (more|further)", "(go|move) down", "scroll down the page"]),
    ("scroll down a bit", &["(scroll|go|move) [the page] down (a bit|a little|a little bit|slightly|a tad|a bit more|a little more)"]),
    ("scroll up", &["(keep|continue) scrolling up", "scroll [the page|back] up [more|further|some more]", "(go|move) up", "scroll up the page"]),
    ("scroll up a bit", &["(scroll|go|move) [the page|back] up (a bit|a little|a little bit|slightly|a tad|a bit more|a little more)"]),
    ("scroll to the top", &["[go|scroll|take me|get|jump|move] [all the way] [back] [up] to [the] [very] top [of the page|of this page]", "(scroll|go) all the way up", "[go to] the top of the page"]),
    ("scroll to the bottom", &["[go|scroll|take me|get|jump|move] [all the way] [down] to [the] [very] (bottom|end) [of the page|of this page]", "(scroll|go) all the way down", "[go to] the bottom of the page"]),
];

static ALL: LazyLock<Vec<(Pattern, &str)>> = LazyLock::new(|| FORMS.iter().flat_map(|(to, all)| all.iter().map(move |p| (Pattern::new(p), *to))).collect());

pub(crate) fn words(raw: &str) -> Vec<String> {
    crate::french::fold(raw).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty() && !matches!(*w, "uh" | "um" | "erm" | "hmm")).map(str::to_string).collect()
}

/// Sans la politesse autour. Une phrase faite seulement de politesse reste entière.
fn bare<'a>(mut w: &'a [&'a str]) -> &'a [&'a str] {
    loop {
        let before = w.len();
        let size = |list: &[&str], end: bool| list.iter().filter_map(|f| {
            let f: Vec<&str> = f.split(' ').collect();
            (f.len() < w.len() && if end { w.ends_with(&f) } else { w.starts_with(&f) }).then_some(f.len())
        }).max().unwrap_or(0);
        w = &w[size(FILLERS, false)..];
        let size = TRAILERS.iter().filter_map(|f| { let f: Vec<&str> = f.split(' ').collect(); (f.len() < w.len() && w.ends_with(&f)).then_some(f.len()) }).max().unwrap_or(0);
        w = &w[..w.len() - size];
        if w.len() == before { return w; }
    }
}

const OPEN: &[&str] = &["open up", "open", "launch", "start up", "start", "pull up", "bring up", "fire up", "run", "show me", "take me to", "boot up"];

/// « Could you pull up the calculator for me? » → « open calculator ».
pub fn command(raw: &str) -> Option<String> {
    if raw.chars().count() > 120 { return None; }
    let all = words(raw);
    let all: Vec<&str> = all.iter().map(String::as_str).collect();
    // « Pause la vidéo » se dit aussi en français : ce chemin-là la connaît déjà.
    let find = |w: &[&str]| ALL.iter().find(|(p, _)| p.is(w)).map(|(_, to)| to.to_string());
    let w = bare(&all);
    if let Some(to) = find(&all).or_else(|| find(w)) { return Some(to); }
    let verb = OPEN.iter().filter_map(|v| { let v: Vec<&str> = v.split(' ').collect(); w.starts_with(&v).then_some(v.len()) }).max()?;
    let mut name = &w[verb..];
    while let [first, rest @ ..] = name && matches!(*first, "the" | "my" | "a" | "an") && !rest.is_empty() { name = rest; }
    if let [rest @ .., last] = name && matches!(*last, "app" | "application" | "folder" | "website" | "program") && !rest.is_empty() { name = rest; }
    // Seulement un nom connu : « open the document about taxes » reste une demande au modèle.
    crate::french::known_target(&name.join(" ")).map(|n| format!("open {n}"))
}

/// Une demande entière, que rien ne prolonge d'habitude : elle peut partir plus vite.
pub fn stands_alone(raw: &str) -> bool {
    let all = words(raw);
    let all: Vec<&str> = all.iter().map(String::as_str).collect();
    let w = bare(&all);
    (2..=8).contains(&w.len()) && ALL.iter().any(|(p, _)| p.is(w)) && !ALL.iter().any(|(p, _)| p.walk(w).1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_ways_one_order() {
        for (said, want) in [("Could you go back a page, please?", "go back"), ("Take me back to the previous page", "go back"), ("Hey Sky, can you close this tab for me?", "close tab"), ("Reopen the tab I just closed", "reopen closed tab"),
            ("Zoom in a little bit", "zoom in"), ("Make the text bigger", "zoom in"), ("Skip this one", "next track"), ("Put it on pause", "pause"), ("Unpause", "play"), ("Go full screen", "fullscreen"), ("Get out of full screen", "exit fullscreen"),
            ("Show me the desktop", "minimize all windows"), ("Scroll all the way down", "scroll to the bottom"), ("Go to the top of the page", "scroll to the top"), ("Pull up the calculator", "open calculator"), ("Open my downloads folder", "open downloads"), ("Fire up Steam please", "open steam")] {
            assert_eq!(command(said).as_deref(), Some(want), "{said}");
        }
        for said in ["Go back to the email from Anna", "Close the deal", "Open the document about taxes", "Scroll down until you see the price", "Pause the video when they score", "Copy the third paragraph", "Save this as cat.png", "Zoom in on the red car", "Skip breakfast", "Play a game of chess", "Please", "Can you", "Undo what you did in the file"] {
            assert_eq!(command(said), None, "{said}");
        }
    }
}

/// Chaque forme commune, pour vérifier ailleurs qu'un geste local lui répond.
pub fn forms() -> impl Iterator<Item = &'static str> { FORMS.iter().map(|(to, _)| *to) }
