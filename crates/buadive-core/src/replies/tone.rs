//! Sa façon d'écrire à quelqu'un, mesurée sur ses propres messages. Des nombres et quelques habitudes, jamais ses phrases.
use crate::french::fold;
use crate::persona::say;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tone {
    /// Messages lus pour le mesurer.
    pub from: usize,
    /// Mots par message : habituel, et le plus long vu.
    pub words: usize, pub longest: usize,
    /// Commence en minuscule, finit sans point.
    pub lower: bool, pub bare: bool,
    pub emoji: bool, pub exclaims: bool,
    /// Plusieurs petits messages de suite plutôt qu'un seul.
    pub burst: usize,
    /// Abréviations qu'il emploie vraiment.
    pub short: Vec<String>,
    /// Sans accents ni apostrophes.
    pub loose: bool,
    pub tu: Option<bool>,
}
const SHORT: &[&str] = &["mdr", "ptdr", "tkt", "jsp", "jpp", "tg", "stp", "svp", "pk", "pq", "pcq", "psk", "bg", "dsl", "oklm", "wsh", "wesh", "slt", "cc", "bjr", "a+", "tt", "tjr", "tjrs", "vrm", "vrmt", "mtn", "ajd", "dcp", "nn", "ouai", "ouais", "ouep", "chui", "jui", "ya", "jvais", "jsuis", "c", "g", "t", "ct", "qd", "bcp", "rdv", "lol", "lmao", "idk", "idc", "tbh", "ngl", "u", "ur", "ty", "np", "brb", "omw", "gonna", "wanna", "ikr", "fr", "bro", "frr", "gros", "mec", "frero", "frerot", "gg", "askip", "bref", "nan", "pas grave", "ptn", "dac", "daccord", "oki", "okok"];

pub fn is_emoji(c: char) -> bool { matches!(c as u32, 0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2B50 | 0x2B55) }
pub fn count(t: &str) -> usize { t.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).count() }

impl Tone {
    /// `mine` : ses messages, dans l'ordre ; `run` : le plus grand nombre envoyés de suite.
    pub fn of(mine: &[String], run: usize) -> Self {
        let all: Vec<&String> = mine.iter().filter(|m| !m.trim().is_empty()).collect();
        let n = all.len();
        if n == 0 { return Self::default(); }
        let most = |f: &dyn Fn(&str) -> bool| all.iter().filter(|m| f(m.trim())).count() * 2 > n;
        let mut size: Vec<usize> = all.iter().map(|m| count(m)).collect();
        size.sort_unstable();
        let text = all.iter().map(|m| format!(" {} ", fold(m))).collect::<String>();
        let words: Vec<&str> = text.split(|c: char| !(c.is_alphanumeric() || c == '+')).filter(|w| !w.is_empty()).collect();
        let has = |l: &[&str]| words.iter().any(|w| l.contains(w));
        let raw = all.iter().map(|m| m.as_str()).collect::<Vec<_>>().join(" ").to_lowercase();
        let accents = raw.chars().any(|c| "éèêàùçôîûâë".contains(c));
        // « cest », « deja », « ca » : sans accents par habitude, pas parce qu'il n'y en avait pas besoin.
        let loose = !accents && has(&["ca", "deja", "apres", "tres", "meme", "etre", "voila", "cest", "jai", "tes", "a"]) && ["ca ", "deja", "apres", "tres", "meme", "etre", "voila", "cest", "jai "].iter().any(|w| raw.contains(w));
        let (tu, vous) = (has(&["tu", "t", "toi", "te", "ton", "ta", "tes"]), has(&["vous", "votre", "vos"]));
        Self {
            from: n, words: size[n / 2].max(1), longest: *size.last().unwrap_or(&1),
            lower: most(&|m| m.chars().find(|c| c.is_alphabetic()).is_some_and(char::is_lowercase)), bare: most(&|m| !m.ends_with('.')),
            emoji: all.iter().any(|m| m.chars().any(is_emoji)), exclaims: all.iter().filter(|m| m.contains('!')).count() * 3 > n,
            burst: run.clamp(1, 4), short: { let mut s: Vec<String> = SHORT.iter().filter(|a| words.contains(a)).map(|a| a.to_string()).collect(); s.truncate(12); s }, loose,
            tu: match (tu, vous) { (true, false) => Some(true), (false, true) => Some(false), _ => None },
        }
    }
    /// Ce que le modèle doit savoir, en une ligne.
    pub fn told(&self) -> String {
        let mut v = vec![format!("about {} words per message, never over {}", self.words, self.limit())];
        if self.lower { v.push("starts in lowercase".into()); }
        if self.bare { v.push("no full stop at the end".into()); }
        if self.loose { v.push("no accents".into()); }
        v.push(if self.emoji { "an emoji now and then" } else { "no emoji at all" }.into());
        if !self.exclaims { v.push("no exclamation marks".into()); }
        if self.burst > 1 { v.push(format!("often {} short messages in a row", self.burst)); }
        if !self.short.is_empty() { v.push(format!("uses: {}", self.short.join(", "))); }
        match self.tu { Some(true) => v.push("says tu".into()), Some(false) => v.push("says vous".into()), None => {} }
        v.join("; ")
    }
    /// Le plus long message acceptable.
    pub fn limit(&self) -> usize { (self.words * 2).max(self.longest).max(9) }
    /// La même chose pour l'utilisateur.
    pub fn shown(&self) -> String {
        let mut v = vec![format!("{} {}", self.words, say("mots par message", "words per message"))];
        if self.lower { v.push(say("tout en minuscules", "all lowercase").into()); }
        if self.burst > 1 { v.push(say("plusieurs petits messages", "several short messages").into()); }
        v.push(if self.emoji { say("quelques emojis", "a few emojis") } else { say("pas d'emoji", "no emojis") }.into());
        if !self.short.is_empty() { v.push(self.short.join(", ")); }
        v.join(", ")
    }
    /// Les petites choses qui ne changent pas le sens, corrigées sur place plutôt que redemandées au modèle.
    pub fn fit(&self, text: &str) -> String {
        let mut t = text.trim().replace(['—', '–'], ",").replace(" ,", ",").replace("...", "…").replace('…', "...");
        while t.contains("!!") { t = t.replace("!!", "!"); }
        if !self.emoji { t = t.chars().filter(|c| !is_emoji(*c) && *c != '\u{fe0f}' && *c != '\u{200d}').collect(); }
        if !self.exclaims { t = t.trim_end_matches(['!', ' ']).to_string(); }
        t = t.split_whitespace().collect::<Vec<_>>().join(" ");
        if self.bare && t.ends_with('.') && !t.ends_with("..") { t.pop(); }
        if self.lower { let one = t.chars().take_while(|c| c.is_alphabetic()).collect::<String>(); if one.chars().count() == 1 || one.chars().skip(1).any(char::is_lowercase) || one.is_empty() { let mut c = t.chars(); if let Some(f) = c.next() { t = f.to_lowercase().collect::<String>() + c.as_str(); } } }
        if self.loose { t = t.chars().map(|c| match c { 'é' | 'è' | 'ê' | 'ë' => 'e', 'à' | 'â' => 'a', 'ù' | 'û' => 'u', 'ç' => 'c', 'ô' => 'o', 'î' | 'ï' => 'i', c => c }).collect(); }
        t.trim().to_string()
    }
}

#[test]
fn his_way_of_writing_is_measured_not_copied() {
    let s = |l: &[&str]| l.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let t = Tone::of(&s(&["ouais jsp encore", "mdr nan", "tkt je te dis ce soir", "ca marche"]), 3);
    assert!(t.lower && t.bare && !t.emoji && t.burst == 3 && t.loose && t.short.contains(&"tkt".to_string()) && t.tu == Some(true), "{t:?}");
    assert_eq!(t.fit("Ouais, ça me va — à ce soir !!! 😄"), "ouais, ca me va, a ce soir");
    let p = Tone::of(&s(&["Bonjour Madame, je vous envoie le dossier demain matin.", "Merci pour votre retour, c'est parfait."]), 1);
    assert!(!p.lower && !p.bare && p.tu == Some(false), "{p:?}");
    assert_eq!(p.fit("Merci, je le regarde ce soir."), "Merci, je le regarde ce soir.");
    // Un prénom ou un sigle seul garde sa forme.
    assert_eq!(t.fit("OK"), "OK");
    let kept = serde_json::to_string(&t).unwrap();
    assert!(!kept.contains("encore") && !kept.contains("marche"), "{kept}");
}
