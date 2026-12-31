//! Mode auto : quel modèle pour les demandes simples, quel modèle quand il faut réfléchir. Une paire par IA.
use super::super::*;
use buadive_core::gears::{Choice, Pair, Role};

const ROLES: [Role; 2] = [Role::Simple, Role::Thinking];
/// Valeur de liste qui n'est pas un modèle.
const OTHER: &str = "\u{1}autre";

fn title(role: Role) -> &'static str { if role == Role::Simple { "For simple requests" } else { "When it has to think" } }

/// Les modèles proposés : ceux de l'IA choisie, plus ceux conseillés ou déjà choisis s'ils n'y sont pas.
/// Chez soi, seul le serveur sait ce qu'il a : on part de ce qui est déjà utilisé.
pub(crate) fn offered(cfg: &AppConfig, found: &[ModelInfo]) -> Vec<ModelInfo> {
    let own = cfg.provider == ProviderKind::OpenAiByok && buadive_core::abilities::custom_server(cfg.api());
    let mut list = if own { Vec::new() } else if found.is_empty() { fallback_models(&cfg.provider) } else { found.to_vec() };
    let used = ROLES.iter().flat_map(|r| [cfg.advised(*r), cfg.gear(*r).model]).chain([cfg.model.trim().to_string()]);
    for id in used { if !id.is_empty() && !list.iter().any(|m| m.id == id) { list.push(ModelInfo { name: AppConfig::short_model(&id), id, description: String::new(), supported_efforts: Vec::new() }); } }
    list
}

impl CompanionState {
    fn choose_auto(&mut self, role: Role, model: String) {
        let effort = self.cfg_snapshot.choice(role).effort;
        self.cfg_snapshot.choose(role, Choice { model, effort });
        self.show_auto();
        self.commit_config(true);
        self.prewarm_selected_provider();
    }
    /// Les listes suivent les réglages : autre IA, ou choix fait à la voix.
    pub(crate) fn show_auto(&mut self) {
        for (i, role) in ROLES.into_iter().enumerate() { self.auto_edits[i] = TextEdit::new(&self.cfg_snapshot.choice(role).model); self.auto_free[i] = false; }
    }
    pub(crate) fn take_pairs(&mut self, pairs: std::collections::BTreeMap<String, Pair>) { self.cfg_snapshot.auto_pairs = pairs; self.show_auto(); }
}

fn role_box(s: &CompanionState, k: &Kit, i: usize, list: &[ModelInfo], overlays: &mut Vec<El>) -> El {
    let role = ROLES[i];
    let cfg = &s.cfg_snapshot;
    let choice = cfg.choice(role);
    let mut options = vec![SelectOption::new("", format!("{} {}", tr("Recommended:"), AppConfig::short_model(&cfg.advised(role))))];
    options.extend(list.iter().map(|m| SelectOption::new(m.id.clone(), m.name.clone())));
    options.push(SelectOption::new(OTHER, tr("Another model…").into_owned()));
    let now = if s.auto_free[i] { OTHER.to_string() } else { choice.model };
    let pick = Select::options(["auto-simple", "auto-thinking"][i], options)
        .label(tr(title(role))).current(Some(&now))
        .appearance(SelectAppearance::Field).fill().match_trigger_width().control_size(ControlSize::Large)
        .open_state(&s.auto_pickers[i], move |s: &mut CompanionState| &mut s.auto_pickers[i])
        .on_choose(move |s: &mut CompanionState, value, _| if value == OTHER { s.auto_free[i] = true } else { s.choose_auto(role, value.to_string()) })
        .build(k, overlays);
    col().grow(1.).shrink().min_w(0.).gap(6.).child(field_label(title(role))).child(pick)
        .children(s.auto_free[i].then(|| TextInput::new(&s.auto_edits[i]).width(None).label(tr(title(role))).placeholder(tr("Exact model name"))
            .on_edit(move |s: &mut CompanionState| &mut s.auto_edits[i])
            .on_blur(move |s: &mut CompanionState, _| { let id = s.auto_edits[i].text.trim().to_string(); if !id.is_empty() { s.choose_auto(role, id); } })
            .build(k).key(["auto-simple-name", "auto-thinking-name"][i])))
}

/// La phrase du haut et les deux listes. Une IA avec un seul modèle le dit, sans listes.
pub(super) fn lists(s: &CompanionState, k: &Kit, stack: bool, overlays: &mut Vec<El>) -> (String, Option<El>) {
    let cfg = &s.cfg_snapshot;
    if cfg.saves_model_requests() { return (cfg.auto_line_in(buadive_core::persona::interface_french()), None); }
    let found = s.providers.iter().find(|p| p.kind == cfg.provider);
    let list = offered(cfg, found.map_or(&[][..], |p| &p.models));
    let own = cfg.provider == ProviderKind::OpenAiByok && buadive_core::abilities::custom_server(cfg.api());
    if list.len() <= 1 && !own && cfg.pair() == Pair::default() {
        let name = list.first().map_or_else(|| cfg.model.clone(), |m| m.name.clone());
        return (format!("{} has only one model here, {name}: it is used for everything.", cfg.provider.short_name()), None);
    }
    let boxes: Vec<El> = (0..2).map(|i| role_box(s, k, i, &list, overlays)).collect();
    (cfg.auto_line_in(buadive_core::persona::interface_french()), Some((if stack { col() } else { row().items_start() }).w_full().gap(14.).children(boxes)))
}
