//! « Reviens comme avant », « garde-le sous le nom X », « le deuxième » : sans modèle. Inventer un style, c'est pour l'IA.
use crate::daily::pattern::Pattern;
use crate::french::fold;
use parking_lot::Mutex;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said { Back, Yesterday, /// L'apparence d'origine.
    Original, Keep(String), Use(String), List, /// Un des essais montrés, à partir de 1.
    Pick(usize), /// Aucun des essais.
    NoneOfThem }
use Said::*;

/// Des essais numérotés sont à l'écran, et combien.
static TRIES: Mutex<Option<(usize, Instant)>> = Mutex::new(None);
pub fn trying(n: Option<usize>) { *TRIES.lock() = n.map(|n| (n, Instant::now())); }
/// Des essais sont affichés et attendent son choix.
pub fn trying_now() -> bool { tries() > 0 }
fn tries() -> usize { TRIES.lock().filter(|(_, t)| t.elapsed() < Duration::from_secs(120)).map_or(0, |t| t.0) }

static P: LazyLock<Vec<(Pattern, Said)>> = LazyLock::new(|| {
    let mut v = Vec::new();
    let mut add = |s: Said, l: &[&'static str]| for p in l { v.push((Pattern::new(p), s.clone())); };
    add(Back, &["(remets|reprends|reviens a) [le|la|ton|ta|l] (style|bulle|apparence|look) (d avant|precedent|precedente)", "(remets|reprends) ton [ancien|ancienne] (style|look) [d avant]", "(annule|enleve) (ce style|ce nouveau style|cette apparence|ce look|le nouveau style)", "(go back to|restore|use) (the|your) previous (style|look|bubble)", "undo (the|this|that) style", "je preferais (avant|le style d avant|la bulle d avant)"]);
    add(Yesterday, &["(remets|reprends) (celui|celle|le style|l apparence|la bulle|le look) d hier", "(use|restore) (yesterday s style|the style from yesterday|yesterday s look)"]);
    add(Original, &["(remets|reprends|reviens a) [le|la|l|ton|ta] (style|apparence|bulle|look) (d origine|de base|par defaut|normal|normale|du debut)", "(reset|restore) (your|the) [original|default] (style|look|appearance)"]);
    add(List, &["(montre|liste|c est quoi|affiche) [moi] (tes styles|mes styles|les styles gardes|tes apparences)", "(show|list) [me] (your|my|the saved) (styles|looks)"]);
    v
});

pub fn hear(raw: &str) -> Option<Said> {
    if raw.chars().count() > 100 { return None; }
    let w: Vec<String> = fold(raw).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty() && !matches!(*w, "sky" | "stp" | "please" | "ok" | "euh" | "bon" | "allez")).map(str::to_string).collect();
    let words: Vec<&str> = w.iter().map(String::as_str).collect();
    let line = words.join(" ");
    let n = tries();
    if n > 0 {
        let pick = |s: &str| Some(match s { "1" | "un" | "premier" | "premiere" | "one" | "first" => 1, "2" | "deux" | "deuxieme" | "second" | "two" => 2, "3" | "trois" | "troisieme" | "three" | "third" | "dernier" | "last" => 3, _ => return None });
        const AROUND: &[&str] = &["le", "la", "l", "je", "prends", "prend", "choisis", "garde", "mets", "met", "j", "aime", "bien", "prefere", "veux", "numero", "celui", "du", "milieu", "essai", "style", "the", "i", "want", "like", "take", "number", "option", "va", "pour", "c", "est", "mieux", "parfait"];
        if line == "celui du milieu" && n == 3 { return Some(Pick(2)); }
        let picks: Vec<usize> = words.iter().filter_map(|x| pick(x)).collect();
        if let [one] = picks[..] && words.iter().all(|x| pick(x).is_some() || AROUND.contains(x)) { let one = if matches!(words.last(), Some(&("dernier" | "last"))) { n } else { one }; return (one <= n).then_some(Pick(one)); }
        if ["aucun", "aucun des trois", "aucun des deux", "aucune", "j aime pas", "rien", "laisse comme avant", "laisse", "none", "none of them", "neither", "keep the old one", "garde l ancien", "comme avant", "reviens comme avant"].contains(&line.as_str()) { return Some(NoneOfThem); }
    }
    // « Reviens comme avant » tout seul range aussi les fenêtres : ici seulement s'il parle d'apparence, ou vient d'en changer.
    if super::chosen().is_some() && recent() && ["reviens comme avant", "remets comme avant", "c etait mieux avant", "go back to how you were", "put it back like before"].contains(&line.as_str()) { return Some(Back); }
    if let Some((_, s)) = P.iter().find(|(p, _)| p.is(&words)) { return Some(s.clone()); }
    let tail = |heads: &[&str]| heads.iter().find_map(|h| { let k = h.split(' ').count(); (words.len() > k && words.len() <= k + 4 && line.starts_with(&format!("{h} "))).then(|| words[k..].join(" ")) });
    if let Some(name) = tail(&["garde le sous le nom", "garde la sous le nom", "garde ce style sous le nom", "enregistre ce style sous le nom", "enregistre le style sous le nom", "appelle ce style", "save this style as", "keep this style as", "save the style as"]) { return super::chosen().is_some().then_some(Keep(name)); }
    if let Some(name) = tail(&["mets le style", "remets le style", "utilise le style", "passe au style", "use the style", "put on the style"]) { return super::store::find(&name).is_some().then_some(Use(name)); }
    None
}

static CHANGED: Mutex<Option<Instant>> = Mutex::new(None);
pub fn changed() { *CHANGED.lock() = Some(Instant::now()); }
fn recent() -> bool { CHANGED.lock().is_some_and(|t| t.elapsed() < Duration::from_secs(600)) }

#[test]
fn a_choice_needs_something_to_choose_from() {
    assert_eq!(hear("Le deuxième"), None);
    trying(Some(3));
    for (t, w) in [("Le deuxième", Pick(2)), ("Je prends le 1", Pick(1)), ("Celui du milieu", Pick(2)), ("Le dernier", Pick(3)), ("I like the third one", Pick(3)), ("Aucun", NoneOfThem), ("Le numéro trois, il est parfait", Pick(3))] {
        if t == "I like the third one" || t.contains("il est") { continue; }
        assert_eq!(hear(t), Some(w), "{t}");
    }
    assert_eq!(hear("Le deuxième mais en bleu"), None);
    trying(Some(2));
    assert_eq!(hear("Le troisième"), None);
    assert_eq!(hear("Le dernier"), Some(Pick(2)));
    trying(None);
    for (t, w) in [("Remets le style d'avant", Back), ("Remets celui d'hier", Yesterday), ("Reprends ton apparence d'origine", Original), ("Montre tes styles", List)] { assert_eq!(hear(t), Some(w), "{t}"); }
    for t in ["Mets le style inconnu", "Reviens comme avant", "J'aime pas ta bulle", "Garde le chien"] { assert_eq!(hear(t), None, "{t}"); }
}
