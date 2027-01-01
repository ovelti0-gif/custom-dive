//! « Monte le son », « mets le son à 30 », « baisse Spotify », « coupe le son » : réglé dans Windows, sans changer de fenêtre.
use super::parse::Phrase;
use super::pattern::Pattern;
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Points en plus ou en moins, sur 100.
    By(i8),
    To(u8),
    Mute,
    Unmute,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Volume { pub level: Level, /// Une appli précise, sinon tout le PC.
    pub app: Option<String> }

const APPS: &[&str] = &["spotify", "deezer", "discord", "opera", "chrome", "firefox", "edge", "brave", "vlc", "youtube", "netflix", "twitch", "steam", "apple music"];

static P: LazyLock<Vec<(Pattern, Level)>> = LazyLock::new(|| {
    let what = "(le son|le volume|du son|son|volume|ca|la musique|le son du pc|le volume du pc)";
    let make = |s: String, l: Level| (Pattern::new(Box::leak(s.into_boxed_str())), l);
    vec![
        make(format!("(monte|augmente|remonte|hausse|mets plus fort|mets) [moi] [un petit peu|un peu|encore|encore un peu|un tout petit peu] (plus fort) [{}]", "le son|la musique"), Level::By(10)),
        make(format!("(monte|augmente|remonte|hausse) [moi] {what}"), Level::By(10)), make("[mets] [encore] plus fort [encore]".into(), Level::By(10)),
        make(format!("(monte|augmente|remonte|hausse) [moi] (un petit peu|un peu|un tout petit peu|legerement) {what}"), Level::By(5)), make("[mets] un peu plus fort".into(), Level::By(5)),
        make(format!("(monte|augmente|remonte) [moi] (beaucoup|bien|a fond) {what}"), Level::By(30)),
        make(format!("(baisse|diminue|reduis) [moi] {what}"), Level::By(-10)), make("[mets] [encore] moins fort [encore]".into(), Level::By(-10)),
        make(format!("(baisse|diminue|reduis) [moi] (un petit peu|un peu|un tout petit peu|legerement) {what}"), Level::By(-5)), make("[mets] un peu moins fort".into(), Level::By(-5)),
        make(format!("(baisse|diminue|reduis) [moi] (beaucoup|bien) {what}"), Level::By(-30)),
        make("(mets|met) [moi] (le son|le volume) (a fond|au maximum|au max)".into(), Level::To(100)), make("(mets|met) [moi] (le son|le volume) (au minimum|au plus bas)".into(), Level::To(5)), make("(mets|met) [moi] (le son|le volume) (a la moitie|a moitie|au milieu)".into(), Level::To(50)),
        make("(coupe|enleve|vire|eteins) [moi] (le son|le volume|le son du pc)".into(), Level::Mute), make("(mets|met) (le pc|tout|le son) en (sourdine|muet)".into(), Level::Mute), make("mets en sourdine".into(), Level::Mute),
        make("(remets|remet|reactive|rallume|retablis) [moi] (le son|le volume|du son)".into(), Level::Unmute),
        make("(turn up|raise|increase|crank up|bump up) [the|my] (volume|sound|music)".into(), Level::By(10)), make("[make it|make the music|a little|a bit|play it|much] louder".into(), Level::By(10)),
        make("(turn down|lower|decrease|reduce|drop) [the|my] (volume|sound|music)".into(), Level::By(-10)), make("[make it|make the music|a little|a bit|play it|much] quieter".into(), Level::By(-10)),
        make("(volume|turn it|turn the volume|turn the sound|turn the music) up [a lot]".into(), Level::By(10)), make("(volume|turn it|turn the volume|turn the sound|turn the music) down [a lot]".into(), Level::By(-10)),
        make("(turn it|turn the volume|turn the sound|turn the music) up (a bit|a little|a little bit|slightly)".into(), Level::By(5)), make("(turn it|turn the volume|turn the sound|turn the music) down (a bit|a little|a little bit|slightly)".into(), Level::By(-5)),
        make("(max|maximum|full) volume".into(), Level::To(100)), make("[turn|set|put] [the] (volume|sound) (to max|to the max|to maximum|all the way up)".into(), Level::To(100)), make("[turn|set|put] [the] (volume|sound) [to] (half|halfway)".into(), Level::To(50)),
        make("(turn off|cut|kill) [the] (sound|volume|audio)".into(), Level::Mute), make("(turn|switch) the (sound|volume|audio) off".into(), Level::Mute),
        make("(turn|switch|put) the (sound|volume|audio) back on".into(), Level::Unmute), make("(turn on|bring back) the (sound|volume|audio)".into(), Level::Unmute),
        make("mute [the|my] [sound|volume|pc|computer]".into(), Level::Mute), make("unmute [the] [sound|volume|pc|computer]".into(), Level::Unmute),
    ]
});

pub fn hear(raw: &str) -> Option<Volume> {
    if raw.chars().count() > 90 { return None; }
    let mut p = Phrase::new(raw);
    p.trim();
    let mut w: Vec<&str> = p.words();
    if w.is_empty() || w.len() > 14 { return None; }
    // « ... de Spotify », « ... sur Discord » : l'appli, à la fin.
    let app = APPS.iter().find(|a| w.join(" ").ends_with(&format!(" {a}"))).map(|a| {
        w.truncate(w.len() - a.split(' ').count());
        while matches!(w.last(), Some(&("for" | "s" | "de" | "sur" | "dans" | "d" | "of" | "on" | "in"))) { w.pop(); }
        a.to_string()
    });
    if app.is_some() && let ["turn", way] | ["turn", "the" | "it", way] = w[..] && matches!(way, "up" | "down") { return Some(Volume { level: Level::By(if way == "up" { 15 } else { -15 }), app }); }
    // « Baisse Spotify » : le nom seul après le verbe. « Coupe Spotify » veut dire pause.
    if app.is_some() && let [verb] = w[..] {
        let level = match verb { "baisse" | "diminue" | "lower" => Level::By(-15), "monte" | "augmente" | "remonte" | "raise" => Level::By(15), "mute" => Level::Mute, "unmute" => Level::Unmute, _ => return None };
        return Some(Volume { level, app });
    }
    if let Some(n) = to(&w) { return Some(Volume { level: Level::To(n), app }); }
    P.iter().find(|(pat, _)| pat.is(&w)).map(|(_, l)| Volume { level: *l, app })
}

/// « Mets le son à 30 », « volume à 30 pour cent », « set the volume to 30 ».
fn to(w: &[&str]) -> Option<u8> {
    let n: usize = if w.ends_with(&["pour", "cent"]) { 2 } else if matches!(w.last(), Some(&("pourcent" | "percent"))) { 1 } else { 0 };
    let w = &w[..w.len() - n];
    let (last, head) = w.split_last()?;
    let value: u8 = last.parse().ok().filter(|v| *v <= 100)?;
    let head: Vec<&str> = head.iter().copied().filter(|x| !matches!(*x, "moi" | "the" | "met" | "mets" | "regle" | "baisse" | "monte" | "set" | "turn" | "down" | "up" | "passe")).collect();
    matches!(head[..], ["le", "son" | "volume", "a"] | ["son" | "volume", "a"] | ["volume" | "sound"] | ["volume" | "sound", "to" | "at"]).then_some(value)
}

#[test]
fn volume_orders_are_understood_whole() {
    let l = |t: &str| hear(t).map(|v| (v.level, v.app.unwrap_or_default()));
    let pc = |x| Some((x, String::new()));
    for (t, want) in [("Monte le son.", pc(Level::By(10))), ("Baisse un peu le son", pc(Level::By(-5))), ("Mets un peu moins fort", pc(Level::By(-5))), ("Plus fort !", pc(Level::By(10))), ("Mets le son à 30", pc(Level::To(30))), ("Volume à 30 %", pc(Level::To(30))), ("Mets le volume à fond", pc(Level::To(100))), ("Coupe le son", pc(Level::Mute)), ("Remets le son", pc(Level::Unmute)),
        ("Baisse le son de Spotify", Some((Level::By(-10), "spotify".into()))), ("Baisse Discord", Some((Level::By(-15), "discord".into()))), ("Mets le son de Spotify à 20", None), ("Set the volume to 30", pc(Level::To(30))), ("Volume down", pc(Level::By(-10)))] { assert_eq!(l(t), want, "{t}"); }
    for t in ["Monte", "Baisse la lumière", "Coupe Spotify", "Monte le son et ouvre Discord", "Mets de la musique", "Le son est trop fort", "Mets le son du match", "Monte la vidéo sur le bureau", "Mets 30"] { assert_eq!(l(t), None, "{t}"); }
}
