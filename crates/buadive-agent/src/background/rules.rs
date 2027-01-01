//! Ce qui a le droit d'être regardé, et à quoi se reconnaît chaque IA. Des données : un bouton renommé se corrige ici.
use super::state::Look;
use buadive_uia::Glance;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ai { ChatGpt, Claude, Gemini }
impl Ai {
    pub const ALL: [Ai; 3] = [Ai::ChatGpt, Ai::Claude, Ai::Gemini];
    pub fn name(self) -> &'static str { match self { Self::ChatGpt => "ChatGPT", Self::Claude => "Claude", Self::Gemini => "Gemini" } }
    fn hosts(self) -> &'static [&'static str] { match self { Self::ChatGpt => &["chatgpt.com", "chat.openai.com"], Self::Claude => &["claude.ai"], Self::Gemini => &["gemini.google.com"] } }
    /// L'IA d'une adresse. L'hôte entier : « chatgpt.com.exemple.net » n'est pas ChatGPT.
    pub fn at(address: &str) -> Option<Self> {
        let host = address.split_once("://").map_or(address, |a| a.1).split(['/', '?', '#', ':']).next().unwrap_or("").trim_start_matches("www.").to_lowercase();
        Self::ALL.into_iter().find(|a| a.hosts().contains(&host.as_str()))
    }
    /// L'appli de bureau.
    pub fn app(program: &str) -> Option<Self> { match program { "claude" => Some(Self::Claude), "chatgpt" => Some(Self::ChatGpt), _ => None } }
}

/// Le bouton qui arrête la réponse. ChatGPT et Claude : noms déjà utilisés. Gemini : à vérifier sur un vrai PC.
pub const STOP: &[&str] = &["arrêter", "arrêter la génération", "arrêter de générer", "arrêter la réponse", "arrêter le streaming", "interrompre", "interrompre la réponse", "stop", "stop generating", "stop response", "stop streaming", "stop answering"];
/// Sous chaque réponse finie.
pub const COPY: &[&str] = &["copier", "copier la réponse", "copier le message", "copier la réponse dans le presse-papiers", "copy", "copy response", "copy message", "copy turn", "télécharger cette image", "download this image", "download image", "télécharger l'image"];
/// Claude attend un accord.
pub const ASKS: &[&str] = &["autoriser une fois", "toujours autoriser", "autoriser pour cette conversation", "allow once", "always allow", "allow for this chat", "allow for this task"];
pub const COMPOSER: &[&str] = &["demander à chatgpt", "ask chatgpt", "message chatgpt", "envoyer un message", "poser une question", "posez une question", "ask anything", "écrivez votre", "write your prompt", "écrire à claude", "écrivez à claude", "message claude", "reply to claude", "répondre à claude", "comment puis-je", "how can i help", "saisissez", "enter a prompt", "demander à gemini", "ask gemini"];

/// Tous les noms de boutons que la lecture a le droit de rendre. Le reste de la page ne sort jamais du fil d'accessibilité.
pub fn known() -> Vec<String> { STOP.iter().chain(COPY).chain(ASKS).map(|s| s.to_string()).collect() }

pub fn look(g: &Glance) -> Look {
    let has = |list: &[&str]| g.buttons.iter().any(|b| list.contains(&b.as_str()));
    Look { stop: has(STOP), composer: g.writable || g.fields.iter().any(|f| COMPOSER.iter().any(|c| f.contains(c))), answers: g.buttons.iter().filter(|b| COPY.contains(&b.as_str())).count(), asks: has(ASKS), progress: g.progress.or_else(|| percent(&g.title)) }
}
/// « 45 % - Export » : beaucoup d'applis mettent leur avancement dans le titre.
pub fn percent(title: &str) -> Option<f32> {
    let at = title.find('%')?;
    let n: String = title[..at].trim_end().chars().rev().take_while(|c| c.is_ascii_digit() || matches!(c, ',' | '.')).collect::<Vec<_>>().into_iter().rev().collect();
    n.replace(',', ".").parse().ok().filter(|p| (0.0..=100.).contains(p))
}

/// Une fenêtre de navigation privée ne se regarde pas.
fn private(title: &str) -> bool { let t = title.to_lowercase(); ["navigation privée", "inprivate", "incognito", "private browsing", "(privé)", "(private)", "fenêtre privée"].iter().any(|w| t.contains(w)) }

/// Vaut avant toute lecture : gestionnaires de mots de passe, banques, applis interdites par l'utilisateur, messageries.
pub fn allowed(program: &str, title: &str, excluded: impl Fn(&str, &str) -> bool) -> bool {
    const TALK: &[&str] = &["discord", "whatsapp", "telegram", "signal", "messenger", "slack", "teams", "ms-teams", "outlook", "olk", "thunderbird", "skype"];
    let p = program.to_lowercase();
    !private(title) && !buadive_core::privacy::is_keeper(&p, title) && !TALK.iter().any(|t| p == *t) && buadive_core::zones::window(&p, title).is_ok() && !excluded(&p, title)
}
pub fn browser(program: &str) -> bool { buadive_uia::is_browser_process(&format!("{program}.exe")) }

/// Réglages : seulement des noms d'applis ou de sites, jamais un titre ni un texte.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choices { pub eteint: bool, pub muets: Vec<String> }
impl Choices {
    fn path() -> std::path::PathBuf { buadive_core::AppConfig::config_path().with_file_name("surveillance.json") }
    pub fn load() -> Self { std::fs::read_to_string(Self::path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default() }
    pub fn save(&self) -> bool { serde_json::to_string_pretty(self).is_ok_and(|s| buadive_core::daily::routines::write(&Self::path(), &s).is_ok()) }
    pub fn silent(&self, name: &str) -> bool { self.muets.iter().any(|m| m.eq_ignore_ascii_case(name)) }
    pub fn mute(&mut self, name: &str, on: bool) { self.muets.retain(|m| !m.eq_ignore_ascii_case(name)); if on { self.muets.push(name.into()); } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_real_sites_are_recognised() {
        for (a, w) in [("https://chatgpt.com/c/42", Some(Ai::ChatGpt)), ("claude.ai/new", Some(Ai::Claude)), ("gemini.google.com/app", Some(Ai::Gemini)), ("https://www.chatgpt.com", Some(Ai::ChatGpt)), ("chatgpt.com.exemple.net/x", None), ("https://exemple.net/?u=claude.ai", None), ("mail.google.com", None), ("", None)] { assert_eq!(Ai::at(a), w, "{a}"); }
    }
    #[test]
    fn private_places_are_never_looked_at() {
        let no = |_: &str, _: &str| false;
        assert!(allowed("opera", "Recette - Opera", no));
        for (p, t) in [("opera", "ChatGPT - Opera (navigation privée)"), ("msedge", "ChatGPT - [InPrivate]"), ("bitwarden", "Coffre"), ("discord", "#général"), ("outlook", "Boîte de réception"), ("chrome", "Mots de passe - Google Chrome")] { assert!(!allowed(p, t, no), "{p} {t}"); }
        assert!(!allowed("opera", "Ma banque", |_, t| t.contains("banque")));
    }
    #[test]
    fn a_percentage_in_the_title_is_progress() {
        for (t, w) in [("45 % - Export", Some(45.)), ("Rendu 99,5% terminé", Some(99.5)), ("Vidéo.mp4", None), ("100% coton", Some(100.)), ("% de rien", None), ("250%", None)] { assert_eq!(percent(t), w, "{t}"); }
    }
}
