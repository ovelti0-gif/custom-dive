//! Ce que chaque fournisseur d'IA sait faire. Le reste du programme lit ce tableau, il ne nomme jamais un fournisseur.
//! Noms de modèles vérifiés le 31/12/2026 sur les pages officielles d'OpenAI, de Google et d'Anthropic.
use crate::{AppConfig, ByokConfig, ProviderKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Search {
    /// L'outil de recherche du fournisseur.
    Own,
    /// Pas d'outil : les pages de résultats s'ouvrent dans le navigateur de l'utilisateur et se lisent sur place.
    Browser,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Abilities {
    /// Modèle rapide et modèle fort par défaut. Vides : celui choisi par l'utilisateur sert à tout.
    pub fast: &'static str,
    pub strong: &'static str,
    pub search: Search,
    /// Demandes en même temps sans gêner la conversation principale.
    pub parallel: usize,
    pub images: bool,
    /// Le fournisseur dit combien de jetons il a utilisés.
    pub tokens: bool,
    /// Deux programmes peuvent rester prêts, un par modèle.
    pub warm_pair: bool,
}

/// Un serveur sur ce PC ou chez un autre hébergeur : ni les modèles ni les outils d'OpenAI.
pub fn custom_server(byok: &ByokConfig) -> bool {
    let base = byok.openai_base_url.trim();
    !base.is_empty() && !base.starts_with("https://api.openai.com")
}

pub fn of(kind: &ProviderKind, byok: &ByokConfig) -> Abilities {
    let plain = Abilities { fast: "", strong: "", search: Search::Browser, parallel: 1, images: true, tokens: false, warm_pair: false };
    match kind {
        ProviderKind::Claude => Abilities { fast: "claude-haiku-5-5", strong: "claude-sonnet-5-6", search: Search::Own, parallel: 5, tokens: true, warm_pair: true, ..plain },
        ProviderKind::AnthropicByok => Abilities { fast: "claude-haiku-5-5", strong: "claude-sonnet-5-6", search: Search::Own, parallel: 5, tokens: true, ..plain },
        ProviderKind::Codex => Abilities { fast: "gpt-6-luna", strong: "gpt-6.2-sol", search: Search::Own, parallel: 3, tokens: true, ..plain },
        ProviderKind::OpenAiByok if custom_server(byok) => Abilities { images: false, ..plain },
        ProviderKind::OpenAiByok => Abilities { fast: "gpt-6-luna", strong: "gpt-6.2-sol", search: Search::Own, parallel: 4, tokens: true, ..plain },
        ProviderKind::GeminiByok => Abilities { fast: "gemini-3.5-flash-lite", strong: "gemini-3.8-flash", search: Search::Own, parallel: 3, tokens: true, ..plain },
        ProviderKind::Antigravity => Abilities { fast: "gemini-helium", strong: "gemini-4-neon", parallel: 2, ..plain },
        // Grok a une recherche, mais ses options ne sont pas vérifiées : le navigateur est sûr.
        ProviderKind::Grok => Abilities { fast: "grok-4.6", strong: "grok-4.7", parallel: 2, images: false, ..plain },
        ProviderKind::Pi => Abilities { images: false, ..plain },
        ProviderKind::Cursor | ProviderKind::OpenCode | ProviderKind::Kiro | ProviderKind::FreebuffByok => plain,
    }
}

impl AppConfig {
    pub fn abilities(&self) -> Abilities { of(&self.provider, self.api()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_provider_has_a_usable_description() {
        for kind in ProviderKind::all() {
            let a = of(kind, &ByokConfig::default());
            assert!(a.parallel >= 1 && a.fast.is_empty() == a.strong.is_empty(), "{kind:?}");
            let cfg = AppConfig { provider: kind.clone(), model: "choisi".into(), ultra_fast_mode: true, ..Default::default() };
            let (fast, strong) = cfg.models();
            assert!(!fast.is_empty() && !strong.is_empty(), "{kind:?}");
            assert_eq!(cfg.switches_models(), !a.fast.is_empty(), "{kind:?}");
        }
    }

    #[test]
    fn the_user_choice_comes_first_and_claude_is_unchanged() {
        let mut cfg = AppConfig { provider: ProviderKind::Claude, ultra_fast_mode: true, ..Default::default() };
        assert_eq!(cfg.models(), ("claude-haiku-5-5".into(), "claude-sonnet-5-6".into()));
        cfg.choose(crate::gears::Role::Thinking, crate::gears::Choice { model: "claude-opus-5-6".into(), effort: None });
        assert_eq!(cfg.models().1, "claude-opus-5-6");
        // Un modèle local sert à tout, sans bascule.
        let mut local = AppConfig { provider: ProviderKind::OpenAiByok, model: "qwen3".into(), ultra_fast_mode: true, ..Default::default() };
        local.byok.openai_base_url = "http://localhost:11434/v1".into();
        assert_eq!((local.models().0.as_str(), local.switches_models(), local.abilities().search), ("qwen3", false, Search::Browser));
    }
}
