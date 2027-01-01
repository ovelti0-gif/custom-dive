//! « Montre-moi comment faire » : il montre où cliquer, étape par étape, et c'est l'utilisateur qui fait.
//! Pendant cette demande, les outils qui cliquent ou écrivent sont refusés.

const ASKS: &[&str] = &["montre moi comment", "montre comment", "explique moi comment faire", "apprends moi a", "apprend moi a", "guide moi pour", "je veux apprendre a", "comment je fais pour", "show me how", "teach me how", "teach me to", "walk me through", "guide me through"];
const DO_IT: &[&str] = &["fais le", "fais la", "fais les", "et fais", "a ma place", "do it", "for me"];
const TOOLS: &[&str] = &["annotate_screen", "highlight", "clear_annotations", "inspect", "screenshot", "snippet", "list_windows", "wait", "watch_dom", "look_up", "memory_search", "memory_read", "done"];

pub fn wanted(goal: &str) -> bool {
    let g = buadive_core::french::fold(goal).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    ASKS.iter().any(|a| g.contains(a)) && !DO_IT.iter().any(|d| format!(" {g} ").contains(&format!(" {d} ")))
}
pub fn refused(goal: &str, tool: &str) -> Option<String> {
    (wanted(goal) && !TOOLS.contains(&tool)).then(|| format!("- {tool} NOT RUN: the user wants to be shown how, they do the clicking and typing. Point at the next control with annotate_screen, then wait for the screen to change."))
}
pub const GUIDE: &str = r#"[GUIDE: SHOW HOW] The user wants to learn: never do it for them. One step at a time: annotate_screen {"items":[{"type":"step","id":"<control>","label":"<2 to 6 words, their language>"}],"duration_ms":60000}, then wait {"until_change":true,"ms":60000}. When the screen changed, look, and show the next step. Wrong click: show the way back calmly. Nothing on screen yet: mark what opens it (Start button, menu). After the last step: done with one short sentence. If two waits pass with no change, finish with the remaining steps in one or two short sentences."#;

#[test]
fn showing_is_not_doing() {
    for t in ["Montre-moi comment faire une capture d'écran", "Apprends-moi à couper une vidéo", "Show me how to change my wallpaper", "Comment je fais pour changer le fond d'écran ?"] { assert!(wanted(t), "{t}"); }
    for t in ["Montre-moi la météo", "Montre-moi comment faire et fais-le", "Ouvre Paint", "Show me the news"] { assert!(!wanted(t), "{t}"); }
    let t = "Montre-moi comment changer le fond d'écran";
    assert!(refused(t, "click").is_some() && refused(t, "type_text").is_some() && refused(t, "hotkey").is_some() && refused(t, "annotate_screen").is_none());
}
