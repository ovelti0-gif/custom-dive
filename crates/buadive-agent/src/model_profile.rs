//! Dive 3 Phase 4 cache-safe per-model prompt profiles and opt-in 1-turn stuck escalation.
//!
//! Keeps the shared `SYSTEM_PROMPT` prefix byte-for-byte identical across turns so Anthropic /
//! OpenAI / Gemini prompt caches stay hot, while appending at most a concise (<= 220 token)
//! family addendum tuned for cheap low-reasoning models (`GPT-6 Luna Low`, `Gemini Helium Low`,
//! `Claude Haiku`, and local VLMs like `Qwen3-VL`).

use buadive_core::{ProviderKind, ReasoningEffort};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelFamily {
    Gpt6LunaLow,
    GeminiHeliumLow,
    ClaudeHaiku,
    LocalVlm,
    Standard,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelPromptProfile {
    pub family: ModelFamily,
    pub label: &'static str,
    pub prefer_set_of_mark: bool,
    pub addendum: &'static str,
}

impl ModelPromptProfile {
    pub fn for_model(provider: &ProviderKind, model: &str, effort: ReasoningEffort) -> Self {
        let m = model.trim().to_ascii_lowercase();
        let is_low = matches!(effort, ReasoningEffort::None | ReasoningEffort::Low);

        if m.contains("luna") || (matches!(provider, ProviderKind::Codex | ProviderKind::OpenAiByok) && is_low && (m.contains("mini") || m.contains("nano") || m.contains("gpt-6"))) {
            return Self {
                family: ModelFamily::Gpt6LunaLow,
                label: "GPT-6 Luna Low",
                prefer_set_of_mark: true,
                addendum: "\n[PROFILE: GPT-6 LUNA LOW]\n- Prefer compact multi-step JSON batches for deterministic clicks/typing; attach optional `expect_text`/`expect_window` checks after risky clicks so failures stop immediately.\n- When asked to click, type, or operate an app on screen, ALWAYS emit the actual tool actions first — NEVER answer from mental math or claim done without executing the requested UI actions.\n- For visual fallbacks, pick numbered Set-of-Mark badges (`click {\"number\":7}`) or exact UIA IDs instead of estimating pixels.\n- Keep `thought` <= 12 words (or omit on trivial clicks/games).",
            };
        }

        if m.contains("helium") || (matches!(provider, ProviderKind::Antigravity | ProviderKind::GeminiByok) && is_low && m.contains("flash")) {
            return Self {
                family: ModelFamily::GeminiHeliumLow,
                label: "Gemini Helium Low",
                prefer_set_of_mark: true,
                addendum: "\n[PROFILE: GEMINI HELIUM LOW]\n- Output strictly ONE raw JSON object with valid double-quoted keys (no markdown fences, no commentary).\n- Always read `LAYER: Dialog/Sheet/Menu` nodes FIRST before touching underlying window controls.\n- Never repeat a failed click ID; use Set-of-Mark badge numbers (`click {\"number\":N}`) or `screenshot {\"resolution\":\"360p\",\"som\":true}` if a control is missing.",
            };
        }

        if m.contains("haiku") || (matches!(provider, ProviderKind::Claude | ProviderKind::AnthropicByok) && is_low) {
            return Self {
                family: ModelFamily::ClaudeHaiku,
                label: "Claude Haiku / Low",
                prefer_set_of_mark: true,
                addendum: "\n[PROFILE: CLAUDE HAIKU]\n- Keep plans crisp and batched; rely on live UIA IDs and Set-of-Mark badge numbers rather than coordinate math.\n- Stop and report truthfully if a control is missing or protected.",
            };
        }

        if m.contains("qwen") || m.contains("llava") || m.contains("internvl") || m.contains("local") || m.contains("ollama") {
            return Self {
                family: ModelFamily::LocalVlm,
                label: "Local VLM",
                prefer_set_of_mark: true,
                addendum: "\n[PROFILE: LOCAL VLM]\n- Emit ONE short JSON action object only. Prefer UIA `id` or Set-of-Mark `number` (`{\"tool\":\"click\",\"args\":{\"number\":3}}`) over raw x/y guesses.",
            };
        }

        Self {
            family: ModelFamily::Standard,
            label: "Standard",
            prefer_set_of_mark: false,
            addendum: "",
        }
    }

    /// Appends the model-specific addendum strictly AFTER the shared `base_prompt` so
    /// prefix-based KV/prompt caches remain 100% intact.
    pub fn build_system_prompt(&self, base_prompt: &str) -> String {
        if self.addendum.is_empty() {
            base_prompt.to_string()
        } else {
            let mut out = String::with_capacity(base_prompt.len() + self.addendum.len());
            out.push_str(base_prompt);
            out.push_str(self.addendum);
            out
        }
    }
}

/// Long requests, and those about tables, summaries or comparisons, need a plan. Short commands don't.
pub fn complex_task(goal: &str) -> bool {
    const LONG: usize = 15;
    const KINDS: &[&str] = &[
        "spreadsheet", "summary", "summarize", "compare", "analyze", "analyse", "presentation", "organize",
    ];
    let goal = goal.to_lowercase();
    goal.split_whitespace().count() >= LONG
        || goal.split(|c: char| !c.is_alphanumeric()).any(|word| KINDS.contains(&word))
}

/// Mots entiers (ou débuts, avec `*`) qui demandent de composer, de juger ou d'engager l'utilisateur.
/// Des mots entiers : « maison », « appelle » ou « machine » ne suffisent plus à réveiller le modèle fort.
const HARD: &[&str] = &[
    // Composer
    "redig*", "ecris*", "ecrire", "poeme", "lettre", "mail", "mails", "email", "article", "histoire", "scenario", "resum*", "expliqu*", "tradui*", "corrig*", "code", "programme", "script", "presentation", "rapport", "write", "draft", "summar*", "explain*", "translat*",
    // Juger, chercher, comparer
    "compar*", "analys*", "meilleur*", "conseil*", "pourquoi", "comment", "organis*", "trie", "trier", "range", "tableau", "excel", "remplis*", "compare", "best", "organize", "why", "how",
    // Répondre ou agir à la place de l'utilisateur
    "repond*", "envoie*", "envoyer", "message", "messages", "commentaire*", "supprim*", "achet*", "acheter", "commande", "reserv*", "reply", "send", "delete", "buy", "order", "comment",
    // Jouer, tester
    "joue", "jouer", "jeu", "partie", "echiquier", "echecs", "benchmark", "test", "teste", "game", "chess",
    // Actualité et tableaux
    "actu", "actus", "actualite*", "news", "futur", "tweets",
];
const HARD_PHRASES: &[&str] = &["le point sur", "en 4", "en quatre", "en 3", "en trois", "cote a cote", "plus beau", "plus belle", "plus joli", "paint a", "paint me"];
const DRAW: &[&str] = &["dessin*", "peins", "peindre", "colori*", "draw*"];
/// Une figure que n'importe quel modèle sait écrire en quelques traits.
const FIGURES: &[&str] = &["smiley", "smileys", "emoji", "rond", "cercle", "carre", "triangle", "rectangle", "etoile", "coeur", "croix", "fleche", "trait", "ligne", "point", "soleil", "circle", "square", "star", "heart", "arrow", "line", "sun", "face"];
/// « Un beau soleil réaliste » n'est plus une figure simple.
const CARE: &[&str] = &["beau", "belle", "joli", "jolie", "realiste", "detaille", "detaillee", "impressionn*", "paysage", "decor", "avec", "style", "beautiful", "realistic", "detailed", "with", "ameliore", "partir", "partant", "refais", "encore"];

fn split(goal: &str) -> (String, Vec<String>) {
    let f = buadive_core::french::fold(goal).replace('œ', "oe");
    let w: Vec<String> = f.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect();
    (w.join(" "), w)
}
fn any(words: &[String], list: &[&str]) -> bool { words.iter().any(|w| list.iter().any(|h| match h.strip_suffix('*') { Some(p) => w.starts_with(p), None => w == h })) }
/// « Dessine un smiley. »
pub fn simple_figure(goal: &str) -> bool { let (_, w) = split(goal); w.len() <= 12 && (any(&w, &["dessin*", "draw", "trace"]) || any(&w, &["fais", "fait", "make"]) && any(&w, &["paint"])) && any(&w, FIGURES) && !any(&w, CARE) }

/// Quel modèle a servi aux dernières demandes, pour tenir prêt celui qui servira sans doute.
static CHOICES: parking_lot::Mutex<Vec<bool>> = parking_lot::Mutex::new(Vec::new());
pub fn note_choice(strong: bool) { let mut c = CHOICES.lock(); c.push(strong); if c.len() > 6 { c.remove(0); } }
/// `Some(true)` : presque toujours le modèle fort. `None` : les deux servent.
pub fn habit() -> Option<bool> { usual(&CHOICES.lock()) }
fn usual(c: &[bool]) -> Option<bool> {
    if c.len() < 2 { return None; }
    let strong = c.iter().filter(|s| **s).count();
    if strong == c.len() { Some(true) } else if strong == 0 { Some(false) } else { None }
}

#[test]
fn the_habit_needs_several_same_choices() {
    assert_eq!((usual(&[]), usual(&[true]), usual(&[true, true]), usual(&[false, false]), usual(&[true, false, true])), (None, None, Some(true), Some(false), None));
}

/// Un mot suffit : même une phrase pas encore finie ira au modèle fort.
pub fn surely_hard(goal: &str) -> bool {
    let (line, words) = split(goal);
    // « Dessine un... » : attendre de savoir quoi avant de choisir.
    any(&words, HARD) || HARD_PHRASES.iter().any(|p| format!(" {line} ").contains(&format!(" {p} "))) || any(&words, DRAW) && !simple_figure(goal) && words.len() > 3
}

/// Demande sans piège (ouvrir, fermer, défiler, chercher, une figure...) : le modèle rapide suffit. Le modèle fort reprend si ça bloque.
/// Tout le reste va au modèle plus fort.
pub fn quick_task(goal: &str) -> bool {
    const EASY: &[&str] = &[
        "ouvr*", "rouvr*", "ferm*", "lance*", "relance*", "met", "mets", "mettre", "remets", "pause", "lecture", "stop", "arret*", "scroll*", "defil*",
        "descend*", "monte*", "remont*", "baisse*", "va", "vas", "aller", "retourn*", "revien*", "actualis*", "recharg*", "refresh", "reduis", "reduit", "reduire",
        "agrandi*", "clique*", "cherche*", "recherche*", "trouve", "suivant*", "precedent*", "volume", "coupe*", "affiche*", "cache*", "montre*", "copie*", "colle*", "selectionne*", "active*", "desactive*", "coche*", "zoome*", "tape", "note", "regarde", "lis",
        "open", "close", "play", "go", "back", "click", "search", "find", "minimize", "maximize", "next", "previous", "mute", "switch", "show", "copy", "paste", "type", "scroll", "select",
    ];
    let (_, words) = split(goal);
    if simple_figure(goal) { return true; }
    // Plusieurs étapes simples restent simples ; une longue explication demande un plan.
    (1..=18).contains(&words.len()) && !surely_hard(goal) && !any(&words, DRAW) && any(&words, EASY)
}

/// Tracks consecutive stuck turns (`stale_target`, parse error, or repeated no-progress action)
/// and triggers **exactly one** recovery turn on `stuck_escalation_model` before returning
/// immediately to the cheap default model (DIVE3 §3.4).
#[derive(Debug, Default, Clone)]
pub struct EscalationTracker {
    consecutive_stuck: usize,
    escalated_turns_used: usize,
    escalate_next: bool,
    max_escalations_per_run: usize,
}

impl EscalationTracker {
    pub fn new(max_escalations_per_run: usize) -> Self {
        Self {
            consecutive_stuck: 0,
            escalated_turns_used: 0,
            escalate_next: false,
            max_escalations_per_run,
        }
    }

    /// Record a failed / stale / repeated no-progress turn. After 2 consecutive stuck turns
    /// (and if an escalation model is configured), arms a single recovery escalation turn.
    pub fn record_stuck(&mut self, escalation_model: &str) -> bool {
        self.consecutive_stuck += 1;
        if !escalation_model.trim().is_empty()
            && self.consecutive_stuck >= 2
            && self.escalated_turns_used < self.max_escalations_per_run
        {
            self.escalate_next = true;
            return true;
        }
        false
    }

    /// Gives the next turn to the stronger model, because the task itself is complex.
    pub fn arm(&mut self) {
        self.escalate_next = true;
    }

    /// Record real forward progress, resetting the stuck streak immediately.
    pub fn record_progress(&mut self) {
        self.consecutive_stuck = 0;
        self.escalate_next = false;
    }

    /// Resolves the model ID to use for the upcoming turn. If an escalation turn is armed,
    /// consumes it immediately so the *following* turn drops right back to `base_model`.
    pub fn select_turn_model<'a>(&mut self, base_model: &'a str, escalation_model: &'a str) -> (&'a str, bool) {
        let esc = escalation_model.trim();
        if self.escalate_next && !esc.is_empty() && !esc.eq_ignore_ascii_case(base_model.trim()) {
            self.escalate_next = false;
            self.consecutive_stuck = 0;
            self.escalated_turns_used += 1;
            return (esc, true);
        }
        (base_model, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_simple_requests_use_the_quick_model() {
        for goal in ["Ouvre la calculatrice.", "Ouvre YouTube et mets une vidéo de Minecraft", "Mets en pause la vidéo", "Ok, tu vas actualiser la page.",
            "Ferme cette page", "Descends un peu", "Réduis Paint", "Open Chrome", "Va sur YouTube", "Dessine un smiley", "Fais-moi un smiley dans Paint", "Réduit aussi la page de Paul", "Tu peux me dessiner un cœur rouge ?", "Ouvre Discord puis mets-le à gauche", "Ouvre la photo de la maison",
            "Va dans les paramètres et active le mode sombre", "Cherche la page de la mairie et ouvre le premier lien", "Trouve l'onglet de la recette", "Draw a star", "Copie le titre et colle-le dans le bloc-notes"] {
            assert!(quick_task(goal), "{goal}");
        }
        for goal in ["Ouvre Paint et dessine une maison", "Fais un échiquier en couleur", "Écris un mail à Paul", "Tu vas faire le sequence memory test",
            "Ok, est-ce que tu peux rendre cet échiquier plus beau ?", "Pourquoi tu prends autant de temps ?", "Ouvre un commentaire et réponds",
            "Supprime ce fichier", "", "Bonjour", "Dessine un soleil réaliste sur la mer", "Refais un smiley en partant de ce dessin", "Dessine un renard", "Trouve le meilleur casque à moins de cent euros", "Envoie salut à Paul"] {
            assert!(!quick_task(goal), "{goal}");
        }
    }

    #[test]
    fn preserves_shared_prompt_prefix_for_prompt_caching() {
        let base = "BASE SYSTEM PROMPT";
        for (prov, model, effort, fam) in [
            (ProviderKind::Codex, "gpt-6-luna", ReasoningEffort::Low, ModelFamily::Gpt6LunaLow),
            (ProviderKind::Antigravity, "gemini-helium", ReasoningEffort::Low, ModelFamily::GeminiHeliumLow),
            (ProviderKind::Claude, "claude-haiku-5-5", ReasoningEffort::Low, ModelFamily::ClaudeHaiku),
            (ProviderKind::OpenAiByok, "qwen3-vl-8b", ReasoningEffort::Low, ModelFamily::LocalVlm),
            (ProviderKind::Codex, "gpt-6-pro", ReasoningEffort::High, ModelFamily::Standard),
        ] {
            let prof = ModelPromptProfile::for_model(&prov, model, effort);
            assert_eq!(prof.family, fam);
            let full = prof.build_system_prompt(base);
            assert!(full.starts_with(base), "cache prefix must stay byte-identical");
            assert!(prof.addendum.len() < 700, "addendum must stay compact");
        }
    }

    #[test]
    fn only_demanding_requests_are_complex() {
        for goal in [
            "Compare the prices on these two pages",
            "Find last month's electricity bill in Downloads, rename it with today's date and move it to Documents",
            "Summarize this page",
        ] {
            assert!(complex_task(goal), "{goal}");
        }
        for goal in [
            "Open YouTube and look for a guitar tutorial",
            "Open the comparison",
            "Reply to Ana that I'm on my way",
            "",
        ] {
            assert!(!complex_task(goal), "{goal}");
        }
    }

    #[test]
    fn a_complex_task_gets_one_strong_turn() {
        let (base, strong) = ("gemini-3.5-flash-lite", "gemini-helium");
        let mut tracker = EscalationTracker::new(2);
        tracker.arm();
        assert_eq!(tracker.select_turn_model(base, strong), (strong, true));
        assert_eq!(tracker.select_turn_model(base, strong), (base, false));
    }

    #[test]
    fn escalates_for_single_recovery_turn_then_returns_to_cheap_model() {
        let mut tracker = EscalationTracker::new(2);
        assert_eq!(tracker.select_turn_model("gemini-helium", "gemini-neon"), ("gemini-helium", false));
        assert!(!tracker.record_stuck("gemini-neon"));
        assert!(tracker.record_stuck("gemini-neon"));
        // Next turn escalates ONCE
        assert_eq!(tracker.select_turn_model("gemini-helium", "gemini-neon"), ("gemini-neon", true));
        // Immediately returns to cheap model on following turn!
        assert_eq!(tracker.select_turn_model("gemini-helium", "gemini-neon"), ("gemini-helium", false));
        // Progress resets streak cleanly
        tracker.record_stuck("gemini-neon");
        tracker.record_progress();
        assert!(!tracker.record_stuck("gemini-neon"));
    }
}
