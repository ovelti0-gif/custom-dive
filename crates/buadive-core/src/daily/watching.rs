//! « Préviens-moi quand c'est fini », « surveille ça », « montre » : ce que l'assistant regarde en fond, réglé à la voix.
use super::parse::Phrase;
use super::pattern::Pattern;
use parking_lot::Mutex;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Watching {
    /// La fenêtre devant, jusqu'à la fin. Ou une IA nommée.
    Start(Option<String>),
    /// Oublie ce qu'on lui a demandé de surveiller.
    Stop,
    /// Plus de message pour ceci. `None` : ce dont il vient de prévenir, sinon la fenêtre devant.
    Mute(Option<String>),
    Unmute(Option<String>),
    /// « Tu surveilles quoi ? »
    List,
    /// Va voir ce dont il vient de prévenir.
    Show,
    /// Le réglage entier.
    All(bool),
}
use Watching::*;

/// Après un message, « montre » suffit pendant deux minutes.
const FRESH: Duration = Duration::from_secs(120);
static TOLD: Mutex<Option<Instant>> = Mutex::new(None);
pub fn told(on: bool) { *TOLD.lock() = on.then(Instant::now); }
fn fresh() -> bool { TOLD.lock().is_some_and(|t| t.elapsed() < FRESH) }

const NAMES: &[(&str, &str)] = &[("chatgpt", "ChatGPT"), ("chat gpt", "ChatGPT"), ("gpt", "ChatGPT"), ("claude", "Claude"), ("cloud", "Claude"), ("clode", "Claude"), ("gemini", "Gemini"), ("telechargements", "téléchargements"), ("les telechargements", "téléchargements"), ("downloads", "téléchargements"), ("installations", "installations"), ("les installations", "installations")];

static P: LazyLock<Vec<(Pattern, Watching)>> = LazyLock::new(|| {
    let who = "(chatgpt|chat gpt|gpt|claude|cloud|clode|gemini)";
    let make = |s: &str, w: Watching| (Pattern::new(Box::leak(s.replace("WHO", who).into_boxed_str())), w);
    let named = || Start(Some(String::new()));
    let mut v: Vec<_> = [
        "(surveille|surveilles|garde un oeil sur|garde l oeil sur|regarde) (ca|cette fenetre|cette page|celle la|celui la) [pour moi|en fond|en arriere plan]",
        "surveille [la] fenetre", "(surveille|garde un oeil dessus)",
        "[et|bon|ok] (previens moi|previens|previens|dis moi|dis le moi|avertis moi|tu me previens|tu me dis|tu me diras|dire|me dire|prevenir|me prevenir|avertir|fais moi signe|alerte moi) (quand|des que|lorsque|une fois que) (c est|ca sera|ce sera|ca|ca a) (fini|termine|pret|bon|fini de charger|fini de tourner|fini d exporter)",
        "(watch|keep an eye on) (this|it|that|this window|this page) [for me]", "(tell me|let me know|ping me|notify me|warn me|give me a shout) (when|once|as soon as) (it s|it is|this is|that s|that is) (done|finished|ready|over|complete)", "(tell me|let me know|ping me|notify me) (when|once) (it|this|that) (finishes|is through)",
    ].iter().map(|s| make(s, Start(None))).collect();
    v.extend([
        "(previens moi|previens|dis moi|dis le moi|avertis moi|tu me previens|tu me dis|dire|me dire|prevenir|me prevenir|fais moi signe) (quand|des que|lorsque|si) WHO (a|aura|m a) (fini|termine|repondu|fini de repondre|fini d ecrire|fini son image)",
        "(previens moi|previens|dis moi|tu me previens|tu me dis) (quand|des que) WHO (repond|me repond)", "(surveille|garde un oeil sur) [la reponse de] WHO",
        "(tell me|let me know|ping me|notify me) (when|once|as soon as) WHO (is done|is finished|has finished|finishes|answers|replies|has answered|has replied|responds)", "(watch|keep an eye on) WHO [for me]",
    ].iter().map(|s| make(s, named())));
    v.extend(["(arrete|arretes) de (surveiller|surveiller ca|surveiller cette fenetre|regarder ca)", "(ne surveille plus|surveille plus) [ca|rien|cette fenetre]", "(stop watching|stop keeping an eye on) [this|that|it|everything]"].iter().map(|s| make(s, Stop)));
    v.extend(["[ne] (me previens|m avertis) (plus|pas) pour (ca|celui la|celle la|cette appli|ce site)", "(arrete|arretes) de me prevenir pour (ca|celui la|celle la|cette appli|ce site)", "(don t|do not|stop) (tell|telling|notify|notifying|alert|alerting) me about (this|that|it) [anymore]"].iter().map(|s| make(s, Mute(None))));
    v.extend(["[ne] (me previens|m avertis) (plus|pas) (pour|quand|a propos de) WHO [repond|me repond|a fini]", "(arrete|arretes) de me prevenir (pour|quand) WHO [repond|a fini]", "(don t|do not|stop) (tell|telling|notify|notifying|alert|alerting) me (about|when) WHO [anymore|replies|answers|is done]"].iter().map(|s| make(s, Mute(Some(String::new())))));
    v.extend(["(previens moi|tu peux me prevenir|recommence a me prevenir) [a nouveau|de nouveau|encore] pour WHO [a nouveau|de nouveau]", "(tell me|notify me|alert me) about WHO [again]"].iter().map(|s| make(s, Unmute(Some(String::new())))));
    v.extend(["(tu surveilles|tu regardes|t es en train de surveiller) quoi [en ce moment|en fond|la]", "(qu est ce que|c est quoi que|c est quoi ce que) tu surveilles [en ce moment|en fond|la]", "what are you (watching|keeping an eye on) [right now|in the background]"].iter().map(|s| make(s, List)));
    v.extend(["(arrete|coupe|desactive|eteins) (la surveillance|la surveillance en fond|la surveillance en arriere plan)", "(turn off|disable|stop) [the] background watching"].iter().map(|s| make(s, All(false))));
    v.extend(["(active|remets|rallume|allume|reactive) (la surveillance|la surveillance en fond|la surveillance en arriere plan)", "(turn on|enable) [the] background watching"].iter().map(|s| make(s, All(true))));
    v
});
static SHOW: LazyLock<Vec<Pattern>> = LazyLock::new(|| ["(montre|montres|montre moi|fais voir|voir|affiche|ouvre|va voir|vas y voir|on va voir|vas y|emmene moi|vas y montre) [ca|le|la|moi|la reponse|le fichier|dessus|y]", "[ok|oui|yes|sure] (show me|show it|open it|show|take me there|let me see|go there|let s see) [it|that|the answer|the file]", "(oui|ouais|ok) (montre|montre moi|vas y|ouvre)"].iter().map(|p| Pattern::new(p)).collect());

pub fn hear(raw: &str) -> Option<Watching> {
    if raw.chars().count() > 120 { return None; }
    let whole = Phrase::new(raw);
    let mut p = Phrase::new(raw);
    p.trim();
    // Seulement juste après un message : sinon « montre » parle d'autre chose.
    if fresh() && (SHOW.iter().any(|s| s.is(&whole.words())) || SHOW.iter().any(|s| s.is(&p.words()))) { return Some(Show); }
    let find = |p: &Phrase| P.iter().find(|(pat, _)| pat.is(&p.words())).map(|(_, w)| w.clone());
    let hit = find(&whole).or_else(|| find(&p))?;
    let said = format!(" {} ", whole.words().join(" "));
    let name = || NAMES.iter().find(|(w, _)| said.contains(&format!(" {w} "))).map(|(_, n)| n.to_string());
    Some(match hit { Start(Some(_)) => Start(Some(name()?)), Mute(Some(_)) => Mute(Some(name()?)), Unmute(Some(_)) => Unmute(Some(name()?)), w => w })
}
/// La phrase peut encore devenir une demande de surveillance.
pub(super) fn starts(words: &[&str]) -> bool { words.len() >= 2 && P.iter().any(|(p, _)| p.walk(words).1) }

#[test]
fn watching_is_asked_in_many_ways() {
    let gpt = || Some("ChatGPT".to_string());
    for (t, want) in [("Surveille ça", Start(None)), ("Préviens-moi quand c'est fini.", Start(None)), ("Tu me dis quand c'est prêt", Start(None)), ("Sky, tu peux me dire quand c'est fini ?", Start(None)), ("Let me know when it's done", Start(None)), ("Keep an eye on this for me", Start(None)),
        ("Préviens-moi quand ChatGPT a répondu", Start(gpt())), ("Dis-moi dès que chat GPT a fini", Start(gpt())), ("Tell me when Claude replies", Start(Some("Claude".into()))),
        ("Arrête de surveiller", Stop), ("Stop watching this", Stop), ("Ne me préviens plus pour ça", Mute(None)), ("Ne me préviens plus pour ChatGPT", Mute(gpt())), ("Préviens-moi à nouveau pour ChatGPT", Unmute(gpt())),
        ("Tu surveilles quoi ?", List), ("Qu'est-ce que tu surveilles en ce moment ?", List), ("What are you watching?", List), ("Coupe la surveillance", All(false)), ("Turn on background watching", All(true))] {
        assert_eq!(hear(t), Some(want), "{t}");
    }
    for t in ["Surveille le prix de ce vol et achète quand il baisse", "Préviens-moi quand il est 18 h", "Préviens Paul quand c'est fini", "Regarde cette page et résume-la", "Dis-moi ce que ChatGPT a répondu", "Tell me when the match is over", "Montre-moi le journal", "Arrête de surveiller mon frère"] { assert_eq!(hear(t), None, "{t}"); }
    // « Montre » ne marche qu'après un message.
    assert_eq!(hear("Montre"), None);
    told(true);
    for t in ["Montre", "Montre-moi", "Vas-y, montre", "Show me", "Ouais vas-y"] { assert_eq!(hear(t), Some(Show), "{t}"); }
    assert_eq!(hear("Montre le journal"), None);
    told(false);
    assert_eq!(hear("Show me"), None);
}
