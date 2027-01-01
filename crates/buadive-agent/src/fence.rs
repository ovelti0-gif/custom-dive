//! Les interdits, vérifiés avant chaque outil : où il est, où il va, ce qu'il nomme. Les gestes eux-mêmes sont
//! revérifiés dans buadive-cursor avec la fenêtre vraiment devant.
use anyhow::Result;
use buadive_core::zones;
use buadive_uia::{UiSnapshot, WindowInfo};
use serde_json::Value;

/// Ces outils ne touchent pas la fenêtre devant : ils ont le droit de servir à en sortir.
const ELSEWHERE: &[&str] = &["open_app", "open_url", "open_path", "switch_tab", "focus_window", "window_control", "wait", "list_windows", "list_apps", "list_files", "read_file", "memory_search", "memory_read", "memory_save",
    "look_up", "app_control", "routine", "site_rule", "off_limits", "style", "ask_ai", "briefing", "split_board", "board_control", "parallel", "done", "clear_annotations", "hide_numbers"];
/// Où l'on trouve un chemin ou un nom dans les arguments d'un outil.
const PATHS: &[&str] = &["path", "file", "folder", "to", "dest", "destination", "save_as"];
const NAMES: &[&str] = &["app", "target", "url", "title", "window", "name", "fallback_app", "fallback_url"];

pub fn window(w: &WindowInfo) -> Result<()> { Ok(zones::window(&w.process_name, &w.title)?) }

pub fn check(tool: &str, args: &Value, snap: Option<&UiSnapshot>) -> Result<()> {
    if !zones::any() { return Ok(()); }
    for k in PATHS { if let Some(p) = args[k].as_str() { zones::path(p)?; zones::path(&buadive_cursor::AppCatalog::resolve_known_path(p).to_string_lossy())?; } }
    for p in args["paths"].as_array().into_iter().flatten().filter_map(Value::as_str) { zones::path(p)?; }
    if ELSEWHERE.contains(&tool) { for k in NAMES { if let Some(n) = args[k].as_str() { zones::app(n)?; if matches!(tool, "switch_tab" | "focus_window" | "open_app" | "open_path") { zones::entry(n)?; } } } }
    // Une appli lancée avec un fichier : « notepad C:\…\Travail\x.txt ».
    if let Some(a) = args["args"].as_str() { zones::path(a)?; for w in a.split('"').filter(|w| !w.trim().is_empty()) { zones::path(w)?; } }
    let Some(s) = snap else { return Ok(()) };
    if !ELSEWHERE.contains(&tool) { window(&s.window)?; }
    // Entrer dans le dossier par un clic, ou taper son chemin dans l'Explorateur ou une fenêtre d'ouverture.
    if zones::is_files(&s.window.process_name) || dialog(s) {
        for n in [args["name"].as_str(), args["one_of"].as_str(), args["text"].as_str(), args["id"].as_str().and_then(|id| s.find_node(Some(id), None)).map(|n| n.name.as_str())].into_iter().flatten() { zones::entry(n)?; }
    } else if tool == "type_text" && let Some(t) = args["text"].as_str().filter(|t| t.len() < 400 && t.contains(['\\', '/']) && !t.contains("://")) { zones::path(t)?; }
    Ok(())
}
/// « Ouvrir », « Enregistrer sous » : une liste de fichiers dans une autre appli.
fn dialog(s: &UiSnapshot) -> bool {
    let t = buadive_core::french::fold(&s.window.title);
    ["ouvrir", "enregistrer sous", "open", "save as", "choisir un fichier", "select file"].iter().any(|d| t == *d || t.starts_with(&format!("{d} ")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn snap(process: &str, title: &str) -> UiSnapshot { UiSnapshot { window: WindowInfo { process_name: process.into(), title: title.into(), ..Default::default() }, ..Default::default() } }

    /// Tous les chemins vers un dossier interdit, un par un.
    #[test]
    fn no_tool_enters_a_forbidden_place() {
        zones::load();
        zones::set_for_tests(&["Dossier Zeta"], &["AppliZeta"]);
        let files = snap("explorer.exe", "Documents");
        let word = snap("winword.exe", "Lettre - Word");
        let inside = snap("explorer.exe", "Dossier Zeta - Explorateur de fichiers");
        let bad: Vec<(&str, Value, &UiSnapshot)> = vec![
            ("open_path", json!({"path": r"Documents\Dossier Zeta"}), &word), ("read_file", json!({"path": r"C:\x\dossier zeta\a.txt"}), &word), ("list_files", json!({"path": "Documents/../Dossier Zeta"}), &word),
            ("clipboard_copy_files", json!({"paths": [r"C:\ok.txt", r"C:\Dossier Zeta\non.txt"]}), &word), ("open_app", json!({"app": "notepad", "args": "\"C:\\Dossier Zeta\\n.txt\""}), &word),
            ("click", json!({"name": "Dossier Zeta"}), &files), ("type_text", json!({"text": r"C:\Dossier Zeta"}), &files), ("type_text", json!({"text": r"D:\a\Dossier Zeta\b"}), &word),
            ("click", json!({"x": 5, "y": 5}), &inside), ("hotkey", json!({"keys": "delete"}), &inside), ("screenshot", json!({}), &inside), ("inspect", json!({}), &inside),
            ("open_app", json!({"app": "AppliZeta"}), &word), ("switch_tab", json!({"target": "applizeta"}), &word), ("open_url", json!({"url": "https://applizeta.com/x"}), &word),
        ];
        for (tool, args, s) in bad { assert!(check(tool, &args, Some(s)).is_err(), "{tool} {args}"); }
        for (tool, args, s) in [("open_path", json!({"path": "Downloads"}), &word), ("click", json!({"name": "Envoyer"}), &word), ("type_text", json!({"text": "le Dossier Zeta est prêt"}), &word), ("open_app", json!({"app": "paint"}), &inside)] { assert!(check(tool, &args, Some(s)).is_ok(), "{tool} {args}"); }
        zones::set_for_tests(&[], &[]);
    }
}
