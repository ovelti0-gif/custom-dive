//! Avant de dire « c'est fait » : l'écran dit-il le contraire ? Ces règles ne valident rien, elles refusent seulement
//! une réponse que l'écran ou le dernier résultat contredit.
//! Idée reprise de Freefall (done_state.py, done_proof.py), réécrite (MIT, voir THIRD_PARTY_LICENSES.md).
use crate::write::{READ_BAD, READ_OK, READ_UNKNOWN};
use buadive_core::french::fold;
use buadive_uia::{UiSnapshot, WindowInfo};

/// Ce que Sky a fait et vu pendant cette demande.
#[derive(Debug, Default, Clone)]
pub struct Trail {
    /// Résultat du dernier texte écrit, et s'il a été regardé depuis.
    written: Option<Written>,
    /// Texte envoyé avec Entrée.
    sent: Option<String>,
    failed_branch: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Written { Good, Bad, Unknown, Seen }

#[derive(Debug, PartialEq, Eq)]
pub enum Objection {
    /// Renvoyer au modèle avec cette raison.
    Retry(String),
    /// Il faut d'abord regarder l'écran.
    Look(String),
}

impl Trail {
    pub fn saw(&mut self, tool: &str, args: &serde_json::Value, output: &str) {
        match tool {
            "type_text" | "clipboard_write" | "board_control" => {
                if output.contains(READ_BAD) { self.written = Some(Written::Bad); }
                else if output.contains(READ_UNKNOWN) { self.written = Some(Written::Unknown); }
                else if output.contains(READ_OK) { self.written = Some(Written::Good); }
                if tool == "type_text" { self.sent = (args["press_enter"] == true).then(|| args["text"].as_str().unwrap_or("").to_string()).filter(|t| t.chars().count() >= 3); }
            }
            "screenshot" | "snippet" => if matches!(self.written, Some(Written::Unknown | Written::Bad)) { self.written = Some(if self.written == Some(Written::Bad) { Written::Bad } else { Written::Seen }); },
            "parallel" => self.failed_branch = output.contains("- FAILED "),
            // Un collage ou une annulation à la main change le champ : à regarder de nouveau.
            "hotkey" => {
                let keys = crate::executor::extract_hotkey_string(args).to_lowercase().replace(' ', "");
                if matches!(keys.as_str(), "ctrl+v" | "ctrl+z" | "ctrl+y") && self.written.is_some() { self.written = Some(Written::Unknown); }
                if keys == "enter" { self.sent = None; }
            }
            _ => {}
        }
    }

    /// Une image du champ vient d'être donnée au modèle.
    pub fn looked(&mut self) { if self.written.is_some() { self.written = Some(Written::Seen); } }

    /// Il faut relire l'écran pour juger cette réponse.
    pub fn needs_screen(&self, goal: &str) -> bool {
        let goal = fold(goal);
        self.sent.is_some() || goal.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).take(6).any(|w| ["ferm", "quitt", "activ", "desactiv", "coche", "decoche", "allume", "etein"].iter().any(|v| w.starts_with(v)))
    }

    /// La réponse contredit ce qui est à l'écran. `None` : rien ne s'y oppose.
    pub fn objection(&self, goal: &str, summary: &str, snap: Option<&UiSnapshot>, open: &[WindowInfo]) -> Option<Objection> {
        let said = fold(summary);
        // Une réponse qui avoue le problème n'a pas à être corrigée.
        if admits(&said) { return None; }
        match self.written {
            Some(Written::Bad) => return Some(Objection::Look("[NOT DONE]: the last text you wrote did not come out right in the field. Look at this picture, remove what is damaged, write it again once, and only then finish. If it is still wrong, say it.".into())),
            Some(Written::Unknown) => return Some(Objection::Look("[CHECK YOUR TEXT]: this field cannot be read back. Look at this picture: is every word there, once, without repeated letters? If yes, finish. If not, fix it or say it is damaged.".into())),
            _ => {}
        }
        if self.failed_branch && !["pas", "rate", "echec", "sauf", "manque", "impossible", "failed", "not "].iter().any(|w| said.contains(w)) {
            return Some(Objection::Retry("[NOT DONE]: one branch of parallel FAILED. Finish it now if it is safe, or say clearly in done which part is missing.".into()));
        }
        let snap = snap?;
        // Le message est toujours dans la zone de saisie : il n'est pas parti.
        if let Some(text) = &self.sent {
            let text = fold(text);
            if snap.nodes.iter().any(|n| matches!(n.role.as_str(), "edit" | "combo") && !fold(&n.name).contains("recherch") && !fold(&n.name).contains("search") && !fold(&n.name).contains("adresse") && !fold(&n.name).contains("address") && n.value.as_deref().is_some_and(|v| fold(v).trim() == text.trim())) {
                return Some(Objection::Retry("[NOT SENT]: the text is still in the box, Enter did not send it. Press the send control the user asked for, or say it was not sent.".into()));
            }
        }
        let goal = fold(goal);
        let words: Vec<&str> = goal.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
        if words.len() > 14 { return None; }
        let verb = |list: &[&str]| words.iter().take(6).any(|w| list.contains(w));
        // « Ferme Discord » alors que sa fenêtre est toujours là, avec une question de Windows ou de l'appli.
        if verb(&["ferme", "fermer", "quitte", "quitter"]) && words.len() <= 6 {
            if let Some(d) = snap.nodes.iter().find(|n| n.layer == Some(buadive_uia::UiLayer::Dialog)) {
                return Some(Objection::Retry(format!("[NOT CLOSED]: a dialog is waiting (\"{}\"). Do not lose his work: ask him whether to save, or answer only if he already said it.", buadive_uia::truncate_str(d.dialog_title.as_deref().unwrap_or(&d.name), 60))));
            }
            if words.iter().any(|w| w.len() >= 4 && open.iter().any(|o| !o.is_minimized && fold(&o.process_name).trim_end_matches(".exe") == *w)) && !words.contains(&"onglet") && !words.contains(&"page") {
                return Some(Objection::Retry("[NOT CLOSED]: that window is still open. Close it, or say why it stays.".into()));
            }
        }
        // « Active le mode sombre » alors que l'interrupteur dit le contraire.
        let on = if verb(&["active", "activer", "coche", "cocher", "allume"]) { true } else if verb(&["desactive", "desactiver", "decoche", "decocher", "eteins"]) { false } else { return None };
        let node = snap.nodes.iter().filter(|n| matches!(n.role.as_str(), "chk" | "btn" | "rad")).filter_map(|n| Some((n, crate::verify::checked_value(n.state.as_deref()?)?)))
            .find(|(n, _)| { let name = fold(&n.name); let name: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() >= 4).collect(); !name.is_empty() && name.iter().all(|w| words.contains(w)) })?;
        (node.1 != on).then(|| Objection::Retry(format!("[THE SWITCH SAYS OTHERWISE]: \"{}\" is still {} on screen. Set it with toggle, then finish.", node.0.name.trim(), if on { "off" } else { "on" })))
    }
}

fn admits(said: &str) -> bool {
    said.contains('?') || ["rate", "je n'ai pas", "j'ai pas", "pas reussi", "abime", "impossible", "echec", "bloque", "je ne peux pas", "je peux pas", "n'est pas parti", "failed", "could not", "couldn't"].iter().any(|w| said.contains(w))
}

#[cfg(test)]
mod tests {
    use super::*;
    use buadive_uia::UiNode;
    use serde_json::json;

    fn node(role: &str, name: &str) -> UiNode { UiNode { role: role.into(), name: name.into(), ..Default::default() } }

    #[test]
    fn a_damaged_note_is_never_announced_as_clean() {
        let mut t = Trail::default();
        let write = json!({"text": "- Aller plus vite"});
        t.saw("type_text", &write, &format!("Typed 17 chars {READ_BAD}"));
        assert!(matches!(t.objection("note-le", "Refait au propre.", None, &[]), Some(Objection::Look(_))));
        assert_eq!(t.objection("note-le", "Raté : le texte sort abîmé.", None, &[]), None);
        t.saw("type_text", &write, &format!("Typed 17 chars {READ_OK}"));
        assert_eq!(t.objection("note-le", "C'est noté.", None, &[]), None);
        // Champ illisible : une image d'abord, ensuite sa réponse compte.
        t.saw("clipboard_write", &write, READ_UNKNOWN);
        assert!(matches!(t.objection("note-le", "C'est noté.", None, &[]), Some(Objection::Look(_))));
        t.saw("screenshot", &json!({}), "");
        assert_eq!(t.objection("note-le", "C'est noté.", None, &[]), None);
    }

    #[test]
    fn the_screen_can_say_no() {
        let mut t = Trail::default();
        t.saw("type_text", &json!({"text": "salut toi", "press_enter": true}), READ_OK);
        let mut s = UiSnapshot { nodes: vec![UiNode { value: Some("salut toi".into()), ..node("edit", "Message @Paul") }], ..Default::default() };
        assert!(matches!(t.objection("envoie salut toi à Paul", "Envoyé.", Some(&s), &[]), Some(Objection::Retry(w)) if w.contains("NOT SENT")));
        s.nodes[0].value = Some(String::new());
        assert_eq!(t.objection("envoie salut toi à Paul", "Envoyé.", Some(&s), &[]), None);
        let t = Trail::default();
        let open = [WindowInfo { process_name: "Discord.exe".into(), title: "Amis".into(), ..Default::default() }];
        assert!(t.objection("Ferme Discord.", "Discord fermé.", Some(&s), &open).is_some());
        assert_eq!(t.objection("Ferme Discord.", "Discord fermé.", Some(&s), &[]), None);
        let switch = |state: &str| UiSnapshot { nodes: vec![UiNode { state: Some(state.into()), ..node("btn", "Mode avion") }], ..Default::default() };
        assert!(t.objection("Active le mode avion", "Activé.", Some(&switch("unchecked")), &[]).is_some());
        assert_eq!(t.objection("Active le mode avion", "Activé.", Some(&switch("checked")), &[]), None);
    }

    #[test]
    fn a_failed_branch_must_be_mentioned() {
        let mut t = Trail::default();
        t.saw("parallel", &json!({}), "1/2 branches done\n- DONE Spotify\n- FAILED Discord (3 ms): x");
        assert!(t.objection("les deux", "Tout est fait.", None, &[]).is_some());
        assert_eq!(t.objection("les deux", "Spotify joue, le message n'est pas parti.", None, &[]), None);
    }
}
