//! Dive 3 Phase 2 adaptive change-driven settle detector.
//! Replaces static post-action sleeps with meaningful UIA delta checks that ignore
//! periodic ticking clocks, playback counters, and blinking cursors.

use buadive_uia::{UiNode, UiSnapshot};

/// La page ou l'appli charge encore : mieux vaut attendre un peu ici que faire revenir le modèle sur un écran vide.
/// Idée reprise de Freefall (settle.py), réécrite.
pub fn loading(snap: &UiSnapshot) -> bool {
    let busy = |n: &UiNode| {
        let name = n.name.trim().trim_end_matches(['.', '…']).to_lowercase();
        // Une barre de progression seule ne prouve rien : beaucoup d'applis en montrent une en permanence.
        matches!(name.as_str(), "loading" | "chargement" | "chargement en cours" | "please wait" | "veuillez patienter" | "page is loading" | "chargement de la page")
    };
    if snap.nodes.iter().any(busy) { return true; }
    // Un navigateur dont la page est encore vide.
    buadive_uia::is_browser_process(&snap.window.process_name) && snap.nodes.iter().find(|n| n.role == "doc" && n.value.as_deref().is_some_and(|u| u.starts_with("http"))).is_some_and(|doc| {
        !doc.rect.is_empty() && doc.rect.height() > 120 && !snap.nodes.iter().any(|n| n.role != "doc" && !n.name.trim().is_empty() && !n.rect.is_empty() && doc.rect.contains_point(n.center().0, n.center().1))
    })
}

/// Une attente demandée par le modèle finit dès que l'écran ne bouge plus, au lieu de durer jusqu'au bout.
/// `changes` : nombre de fois où l'écran a bougé, `still` : temps sans changement, en ms.
pub fn calm(elapsed: u64, still: u64, changes: u32, asked: u64) -> bool {
    if elapsed >= asked { return true; }
    // Rien n'a encore bougé : laisser à l'appli le temps de réagir.
    let quiet = if changes == 0 { 700 } else { 360 };
    elapsed >= (asked / 4).min(300) && still >= quiet.min(asked)
}

/// Attend au plus `ms`, moins si l'écran est redevenu calme. Rend le temps passé.
pub fn wait_calm(ms: u64, stop: &dyn Fn() -> bool) -> u64 {
    let start = std::time::Instant::now();
    let mut last = buadive_cursor::cv_watch::capture_cv_frame(None).ok();
    let (mut moved, mut changes) = (start, 0);
    loop {
        std::thread::sleep(std::time::Duration::from_millis(70));
        let now = start.elapsed().as_millis() as u64;
        if stop() || now >= ms { return now; }
        let Ok(frame) = buadive_cursor::cv_watch::capture_cv_frame(None) else { continue };
        if last.as_ref().is_none_or(|l| l.diff(&frame).is_visual_change()) { moved = std::time::Instant::now(); changes += u32::from(last.is_some()); }
        last = Some(frame);
        if calm(now, moved.elapsed().as_millis() as u64, changes, ms) { return now; }
    }
}

/// L'attente peut finir plus tôt : rien de ce qui suit ne vise un point de l'écran ou une touche.
pub fn may_end_early(rest: &[(&str, bool)]) -> bool {
    rest.iter().all(|(tool, by_name)| matches!(*tool, "done" | "screenshot" | "inspect" | "open_url" | "switch_tab" | "open_app" | "wait" | "snippet" | "memory_save") || (*by_name && matches!(*tool, "click" | "type_text" | "select" | "toggle" | "expand")))
}

#[test]
fn waits_end_when_the_screen_is_calm() {
    assert!(!calm(200, 200, 0, 1200) && !calm(600, 600, 0, 1200) && calm(700, 700, 0, 1200));
    assert!(!calm(500, 200, 3, 1200) && calm(700, 380, 3, 1200) && calm(1200, 0, 9, 1200));
    assert!(calm(260, 260, 0, 250));
    assert!(may_end_early(&[]) && may_end_early(&[("click", true), ("screenshot", false)]));
    assert!(!may_end_early(&[("fast_game", false)]) && !may_end_early(&[("click", false)]) && !may_end_early(&[("hotkey", false)]));
}

#[test]
fn an_empty_page_is_still_loading() {
    let rect = buadive_uia::Rect { left: 0, top: 100, right: 800, bottom: 700 };
    let mut s = UiSnapshot { window: buadive_uia::WindowInfo { process_name: "opera.exe".into(), ..Default::default() }, nodes: vec![UiNode { role: "doc".into(), value: Some("https://a.fr/".into()), rect, ..Default::default() }], ..Default::default() };
    assert!(loading(&s));
    s.nodes.push(UiNode { role: "link".into(), name: "Accueil".into(), rect: buadive_uia::Rect { left: 10, top: 120, right: 90, bottom: 140 }, is_enabled: true, ..Default::default() });
    assert!(!loading(&s));
    s.nodes.push(UiNode { role: "text".into(), name: "Chargement…".into(), ..Default::default() });
    assert!(loading(&s));
}

/// Returns true when a UIA text/name value is purely a ticking clock or media timestamp
/// (e.g. `12:34`, `12:34:56`, `1:05 PM`, `04:19 / 12:00`), so settle watchers ignore it.
pub fn is_clock_like_text(s: &str) -> bool {
    let t = s.trim();
    if t.is_empty() || t.len() > 24 {
        return false;
    }
    let stripped = t
        .to_ascii_lowercase()
        .replace("am", "")
        .replace("pm", "")
        .replace('/', " ")
        .replace('-', " ");
    let parts: Vec<&str> = stripped.split_whitespace().collect();
    if parts.is_empty() {
        return false;
    }
    let mut saw_colon = false;
    for part in parts {
        if !part.contains(':') {
            return false;
        }
        saw_colon = true;
        let segs: Vec<&str> = part.split(':').collect();
        if !(2..=3).contains(&segs.len()) {
            return false;
        }
        if segs
            .iter()
            .any(|seg| seg.is_empty() || seg.len() > 2 || !seg.chars().all(|c| c.is_ascii_digit()))
        {
            return false;
        }
    }
    saw_colon
}

fn node_signature(n: &UiNode) -> Option<String> {
    let val = if n.is_protected {
        "[P]"
    } else {
        n.value.as_deref().unwrap_or("")
    };
    if !n.is_interactive() && is_clock_like_text(&n.name) && (val.is_empty() || is_clock_like_text(val)) {
        return None;
    }
    let filtered_val = if is_clock_like_text(val) { "" } else { val };
    Some(format!(
        "{}|{}|{}|{}|{}",
        n.role,
        n.name.trim(),
        filtered_val.trim(),
        n.state.as_deref().unwrap_or(""),
        n.has_focus as u8
    ))
}

/// Returns true when `curr` differs meaningfully from `prev` (window switch, added/removed
/// interactive controls, focus/state/value changes — ignoring pure ticking clock updates).
pub fn has_meaningful_ui_change(prev: &UiSnapshot, curr: &UiSnapshot) -> bool {
    if prev.window.hwnd != curr.window.hwnd || prev.window.title != curr.window.title {
        return true;
    }
    let prev_sigs: Vec<String> = prev.nodes.iter().filter_map(node_signature).collect();
    let curr_sigs: Vec<String> = curr.nodes.iter().filter_map(node_signature).collect();
    prev_sigs != curr_sigs
}

#[cfg(test)]
mod tests {
    use super::*;
    use buadive_uia::{UiAction, WindowInfo};

    #[test]
    fn clock_filter_ignores_timestamps_and_keeps_real_text() {
        for clk in ["12:34", "12:34:56", "1:05 PM", "04:19 / 12:00", "00:01"] {
            assert!(is_clock_like_text(clk), "expected clock: {clk}");
        }
        for real in ["Save", "Meeting at 3:00", "213x62", "Display is 42", "Error 404"] {
            assert!(!is_clock_like_text(real), "unexpected clock: {real}");
        }
    }

    #[test]
    fn meaningful_ui_change_ignores_clock_ticks_but_detects_real_updates() {
        let base = UiSnapshot {
            window: WindowInfo {
                hwnd: 1,
                title: "Player".into(),
                ..Default::default()
            },
            nodes: vec![
                UiNode {
                    id: "e1".into(),
                    role: "text".into(),
                    name: "01:23".into(),
                    ..Default::default()
                },
                UiNode {
                    id: "e2".into(),
                    role: "btn".into(),
                    name: "Pause".into(),
                    actions: vec![UiAction::Invoke],
                    is_enabled: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        let mut clock_tick = base.clone();
        clock_tick.nodes[0].name = "01:24".into();
        assert!(!has_meaningful_ui_change(&base, &clock_tick));

        let mut real_change = base.clone();
        real_change.nodes[1].name = "Play".into();
        assert!(has_meaningful_ui_change(&base, &real_change));
    }
}
