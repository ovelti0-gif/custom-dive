//! Freebuff (Codebuff SDK) BYOK provider card.

use super::super::*;
use super::ByokUi;

fn key_edit(s: &CompanionState) -> &TextEdit {
    &s.freebuff_key_edit
}

fn key_edit_mut(s: &mut CompanionState) -> &mut TextEdit {
    &mut s.freebuff_key_edit
}

pub(super) const UI: ByokUi = ByokUi {
    key_label: "Codebuff access key",
    key_placeholder: "codebuff.com/api-keys",
    key_edit,
    key_edit_mut,
    endpoint_label: "Freebuff credits unavailable",
    url_placeholder: "",
    url_edit: None,
    url_edit_mut: None,
    url_note: Some("Testing and usage require separate Codebuff credits. See the setup guide."),
    presets: &[],
    extras: super::no_extras,
};
