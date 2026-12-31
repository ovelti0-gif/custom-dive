//! Relit le code de l'appli et cherche les textes visibles qui n'ont pas de français.
//! Un nouveau texte oublié fait échouer ce test, avec le fichier et la ligne.
use super::french;
use std::path::{Path, PathBuf};

/// Ces fichiers n'écrivent rien dans l'interface : terminal, essais, autres systèmes, réponses parlées (dans les deux langues avec `say` et `sayf`).
const NOT_THE_INTERFACE: &[&str] = &["lang.rs", "main.rs", "connect.rs", "mcp.rs", "app_control.rs", "tests.rs", "permissions.rs", "walkthrough.rs", "macos.rs", "linux.rs", "control.rs"];
/// Ce qui suit ces mots n'est pas montré : journaux, chemins, mots entendus, motifs.
const NOT_SHOWN: &[&str] = &["tracing::", "println!(", ".expect(", "starts_with(", ".split(", ".join(", "HSTRING::from(", "persona::say(", "sayf!(", ".contains(", "bypass action\"", "\"bypass", "\"stop asking\"", "ask again\"", "RunTrace::new(", "TextEdit::new(", "TraceEvent::new(", "\"-a\", "];
/// Noms propres, touches, pannes que seul un programmeur peut lire, et exemples pour les images d'essai.
const SAME_IN_BOTH: &[&str] = &["Inter", "bypass all", "Cmd", "Ctrl", "Alt", "Shift", "Work", "Markdown", "Codex", "Claude", "Terminal", "Desktop", "Publisher", "Programs", "Permissions", "TypeSafe Jev", "Groq (Fast)", "Cerebras (Fast)", "Fireworks", "OpenCode Go", "AI/ML API", "Ollama (Local)", "LM Studio (Local)", "Dive Reflex 0.6B", "Dive Vision 0.8B (Unified)", "PID ne {}", "{label} {status}", "Français", "·  {shown_model}{duration}", "{label}  ·  {duration}"];
const TECHNICAL: &[&str] = &["ed25519", "pkcs#8", "hex", "signature", "signing", "release key", "digest", "installer size", "version name", "response size", "piper", "playback closed", "speech samples", "could not paint", "createwindow", "render failed", "cpupainter", "framepixels", "widthxheight", "range slice", "failed to download", "executable path", "cli path", "--cask", "--formula", "microsoft\\\\", "gui --background", "uninstall", "#!/bin/sh", "gi.require", "button returned", "confirm\")", "npm install", ".gemini/bin", "{:22}", "custom dive/", "account.command", "utf-8", "installer {}", "cmd.exe /d", "private key to"];

fn rust_files(at: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(at).unwrap().flatten().map(|e| e.path()) {
        if e.is_dir() { if !e.ends_with("lang") { rust_files(&e, out); } } else if e.extension().is_some_and(|x| x == "rs") { out.push(e); }
    }
}

/// Les textes entre guillemets, avec ce qui précède. Commentaires et modules d'essai sautés.
fn strings(code: &str) -> Vec<(usize, String, String)> {
    let b = code.as_bytes();
    let (mut out, mut i, mut depth, mut skip) = (Vec::new(), 0, 0i32, None::<i32>);
    let mut armed = false;
    while i < b.len() {
        let rest = &code[i..];
        if rest.starts_with("//") { i += rest.find('\n').unwrap_or(rest.len()); continue; }
        if rest.starts_with("/*") { i += rest.find("*/").map_or(rest.len(), |n| n + 2); continue; }
        if ["#[cfg(test)]", "#[cfg(all(test", "#[test]", "#[tokio::test"].iter().any(|t| rest.starts_with(t)) { armed = skip.is_none(); i += 6; continue; }
        // Un caractère seul, comme '"' ou '\n'. Une durée de vie n'a pas d'apostrophe fermante.
        if b[i] == b'\'' {
            let mut c = rest.char_indices().skip(1);
            let first = c.next().map(|x| x.1);
            if first == Some('\\') { i += rest[2..].find('\'').map_or(1, |n| n + 3).max(4); continue; }
            if let Some((at, '\'')) = c.next() { i += at + 1; continue; }
            i += 1; continue;
        }
        let word_before = i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_');
        if b[i] == b'r' && !word_before && (rest.starts_with("r\"") || rest.starts_with("r#")) {
            let hashes = rest[1..].bytes().take_while(|c| *c == b'#').count();
            if rest.as_bytes().get(1 + hashes) == Some(&b'"') {
                let start = i + 2 + hashes;
                let end = start + code[start..].find(&format!("\"{}", "#".repeat(hashes))).unwrap();
                i = end + 1 + hashes; continue;
            }
        }
        match b[i] {
            b'"' => {
                let start = i + 1;
                i = start;
                while b[i] != b'"' { i += if b[i] == b'\\' { 2 } else { 1 }; }
                if skip.is_none() && !armed {
                    let mut from = start.saturating_sub(90);
                    while !code.is_char_boundary(from) { from += 1; }
                    let before = code[from..start - 1].split_whitespace().collect::<Vec<_>>().join(" ") + if code[..start - 1].ends_with(char::is_whitespace) { " " } else { "" };
                    out.push((code[..start].matches('\n').count() + 1, before, code[start..i].to_string()));
                }
            }
            b'{' => { if armed { skip = Some(depth); armed = false; } depth += 1; }
            b'}' => { depth -= 1; if skip == Some(depth) { skip = None; } }
            b';' if armed && skip.is_none() => armed = false,
            _ => {}
        }
        i += code[i..].chars().next().map_or(1, char::len_utf8);
    }
    out
}

/// `concat!("Quitter ", product!())` devient un seul texte.
fn joined(code: &str) -> String {
    let code = code.replace("buadive_core::product!()", "\"Custom Dive\"").replace("product!()", "\"Custom Dive\"");
    let mut out = String::new();
    let mut left = code.as_str();
    while let Some(at) = left.find("concat!(") {
        let inside = &left[at + 8..];
        let (mut n, mut text, mut quoted) = (0, String::new(), false);
        for (k, c) in inside.char_indices() {
            n = k;
            if c == '"' && !inside[..k].ends_with('\\') { quoted = !quoted; }
            else if quoted { text.push(c); }
            else if c == ')' { break; }
        }
        out.push_str(&left[..at]); out.push('"'); out.push_str(&text); out.push('"');
        // Les lignes gardent leur numéro.
        out.push_str(&"\n".repeat(inside[..n].matches('\n').count()));
        left = &inside[n + 1..];
    }
    out + left
}

fn looks_visible(t: &str) -> bool {
    let words: Vec<&str> = t.split(|c: char| !c.is_alphabetic()).filter(|w| w.chars().count() >= 2).collect();
    !t.starts_with('<') && !t.starts_with("http") && (words.len() >= 2 && t.contains(' ') || words.len() == 1 && t.trim_end_matches('…').chars().all(char::is_alphabetic) && t.starts_with(char::is_uppercase) && t.chars().filter(|c| c.is_uppercase()).count() == 1)
}

fn known(t: &str) -> bool {
    // Une partie qui change est remplacée par un mot quelconque.
    let (mut plain, mut left) = (String::new(), t);
    while let Some(open) = left.find('{') { let Some(close) = left[open..].find('}') else { break }; plain += &left[..open]; plain += "X7"; left = &left[open + close + 1..]; }
    plain += left;
    let plain = plain.replace("\\n", "\n").replace("\\\"", "\"").replace("\\'", "'");
    french(&plain).is_some() || french(plain.trim()).is_some()
}

#[test]
fn every_text_of_the_interface_has_a_french_version() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    assert!(files.len() > 25, "{}", files.len());
    let (mut seen, mut missing) = (0, Vec::new());
    for f in files {
        let name = f.file_name().unwrap().to_str().unwrap();
        if NOT_THE_INTERFACE.contains(&name) { continue; }
        let code = joined(&std::fs::read_to_string(&f).unwrap());
        // Les données inventées pour les images d'essai.
        let example = |from: &str, to: &str| code.find(from).map(|a| (code[..a].matches('\n').count(), code[..a + code[a..].find(to).unwrap()].matches('\n').count() + 1));
        let examples = [example("fn preview_demo(", "\n    }\n"), example("\npub fn preview(", "\n}\n")];
        for (line, before, t) in strings(&code) {
            if examples.iter().flatten().any(|(a, b)| (*a..=*b).contains(&line)) { continue; }
            let last = &before[before.char_indices().rev().nth(45).map_or(0, |c| c.0)..];
            if !looks_visible(&t) || NOT_SHOWN.iter().any(|w| last.contains(w)) || SAME_IN_BOTH.contains(&t.as_str()) || TECHNICAL.iter().any(|w| t.to_lowercase().contains(w)) { continue; }
            seen += 1;
            if !known(&t) { missing.push(format!("{}:{line}  [{last}]  {t:?}", f.strip_prefix(&src).unwrap().display())); }
        }
    }
    assert!(seen > 250, "le test ne lit plus rien : {seen}");
    assert!(missing.is_empty(), "{} textes sans français :\n{}", missing.len(), missing.join("\n"));
}
