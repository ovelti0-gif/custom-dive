//! Le mode auto : un modèle pour les demandes simples, un autre quand il faut réfléchir.
//! L'utilisateur choisit les deux, avec leur niveau de réflexion, pour chaque IA. Sans choix, ceux conseillés servent.
use crate::{abilities, AppConfig, ReasoningEffort};
use serde::{Deserialize, Serialize};

/// Un choix enregistré. Vide : le modèle conseillé, le niveau de réflexion général.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    #[serde(default)] pub model: String,
    #[serde(default)] pub effort: Option<ReasoningEffort>,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pair { #[serde(default)] pub fast: Choice, #[serde(default)] pub hard: Choice }

/// Ce qui sert vraiment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gear { pub model: String, pub effort: ReasoningEffort }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role { Simple, Thinking }

impl AppConfig {
    /// Une paire par IA. Un serveur à soi a la sienne : ses modèles n'ont rien à voir avec ceux d'OpenAI.
    fn pair_key(&self) -> String {
        let api = self.api();
        if self.provider == crate::ProviderKind::OpenAiByok && abilities::custom_server(api) { format!("{}@{}", self.provider.id(), api.openai_base_url.trim().trim_end_matches('/')) } else { self.provider.id().into() }
    }
    pub fn pair(&self) -> Pair { self.auto_pairs.get(&self.pair_key()).cloned().unwrap_or_default() }
    pub fn choice(&self, role: Role) -> Choice { let p = self.pair(); if role == Role::Simple { p.fast } else { p.hard } }
    pub fn choose(&mut self, role: Role, choice: Choice) {
        let key = self.pair_key();
        let mut pair = self.pair();
        let choice = Choice { model: choice.model.trim().into(), ..choice };
        if role == Role::Simple { pair.fast = choice } else { pair.hard = choice }
        if pair == Pair::default() { self.auto_pairs.remove(&key); } else { self.auto_pairs.insert(key, pair); }
    }
    pub fn forget_choices(&mut self) { let key = self.pair_key(); self.auto_pairs.remove(&key); }

    /// Le modèle conseillé pour ce rôle, sinon le modèle principal.
    pub fn advised(&self, role: Role) -> String {
        let a = self.abilities();
        let usual = if role == Role::Simple { a.fast } else { a.strong };
        if usual.is_empty() { self.model.trim().into() } else { usual.into() }
    }
    pub fn gear(&self, role: Role) -> Gear {
        let c = self.choice(role);
        Gear { model: if c.model.trim().is_empty() { self.advised(role) } else { c.model.trim().into() }, effort: c.effort.unwrap_or(self.reasoning_effort) }
    }
    /// (rapide, fort) : le choix de l'utilisateur, sinon celui conseillé, sinon son modèle unique.
    pub fn models(&self) -> (String, String) { (self.gear(Role::Simple).model, self.gear(Role::Thinking).model) }

    /// Mode auto : deux réglages différents. Une clé Gemini gratuite garde sa propre règle.
    pub fn switches_models(&self) -> bool {
        if !self.ultra_fast_mode || self.saves_model_requests() { return false; }
        let fast = self.gear(Role::Simple);
        !fast.model.is_empty() && fast != self.gear(Role::Thinking)
    }
    /// Les réglages d'une demande simple : ceux qui servent au départ, et à tenir prêts. À ne pas enregistrer.
    pub fn for_simple(&self) -> Self {
        if !self.switches_models() { return self.clone(); }
        let g = self.gear(Role::Simple);
        Self { model: g.model, reasoning_effort: g.effort, ..self.clone() }
    }
    /// L'IA refuse un modèle : qui prend sa place pour cette demande. Le choix enregistré ne change pas.
    pub fn stand_in(&self, role: Role, refused: &[String]) -> Option<Gear> {
        let other = if role == Role::Simple { Role::Thinking } else { Role::Simple };
        [self.advised(role), self.gear(other).model, self.advised(other), self.model.trim().to_string()].into_iter()
            .find(|m| !m.is_empty() && !refused.contains(m))
            .map(|model| Gear { model, effort: self.gear(role).effort })
    }

    /// « Haiku 5.5 » : sans la marque quand le nom suffit.
    pub fn short_model(id: &str) -> String {
        // « gpt-6.2-sol » : « GPT-6.2 Sol ». Un nom avec un éditeur ou une taille reste tel quel.
        let n = if id.contains(['/', ':']) { id.to_string() } else if id.starts_with("claude-") || id.starts_with("gemini-") { Self::model_name(id) } else { String::new() };
        let n = if n.is_empty() || n == n.to_lowercase() && !id.contains(['/', ':']) { id.trim_start_matches("gemini-").split('-').map(|w| if w == "gpt" { "GPT".into() } else { let mut c = w.chars(); c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect::<String>()) }).collect::<Vec<_>>().join(" ").replace("GPT ", "GPT-") } else { n };
        n.strip_prefix("Claude ").or_else(|| n.strip_prefix("Gemini ")).map(str::to_string).unwrap_or(n)
    }
    /// Ce qui sert, en une phrase, avec les vrais noms.
    pub fn auto_line(&self) -> String { self.auto_line_in(!crate::persona::english()) }
    /// Dans une langue donnée : celle de l'interface dans les réglages, celle de l'utilisateur à la voix.
    pub fn auto_line_in(&self, french: bool) -> String {
        let say = |fr: String, en: String| if french { fr } else { en };
        let (a, b) = (self.gear(Role::Simple), self.gear(Role::Thinking));
        let (x, y) = (Self::short_model(&a.model), Self::short_model(&b.model));
        if self.saves_model_requests() { return say("Clé Gemini gratuite : un seul modèle, pour économiser tes demandes.".into(), "Free Gemini key: a single model, to save your requests.".into()); }
        if a == b { return say(format!("{x} pour tout. Choisis deux modèles différents pour qu’il passe de l’un à l’autre."), format!("{x} for everything. Choose two different models so it can switch between them.")); }
        if a.model == b.model { return say(format!("{x} pour tout, avec plus de réflexion quand il le faut."), format!("{x} for everything, thinking harder when needed.")); }
        say(format!("{x} pour les demandes simples, {y} quand il faut réfléchir ou quand ça bloque."), format!("{x} for simple requests, {y} for thinking or when it gets stuck."))
    }
}

// ------------------------------------------------------------- à la voix

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoOrder { Set { simple: Option<ShortName>, thinking: Option<ShortName> }, Advised }

const SIMPLE: &[&str] = &["pour les trucs simples", "pour les choses simples", "pour les demandes simples", "pour les taches simples", "pour les questions simples", "pour les trucs faciles", "pour les choses faciles", "pour les trucs rapides", "pour le simple", "pour ce qui est simple", "quand c est simple", "quand c est facile", "pour des trucs simples", "for simple things", "for simple stuff", "for simple requests", "for simple tasks", "for easy things", "for easy stuff", "when it s simple", "when it is simple"];
const THINK: &[&str] = &["pour reflechir", "pour la reflexion", "pour les reflexions", "quand il faut reflechir", "quand faut reflechir", "quand tu dois reflechir", "quand tu reflechis", "pour le reste", "pour les trucs compliques", "pour les choses compliquees", "pour les demandes compliquees", "pour les taches compliquees", "pour les trucs difficiles", "pour les trucs durs", "pour les choses difficiles", "quand c est complique", "quand c est difficile", "quand ca bloque", "for thinking", "for hard things", "for hard stuff", "for complex things", "for complex tasks", "for the rest", "when you have to think", "when it s hard", "when it is hard", "when it gets hard"];
const EMPTY: &[&str] = &["utilise", "utiliser", "utilises", "prends", "prend", "prendre", "mets", "met", "mettre", "choisis", "passe", "passer", "sers", "toi", "de", "du", "sur", "avec", "le", "la", "les", "modele", "et", "puis", "aussi", "alors", "hey", "ok", "bon", "tu", "peux", "je", "veux", "que", "voudrais", "euh", "stp", "s", "il", "te", "plait", "maintenant", "plutot", "a", "place", "en", "mode", "auto", "use", "take", "set", "pick", "switch", "to", "the", "model", "and", "then", "please", "can", "you", "i", "want", "with", "now", "so", "merci", "thanks"];
/// Un mot qui dit bien qu'on parle d'un modèle, pas d'une appli.
const FAMILIES: &[&str] = &["haiku", "sonnet", "opus", "fable", "claude", "gpt", "luna", "sol", "terra", "astra", "gemini", "flash", "helium", "neon", "carbon", "hydrogen", "grok", "deepseek", "qwen", "llama", "mistral", "gemma", "pickle", "orchestrator"];

fn words(raw: &str) -> String { crate::french::fold(raw).split(|c: char| !c.is_alphanumeric() && c != '.').map(|w| w.trim_matches('.')).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ") }
fn known(word: &str) -> bool { let s = sound(word); FAMILIES.iter().any(|f| *f == word || (word.len() > 3 && sound(f) == s)) }

/// La première tournure trouvée : où elle commence, où elle finit, et son rôle.
fn cue(text: &str, from: usize) -> Option<(usize, usize, Role)> {
    let padded = format!("{text} ");
    [(SIMPLE, Role::Simple), (THINK, Role::Thinking)].into_iter().flat_map(|(l, r)| l.iter().map(move |p| (*p, r)))
        .filter_map(|(p, r)| padded[from..].match_indices(&format!("{p} ")).map(|(i, _)| i + from).find(|i| *i == 0 || padded.as_bytes()[i - 1] == b' ').map(|i| (i, i + p.len(), r)))
        .min_by_key(|c| (c.0, usize::MAX - c.1))
}

/// Le nom qui reste une fois les petits mots enlevés. `Err` : autre chose est demandé.
fn name_in(part: &str) -> Result<Option<ShortName>, ()> {
    let kept: Vec<&str> = part.split(' ').filter(|w| !w.is_empty() && !EMPTY.contains(w)).collect();
    if kept.is_empty() { return Ok(None); }
    if kept.len() > 5 || !kept.iter().any(|w| known(w)) { return Err(()); }
    ShortName::new(&kept.join(" ")).map(Some).ok_or(())
}

/// « Pour les trucs simples utilise Sonnet, pour réfléchir utilise Opus », dans les deux ordres.
pub fn parse(raw: &str) -> Option<AutoOrder> {
    let mut text = words(raw);
    // Son propre nom devant n'est pas un modèle.
    for n in [crate::persona::name(), "Sky".into()] { if let Some(rest) = text.strip_prefix(&format!("{} ", words(&n))) { text = rest.to_string(); } }
    let text = text.as_str();
    if ["remets", "remet", "reprends", "utilise", "restore", "reset", "use"].iter().any(|v| text.split(' ').any(|w| w == *v))
        && ["modeles conseilles", "choix conseilles", "modeles recommandes", "modeles par defaut", "recommended models", "default models"].iter().any(|o| text.contains(o)) && text.split(' ').count() <= 9 { return Some(AutoOrder::Advised); }
    let mut cues = Vec::new();
    let mut from = 0;
    while let Some(c) = cue(text, from) { cues.push(c); from = c.1; if from >= text.len() { break; } }
    if cues.is_empty() || cues.len() > 2 || (cues.len() == 2 && cues[0].2 == cues[1].2) { return None; }
    let before = name_in(&text[..cues[0].0]).ok()?;
    let mut found = [None, None];
    for (i, c) in cues.iter().enumerate() {
        // Le nom est toujours du même côté : après la tournure, ou avant elle.
        let part = if before.is_some() { &text[if i == 0 { 0 } else { cues[i - 1].1 }..c.0] } else { &text[c.1..cues.get(i + 1).map_or(text.len(), |n| n.0)] };
        found[(c.2 == Role::Thinking) as usize] = Some(name_in(part).ok()??);
    }
    if before.is_some() && name_in(&text[cues[cues.len() - 1].1..]).ok()?.is_some() { return None; }
    Some(AutoOrder::Set { simple: found[0], thinking: found[1] })
}
/// La phrase en cours parle déjà du choix des modèles : attendre sa fin.
pub fn may_become(raw: &str) -> bool { cue(&words(raw), 0).is_some() }

/// Le modèle de la liste dont le nom colle le mieux à ce qui a été dit. `models` : (identifiant, nom).
pub fn find<'a>(said: &str, models: &'a [(String, String)]) -> Option<&'a (String, String)> {
    let cut = |s: &str| -> Vec<String> { crate::french::fold(s).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect() };
    let same = |a: &str, b: &str| a == b || (a.len() > 2 && b.len() > 2 && !a.starts_with(|c: char| c.is_ascii_digit()) && sound(a).trim_end_matches('t') == sound(b).trim_end_matches('t'));
    // « sonnette » pour « sonnet » : lettres doubles et « e » final ne comptent pas.
    let bare = |w: &str| { let mut o = String::new(); for c in w.trim_end_matches('e').chars() { if !o.ends_with(c) { o.push(c); } } o };
    let same = |a: &str, b: &str| same(a, b) || (a.len() > 3 && bare(a) == bare(b));
    let said: Vec<String> = cut(said).into_iter().filter(|w| w != "point").collect();
    if said.is_empty() { return None; }
    if let Some(exact) = models.iter().find(|m| cut(&m.0) == said || cut(&m.1) == said) { return Some(exact); }
    models.iter().enumerate().filter_map(|(i, m)| {
        // Chaque mot dit compte une fois : « 5.5 » n'est pas « 5.6 ».
        let fits = |name: &str| { let mut left = cut(name); said.iter().all(|s| left.iter().position(|n| same(s, n)).map(|i| left.remove(i)).is_some()) };
        (fits(&m.1) || fits(&m.0)).then(|| (cut(&m.1).len().saturating_sub(said.len()), i, m))
    }).min_by_key(|x| (x.0, x.1)).map(|x| x.2)
}

/// Un nom dans un ordre : une petite valeur qui se copie.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ShortName { len: u8, bytes: [u8; 48] }
impl ShortName {
    pub fn new(name: &str) -> Option<Self> {
        let mut bytes = [0; 48];
        bytes.get_mut(..name.len())?.copy_from_slice(name.as_bytes());
        Some(Self { len: name.len() as u8, bytes })
    }
    pub fn as_str(&self) -> &str { std::str::from_utf8(&self.bytes[..self.len as usize]).unwrap_or_default() }
}
impl std::fmt::Debug for ShortName { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "{:?}", self.as_str()) } }

/// Le son d'un mot ou de deux, à la française : « Sonnet » et « sonnait » donnent la même suite.
fn sound(text: &str) -> String { crate::french::fold(text).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(sound_of).collect() }

fn sound_of(word: &str) -> String {
    if matches!(word, "et" | "est" | "ait") { return "e".into(); }
    let mut w = word.to_owned();
    // Lettres muettes à la fin : « maillots », « laine », « nat ».
    if w.len() > 2 && w.ends_with(['s', 'x', 't', 'd', 'z', 'h']) && !w.ends_with("ch") && !w.ends_with("sh") && !w.ends_with("ph") { w.pop(); }
    if w.len() > 3 && w.ends_with('e') { w.pop(); }
    // Le son « y » entre deux voyelles : « maillot », « Mayo ».
    w = w.replace("aill", "a1").replace("eill", "e1").replace("ouill", "ou1");
    for v in ["a", "e", "o", "u"] { for (a, b) in [("ay", "a1"), ("aiy", "a1"), ("ahy", "a1"), ("ai", "a1"), ("oy", "o1")] { w = w.replace(&format!("{a}{v}"), &format!("{b}{v}")); } }
    for (from, to) in [
        ("eau", "o"), ("au", "o"), ("ou", "U"), ("oi", "wa"), ("tch", "C"), ("sch", "S"), ("sh", "S"), ("ch", "S"), ("ph", "f"), ("th", "t"), ("gn", "N"), ("qu", "k"), ("ck", "k"), ("gu", "g"),
        ("ain", "E"), ("ein", "E"), ("ai", "e"), ("ei", "e"), ("oo", "U"), ("ee", "i"), ("y", "i"), ("ce", "se"), ("ci", "si"), ("ge", "je"), ("gi", "ji"), ("c", "k"), ("q", "k"), ("x", "ks"), ("wa", "Wa"), ("w", "v"), ("h", ""), ("1", "i"),
    ] { w = w.replace(from, to); }
    let mut out = String::new();
    for c in w.chars() { if !out.ends_with(c) { out.push(c); } }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ProviderKind;

    fn auto(kind: ProviderKind, model: &str) -> AppConfig { AppConfig { provider: kind, model: model.into(), ultra_fast_mode: true, ..Default::default() } }
    fn pick(model: &str) -> Choice { Choice { model: model.into(), effort: None } }

    #[test]
    fn each_ai_keeps_its_own_pair() {
        let mut c = auto(ProviderKind::Claude, "claude-sonnet-5-6");
        c.choose(Role::Simple, pick("claude-sonnet-5-6"));
        c.choose(Role::Thinking, Choice { model: "claude-opus-5-6".into(), effort: Some(ReasoningEffort::High) });
        c.provider = ProviderKind::Antigravity;
        assert_eq!(c.models(), ("gemini-helium".into(), "gemini-4-neon".into()));
        c.choose(Role::Thinking, pick("gemini-4-carbon"));
        c.provider = ProviderKind::Grok;
        assert_eq!(c.models(), ("grok-4.6".into(), "grok-4.7".into()));
        c.provider = ProviderKind::Claude;
        assert_eq!((c.models(), c.gear(Role::Thinking).effort), (("claude-sonnet-5-6".into(), "claude-opus-5-6".into()), ReasoningEffort::High));
        c.provider = ProviderKind::Antigravity;
        assert_eq!(c.models().1, "gemini-4-carbon");
        // Le tout survit à l'enregistrement, et un serveur à soi a sa propre paire.
        let mut c: AppConfig = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(c.models().1, "gemini-4-carbon");
        c.provider = ProviderKind::OpenAiByok;
        c.choose(Role::Thinking, pick("gpt-6.3-astra"));
        c.byok.openai_base_url = "http://localhost:11434/v1".into();
        c.model = "qwen3:8b".into();
        assert_eq!((c.models(), c.switches_models()), (("qwen3:8b".into(), "qwen3:8b".into()), false));
        c.choose(Role::Thinking, pick("qwen3:32b"));
        assert!(c.switches_models());
        c.byok.openai_base_url.clear();
        assert_eq!(c.models().1, "gpt-6.3-astra");
        c.forget_choices();
        assert_eq!(c.models(), ("gpt-6-luna".into(), "gpt-6.2-sol".into()));
    }

    #[test]
    fn the_sentence_names_the_models_really_used() {
        let mut c = auto(ProviderKind::Claude, "claude-sonnet-5-6");
        c.choose(Role::Simple, pick("claude-sonnet-5-6"));
        c.choose(Role::Thinking, pick("claude-opus-5-6"));
        assert_eq!(c.auto_line(), "Sonnet 5.6 pour les demandes simples, Opus 5.6 quand il faut réfléchir ou quand ça bloque.");
        for kind in ProviderKind::all() {
            let c = auto(kind.clone(), "mon-modele");
            if !matches!(kind, ProviderKind::Claude | ProviderKind::AnthropicByok) { let l = c.auto_line(); assert!(!l.contains("Haiku") && !l.contains("Sonnet"), "{l}"); }
        }
    }

    #[test]
    fn the_same_model_can_think_more() {
        let mut c = auto(ProviderKind::Cursor, "auto");
        assert!(!c.switches_models());
        c.choose(Role::Thinking, Choice { model: String::new(), effort: Some(ReasoningEffort::High) });
        assert!(c.switches_models() && c.for_simple().model == "auto");
        // La copie qui sert au départ prend le modèle rapide sans toucher au modèle principal.
        let c = auto(ProviderKind::Claude, "claude-opus-5-6");
        assert_eq!((c.for_simple().model.as_str(), c.model.as_str()), ("claude-haiku-5-5", "claude-opus-5-6"));
    }

    #[test]
    fn a_refused_model_is_replaced_by_the_advised_one_only_for_now() {
        let mut c = auto(ProviderKind::Claude, "claude-sonnet-5-6");
        c.choose(Role::Thinking, pick("claude-opus-9"));
        let before = c.pair();
        assert_eq!(c.stand_in(Role::Thinking, &["claude-opus-9".into()]).unwrap().model, "claude-sonnet-5-6");
        assert_eq!(c.stand_in(Role::Thinking, &["claude-opus-9".into(), "claude-sonnet-5-6".into()]).unwrap().model, "claude-haiku-5-5");
        assert_eq!(c.pair(), before);
        let mut local = auto(ProviderKind::OpenAiByok, "qwen3:8b");
        local.byok.openai_base_url = "http://localhost:11434/v1".into();
        assert_eq!(local.stand_in(Role::Simple, &["qwen3:8b".into()]), None);
    }

    #[test]
    fn chosen_by_voice_in_both_orders() {
        let get = |t: &str| match parse(t) { Some(AutoOrder::Set { simple, thinking }) => Some((simple.map(|n| n.as_str().to_string()), thinking.map(|n| n.as_str().to_string()))), _ => None };
        let some = |a: &str, b: &str| Some(((!a.is_empty()).then(|| a.to_string()), (!b.is_empty()).then(|| b.to_string())));
        for (text, want) in [
            ("Pour les trucs simples utilise Sonnet, pour réfléchir utilise Opus.", some("sonnet", "opus")),
            ("Sky, pour les trucs simples prends Sonnet et pour réfléchir Opus", some("sonnet", "opus")),
            ("Utilise Sonnet pour les trucs simples et Opus pour réfléchir", some("sonnet", "opus")),
            ("Quand il faut réfléchir, mets Gemini Carbon s'il te plaît", some("", "gemini carbon")),
            ("Pour les demandes simples, tu peux utiliser GPT 6 Luna", some("gpt 6 luna", "")),
            ("Use Haiku for simple stuff and Opus 5.6 for thinking", some("haiku", "opus 5.6")),
            ("For simple things use Grok 4.6, for the rest use Grok 4.7", some("grok 4.6", "grok 4.7")),
        ] { assert_eq!(get(text), want, "{text}"); assert!(may_become(text), "{text}"); }
        assert_eq!(parse("Remets les modèles conseillés"), Some(AutoOrder::Advised));
        for text in ["Pour les trucs simples utilise Excel", "Pour réfléchir j'ai besoin de calme", "Ouvre Sonnet", "Mets de la musique pour réfléchir", "Écris un sonnet pour les trucs simples de la vie", "Utilise Opus", "Pour le reste on verra demain"] { assert_eq!(parse(text), None, "{text}"); }
    }

    #[test]
    fn the_said_name_finds_the_closest_and_newest_model() {
        let l = |v: &[(&str, &str)]| -> Vec<(String, String)> { v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect() };
        let claude = l(&[("claude-opus-5-6", "Claude Opus 5.6"), ("claude-sonnet-5-6", "Claude Sonnet 5.6"), ("claude-haiku-5-5", "Claude Haiku 5.5"), ("claude-opus-5-5", "Claude Opus 5.5")]);
        let google = l(&[("gemini-3.5-flash-lite", "Gemini 3.5 Flash-Lite"), ("gemini-helium", "Gemini Helium"), ("gemini-3.8-flash", "Gemini 3.8 Flash")]);
        for (said, list, want) in [("opus", &claude, "claude-opus-5-6"), ("opus 5.5", &claude, "claude-opus-5-5"), ("haïku", &claude, "claude-haiku-5-5"), ("sonnette", &claude, "claude-sonnet-5-6"), ("flash", &google, "gemini-3.8-flash"), ("gemini flash lite", &google, "gemini-3.5-flash-lite")] {
            assert_eq!(find(said, list).map(|m| m.0.as_str()), Some(want), "{said}");
        }
        for gone in ["carbon", "opus"] { assert_eq!(find(gone, &google), None, "{gone}"); }
    }
}
