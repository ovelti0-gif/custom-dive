//! Quand un geste n'a rien changé : dire au modèle pourquoi, et ne plus refaire ce même geste.
//! Idée reprise de Freefall (recover.py), réécrite pour Sky (MIT, voir THIRD_PARTY_LICENSES.md).
use buadive_uia::UiSnapshot;
use serde_json::Value;

#[derive(Debug, Default)]
pub struct Recover {
    /// Gestes sans effet depuis le dernier vrai changement, du plus ancien au plus récent.
    dead: Vec<(String, String)>,
    /// Refus d'un geste déjà mort, d'affilée.
    pub refused: usize,
}

/// Leur effet ne se voit pas toujours : jamais jugés, jamais bloqués.
fn silent(tool: &str, args: &Value) -> bool {
    let keys = crate::executor::extract_hotkey_string(args).to_lowercase().replace(' ', "");
    !matches!(tool, "click" | "hotkey" | "toggle" | "select" | "expand" | "scroll" | "drag" | "open_app" | "switch_tab" | "window_control")
        || tool == "hotkey" && (matches!(keys.as_str(), "ctrl+s" | "ctrl+c" | "ctrl+end" | "ctrl+home" | "ctrl+a" | "escape" | "esc" | "enter" | "tab" | "space" | "k" | "up" | "down" | "left" | "right" | "backspace" | "delete" | "win+d")
            || keys.starts_with("media_") || keys.starts_with("volume_") || keys.starts_with("shift+") && keys.matches('+').count() == 1 || keys.len() == 1)
}

/// Le même geste s'écrit toujours pareil : `ctrl+shift+t` et `shift+ctrl+t`, l'identifiant ou le nom d'un bouton.
fn key(tool: &str, args: &Value, snap: Option<&UiSnapshot>) -> String {
    if tool == "hotkey" {
        let mut keys: Vec<String> = crate::executor::extract_hotkey_string(args).to_lowercase().split('+').map(|k| k.trim().to_string()).collect();
        let last = keys.pop().unwrap_or_default();
        keys.sort();
        keys.push(last);
        return format!("hotkey {}", keys.join("+"));
    }
    let node = snap.and_then(|s| s.find_node(args["id"].as_str(), args["name"].as_str()));
    match node {
        // Les numéros changent à chaque lecture de l'écran, le nom et la place non.
        Some(n) if !n.name.trim().is_empty() => format!("{tool} \"{}\" {:?}{}{}", n.name.trim(), n.rect.center(), if args["double"] == true { " double" } else { "" }, if args["right"] == true { " right" } else { "" }),
        _ => { let mut a = args.clone(); if let Some(o) = a.as_object_mut() { o.remove("until_calm"); } format!("{tool} {a}") }
    }
}

impl Recover {
    /// Le geste a déjà échoué et l'écran n'a pas changé depuis : la raison de ne pas le refaire.
    pub fn blocks(&mut self, tool: &str, args: &Value, snap: Option<&UiSnapshot>) -> Option<String> {
        if silent(tool, args) { return None; }
        let k = key(tool, args, snap);
        let (_, why) = self.dead.iter().find(|(d, _)| *d == k)?;
        let why = format!("[NOT RUN AGAIN]: {k} changed nothing a moment ago and the screen is still the same. Likely why: {why}. Do something different: another control, a keyboard path, the menu, the right window or tab. If nothing is left to try, say so in done.");
        self.refused += 1;
        Some(why)
    }

    /// Après chaque geste observé. Rend l'explication à donner au modèle quand rien n'a bougé.
    pub fn saw(&mut self, tool: &str, args: &Value, before: Option<&UiSnapshot>, after: Option<&UiSnapshot>, changed: bool) -> Option<String> {
        if changed { self.dead.clear(); self.refused = 0; return None; }
        if silent(tool, args) { return None; }
        let why = reason(tool, args, before, after);
        let k = key(tool, args, before);
        if !self.dead.iter().any(|(d, _)| *d == k) { self.dead.push((k, why.clone())); }
        if self.dead.len() > 12 { self.dead.remove(0); }
        Some(format!("[NOTHING CHANGED after this {tool}]. Likely why: {why}."))
    }
}

/// Le même élément dans un écran relu : même nom, rôle voisin, le plus proche de sa place. `None` dans le doute.
pub fn find_again<'a>(old: &buadive_uia::UiNode, fresh: &'a UiSnapshot) -> Option<&'a buadive_uia::UiNode> {
    let name = old.name.trim();
    if name.is_empty() || old.is_protected { return None; }
    // Un onglet ou un bouton peut redevenir un texte cliquable ; un champ reste un champ.
    let family = |r: &str| match r { "btn" | "link" | "tab" | "item" | "menu" | "custom" | "text" | "group" => 1, "edit" | "combo" | "doc" => 2, "chk" | "rad" => 3, _ => 0 };
    let far = |n: &buadive_uia::UiNode| { let (a, b) = (old.center(), n.center()); (a.0 - b.0).abs() as i64 + (a.1 - b.1).abs() as i64 };
    let mut hits: Vec<_> = fresh.nodes.iter().filter(|n| n.is_enabled && !n.is_protected && !n.rect.is_empty() && n.name.trim().eq_ignore_ascii_case(name)
        && (n.role == old.role || family(&n.role) != 0 && family(&n.role) == family(&old.role))).collect();
    if hits.iter().any(|n| n.role == old.role) { hits.retain(|n| n.role == old.role); }
    hits.sort_by_key(|n| far(n));
    match hits[..] {
        [] => None,
        [one] => Some(one),
        // Plusieurs du même nom (« Supprimer » sur chaque ligne) : seulement si l'un est resté à sa place.
        [first, second, ..] => (far(first) <= 24 && far(second) > 60).then_some(first),
    }
}

/// La fenêtre visée n'est plus là et une autre de la même appli a pris sa place.
pub fn replaced(old: &buadive_uia::WindowInfo, now: &buadive_uia::WindowInfo, old_exists: bool) -> bool {
    now.hwnd != 0 && now.hwnd != old.hwnd && !old.process_name.is_empty() && now.process_name.eq_ignore_ascii_case(&old.process_name)
        && !buadive_uia::is_self_window(now) && (!old_exists || now.is_foreground)
}

fn reason(tool: &str, args: &Value, before: Option<&UiSnapshot>, after: Option<&UiSnapshot>) -> String {
    let now = after.or(before);
    let front = now.map_or("the app".to_string(), |s| format!("\"{}\"", buadive_uia::truncate_str(&s.window.title, 50)));
    if let Some(s) = now && let Some(d) = s.nodes.iter().find(|n| matches!(n.layer, Some(buadive_uia::UiLayer::Dialog | buadive_uia::UiLayer::Sheet))) {
        return format!("a dialog is open in front (\"{}\"), answer or close it first", buadive_uia::truncate_str(d.dialog_title.as_deref().unwrap_or(&d.name), 50));
    }
    let node = before.and_then(|s| s.find_node(args["id"].as_str(), args["name"].as_str()));
    match tool {
        "click" | "toggle" | "select" | "expand" => match node {
            Some(n) if !n.is_enabled => format!("\"{}\" is greyed out, something must be chosen or filled before", n.name.trim()),
            Some(n) if n.state.as_deref().is_some_and(|s| s.contains("selected") || s.contains("checked") && !s.contains("unchecked")) => format!("\"{}\" was already selected", n.name.trim()),
            Some(n) if !n.is_interactive() => format!("\"{}\" is only a label, the real control is next to it", n.name.trim()),
            Some(n) => format!("\"{}\" did not react to an accessibility press; try its keyboard shortcut or click its x,y", n.name.trim()),
            None => "nothing clickable at that point, the picture used for the coordinates may be old".into(),
        },
        "hotkey" => format!("{front} is in front and does not use this shortcut here, or the wrong field has the keyboard"),
        "scroll" => "the end was reached, or the pointer was over a part that does not scroll".into(),
        "open_app" | "switch_tab" | "window_control" => format!("{front} is still in front, it may already be the right window"),
        "drag" => "the start point was not on something that can be dragged".into(),
        _ => "the action had no visible effect".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use buadive_uia::{Rect, UiNode, WindowInfo};
    use serde_json::json;

    fn screen(enabled: bool) -> UiSnapshot {
        UiSnapshot { window: WindowInfo { title: "Essai".into(), ..Default::default() }, nodes: vec![UiNode { id: "e4".into(), role: "btn".into(), name: "Suivant".into(), is_enabled: enabled, rect: Rect { left: 0, top: 0, right: 50, bottom: 20 }, ..Default::default() }], ..Default::default() }
    }

    #[test]
    fn a_dead_gesture_is_explained_and_not_replayed() {
        let mut r = Recover::default();
        let s = screen(false);
        assert!(r.blocks("click", &json!({"id": "e4"}), Some(&s)).is_none());
        let why = r.saw("click", &json!({"id": "e4"}), Some(&s), Some(&s), false).unwrap();
        assert!(why.contains("greyed out"), "{why}");
        // Le même bouton, écrit autrement.
        assert!(r.blocks("click", &json!({"name": "Suivant"}), Some(&s)).unwrap().contains("greyed out"));
        assert!(r.blocks("click", &json!({"x": 300, "y": 300}), Some(&s)).is_none());
        // L'écran a changé : tout peut se retenter.
        r.saw("click", &json!({"x": 1, "y": 2}), Some(&s), Some(&screen(true)), true);
        assert!(r.blocks("click", &json!({"id": "e4"}), Some(&s)).is_none());
        r.saw("hotkey", &json!({"keys": "ctrl+shift+t"}), Some(&s), Some(&s), false);
        assert!(r.blocks("hotkey", &json!({"keys": "Shift+Ctrl+T"}), Some(&s)).is_some());
    }

    #[test]
    fn a_control_that_moved_is_found_again_without_guessing() {
        let node = |role: &str, name: &str, top: i32| UiNode { id: format!("e{top}"), role: role.into(), name: name.into(), is_enabled: true, rect: Rect { left: 0, top, right: 80, bottom: top + 20 }, ..Default::default() };
        let snap = |n: Vec<UiNode>| UiSnapshot { nodes: n, ..Default::default() };
        let old = node("btn", "Ouvrir le profil", 100);
        assert_eq!(find_again(&old, &snap(vec![node("btn", "Ouvrir le profil", 400)])).unwrap().id, "e400");
        assert_eq!(find_again(&old, &snap(vec![node("text", "Ouvrir le profil", 100)])).unwrap().role, "text");
        assert!(find_again(&old, &snap(vec![node("edit", "Ouvrir le profil", 100)])).is_none());
        // Deux « Supprimer » dont aucun n'est resté en place : ne pas choisir au hasard.
        let del = node("btn", "Supprimer", 100);
        assert!(find_again(&del, &snap(vec![node("btn", "Supprimer", 140), node("btn", "Supprimer", 180)])).is_none());
        assert_eq!(find_again(&del, &snap(vec![node("btn", "Supprimer", 104), node("btn", "Supprimer", 180)])).unwrap().id, "e104");
        assert!(find_again(&node("btn", "", 1), &snap(vec![node("btn", "", 1)])).is_none());
    }

    #[test]
    fn a_replaced_window_is_followed_only_inside_the_same_app() {
        let w = |h: isize, p: &str| WindowInfo { hwnd: h, process_name: p.into(), is_foreground: true, ..Default::default() };
        assert!(replaced(&w(1, "chrome.exe"), &w(2, "chrome.exe"), false));
        assert!(!replaced(&w(1, "chrome.exe"), &w(2, "discord.exe"), false));
        assert!(!replaced(&w(1, "chrome.exe"), &w(1, "chrome.exe"), true));
    }

    #[test]
    fn silent_gestures_are_never_judged() {
        let mut r = Recover::default();
        for (tool, args) in [("hotkey", json!({"keys": "ctrl+s"})), ("hotkey", json!({"keys": "enter"})), ("type_text", json!({"text": "a"})), ("wait", json!({"ms": 500})), ("hotkey", json!({"keys": "w"})), ("screenshot", json!({}))] {
            assert!(r.saw(tool, &args, None, None, false).is_none(), "{tool}");
            assert!(r.blocks(tool, &args, None).is_none(), "{tool}");
        }
    }
}
