//! Anthropic BYOK provider card.

use super::super::*;
use super::ByokUi;

fn key_edit(s: &CompanionState) -> &TextEdit {
    &s.anthropic_key_edit
}

fn key_edit_mut(s: &mut CompanionState) -> &mut TextEdit {
    &mut s.anthropic_key_edit
}

fn url_edit(s: &CompanionState) -> &TextEdit {
    &s.anthropic_url_edit
}

fn url_edit_mut(s: &mut CompanionState) -> &mut TextEdit {
    &mut s.anthropic_url_edit
}

pub(super) const UI: ByokUi = ByokUi {
    key_label: "Anthropic access key",
    key_placeholder: "sk-ant-...",
    key_edit,
    key_edit_mut,
    endpoint_label: "Custom endpoint (optional)",
    url_placeholder: "https://api.anthropic.com",
    url_edit: Some(url_edit),
    url_edit_mut: Some(url_edit_mut),
    url_note: None,
    presets: &[],
    extras: super::no_extras,
};
