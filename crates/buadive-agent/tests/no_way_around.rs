//! Aucun chemin ne contourne l'arrêt : lecture du code lui-même. Un nouvel appel direct fait échouer cet essai.
use std::path::{Path, PathBuf};

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() { sources(&p, out) } else if p.extension().is_some_and(|x| x == "rs") { out.push(p) }
    }
}
/// Les lignes de code d'un fichier, sans les essais ni les commentaires.
fn lines(p: &Path) -> Vec<(usize, String)> {
    let text = std::fs::read_to_string(p).unwrap();
    let mut out = vec![];
    let mut skip = None;
    for (n, l) in text.lines().enumerate() {
        let indent = l.len() - l.trim_start().len();
        if skip.is_none() && (l.trim_start().starts_with("#[cfg(test)]") || l.trim_start().starts_with("#[test]") || l.trim_start().starts_with("#[tokio::test")) { skip = Some(indent); continue; }
        if let Some(at) = skip { if indent == at && matches!(l.trim(), "}" | "mod tests;") || indent == at && l.trim_end().ends_with(';') { skip = None; } continue; }
        if !l.trim_start().starts_with("//") { out.push((n + 1, l.to_string())); }
    }
    out
}
fn crates() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf() }
fn find(dir: &str, needles: &[&str], skip: &[&str]) -> Vec<String> {
    let mut files = vec![];
    sources(&crates().join(dir), &mut files);
    files.iter().filter(|f| !f.to_string_lossy().contains("test") && !skip.iter().any(|s| f.ends_with(s)))
        .flat_map(|f| lines(f).into_iter().filter(|(_, l)| needles.iter().any(|n| l.contains(n))).map(|(n, l)| format!("{}:{n}: {}", f.file_name().unwrap().to_string_lossy(), l.trim())).collect::<Vec<_>>()).collect()
}

/// Un travail lancé sans numéro survivrait à un arrêt suivi d'une nouvelle demande.
#[test]
fn every_background_work_of_the_agent_carries_its_order() {
    let bad: Vec<String> = find("buadive-agent/src", &["tokio::spawn(", "spawn_blocking(", "thread::spawn(", "Builder::new()", "jobs.spawn(", "digs.spawn(", "sweeps.spawn("], &[]).into_iter()
        .filter(|l| !l.contains("halt::"))
        // Recherches sur Internet et surveillance des téléchargements : elles ne touchent ni souris, ni clavier, ni fenêtre.
        .filter(|l| !l.contains("digs.spawn") && !l.contains("sweeps.spawn") && !l.contains("telechargements") && !l.starts_with("brush.rs"))
        // Le veilleur vit aussi longtemps que l'application et ne fait que lire : ce qu'il découvre repart comme une demande neuve.
        .filter(|l| !(l.starts_with("live.rs") && l.contains("\"background\"")))
        .filter(|l| !l.contains("Command::new") && !l.contains("Runtime") && !l.contains("RuntimeBuilder"))
        .collect();
    assert!(bad.is_empty(), "sans numéro :\n{}", bad.join("\n"));
}

/// Les appels qui touchent vraiment au PC n'existent que là où la porte est vérifiée.
#[test]
fn real_gestures_only_leave_from_guarded_files() {
    let bad: Vec<String> = ["buadive-agent/src", "buadive-uia/src", "buadive-cursor/src"].iter()
        .flat_map(|d| find(d, &["SendInput(", "SetCursorPos(", "InjectTouchInput(", "mouse_event(", "keybd_event(", "ShellExecuteW(", ".Invoke()", ".SetValue(", ".Toggle()?", ".DoDefaultAction()"], &["input/windows.rs", "engine/windows.rs", "apps/windows.rs", "input/macos.rs"])).collect();
    assert!(bad.is_empty(), "geste hors de la porte :\n{}", bad.join("\n"));
}

/// Dans ces fichiers, chaque envoi est précédé du contrôle.
#[test]
fn the_guarded_files_check_right_before_sending() {
    let at = |p: &str| lines(&crates().join(p));
    // Un seul appel à SendInput, et une seule fonction qui l'appelle sans contrôle : elle ne sert qu'à lâcher ou sous le verrou.
    let input = at("buadive-cursor/src/input/windows.rs");
    assert_eq!(input.iter().filter(|(_, l)| l.contains("SendInput(")).count(), 1);
    for (n, l) in input.iter().filter(|(_, l)| l.contains("send_inputs_raw(") && !l.contains("fn send_inputs_raw")) {
        let ok = l.contains("halt::act") || input.iter().rev().filter(|(m, _)| m < n).take(16).any(|(_, b)| b.contains("halt::act") || b.contains("fn release(") || b.contains("fn drop(") || b.contains("fn release_now("));
        assert!(ok, "ligne {n} : {l}");
    }
    for (file, sends) in [("buadive-uia/src/engine/windows.rs", vec![".Invoke()", ".Toggle()", ".Select()", ".SetValue(", ".DoDefaultAction()", ".Expand()?", ".Collapse()?"]), ("buadive-cursor/src/desk.rs", vec!["PostMessageW(", "SetWindowPlacement("])] {
        let all = at(file);
        for (n, l) in all.iter().filter(|(_, l)| sends.iter().any(|s| l.contains(s))) {
            assert!(l.contains("halt::check") || all.iter().rev().filter(|(m, _)| m < n).take(45).any(|(_, b)| b.contains("halt::check")), "{file}:{n} : {l}");
        }
    }
}
