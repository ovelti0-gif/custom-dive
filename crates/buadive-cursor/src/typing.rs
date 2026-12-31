//! Écrire un texte dans l'appli visée, sans lettres perdues ni répétées.
//!
//! Le Bloc-notes de Windows 11 répète ou perd des lettres quand elles arrivent trop vite. Trois façons, de la plus
//! sûre à la plus lente :
//! 1. `Direct` : un champ Windows classique (Bloc-notes, Edit, RichEdit) reçoit le texte entier d'un seul message.
//! 2. `Paste` : coller, puis rendre à l'utilisateur ce qu'il avait copié.
//! 3. `Keys` : touche par touche, avec 15 ms entre deux lettres (terminaux, jeux, champs qui réagissent à la frappe).
//!
//! L'écriture par message et la pause de 15 ms viennent de Freefall (MIT, voir THIRD_PARTY_LICENSES.md).
use anyhow::Result;

#[cfg(windows)]
#[path = "typing/windows.rs"]
mod platform;
#[cfg(not(windows))]
mod platform {
    use super::*;
    pub fn write(_: isize, text: &str, way: Way, _: &(dyn Fn() -> bool + Sync)) -> Result<Way> {
        crate::type_unicode_text(text)?;
        Ok(way)
    }
    pub fn classic_field(_: isize) -> bool { false }
    pub fn read_classic(_: isize) -> Option<String> { None }
    pub fn replace_classic(_: isize, _: usize, _: usize, _: &str) -> bool { false }
    pub fn secret_field(_: isize) -> bool { false }
    pub fn append_classic(_: isize, _: &str) -> bool { false }
}
pub use platform::{append_classic, classic_field, read_classic, secret_field};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way { Direct, Paste, Keys }

/// Pause entre deux lettres. En dessous, même 6 ms abîment les longs textes dans le Bloc-notes.
pub const KEY_PAUSE_MS: u64 = 15;

/// Là où coller est risqué ou ne marche pas : un collage de plusieurs lignes lance des commandes dans un terminal.
const KEYS_ONLY: &[&str] = &["windowsterminal", "cmd", "powershell", "pwsh", "conhost", "openconsole", "wezterm", "alacritty", "mintty", "putty", "kitty", "wsl", "bash",
    "mstsc", "vmconnect", "virtualbox", "vmware", "blender", "robloxplayerbeta"];

/// La façon d'écrire. `classic` : la fenêtre qui a le clavier est un champ Windows classique.
pub fn way(text: &str, process: &str, classic: bool) -> Way {
    let app = process.to_lowercase();
    let app = app.trim_end_matches(".exe");
    if KEYS_ONLY.iter().any(|k| app == *k) { return Way::Keys; }
    if classic { return Way::Direct; }
    // « /commande » et « @pseudo » ouvrent un menu qui ne réagit qu'à la frappe.
    if !text.contains('\n') && (text.chars().count() <= 8 || text.starts_with(['/', '@', ':'])) { return Way::Keys; }
    Way::Paste
}

/// Écrit `text` là où est le curseur de `window`. Rend la façon vraiment utilisée.
/// `stop` arrête une longue frappe (Échap, autre fenêtre devant).
pub fn write_text(window: isize, text: &str, process: &str, stop: &(dyn Fn() -> bool + Sync)) -> Result<Way> {
    if text.is_empty() { return Ok(Way::Keys); }
    anyhow::ensure!(!secret_field(window), "Blocked: this is a password field; enter credentials manually");
    let way = way(text, process, classic_field(window));
    platform::write(window, text, way, stop)
}

/// Remet le bon texte à la place de ce qui est sorti abîmé, dans un champ classique.
pub fn repair_classic(window: isize, before: &str, after: &str, text: &str) -> bool {
    let (start, _, bad) = inserted(before, after);
    platform::replace_classic(window, start, start + bad.encode_utf16().count(), text)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    /// Le texte est bien là.
    Ok,
    /// Rien n'a changé dans le champ.
    Nothing,
    /// Le champ montre autre chose que ce qui a été écrit.
    Garbled,
}

fn plain(s: &str) -> String {
    s.replace("\r\n", "\n").replace(['\r', '\u{2028}', '\u{2029}'], "\n").replace(['\u{a0}', '\u{202f}'], " ").replace(['’', '‘'], "'").replace(['“', '”'], "\"").replace(['\u{fffc}', '\u{200b}', '\u{feff}'], "").trim_end().to_string()
}

/// Ce qui a été ajouté entre deux lectures : position (en unités UTF-16) et texte, avant puis après.
fn inserted(before: &str, after: &str) -> (usize, String, String) {
    let (b, a): (Vec<char>, Vec<char>) = (before.chars().collect(), after.chars().collect());
    let start = b.iter().zip(&a).take_while(|(x, y)| x == y).count();
    let end = b[start..].iter().rev().zip(a[start..].iter().rev()).take_while(|(x, y)| x == y).count();
    let at = a[..start].iter().map(|c| c.len_utf16()).sum();
    (at, b[start..b.len() - end].iter().collect(), a[start..a.len() - end].iter().collect())
}

/// Compare le champ avant et après. Une correction automatique (guillemets, majuscule) n'est pas une erreur.
pub fn check(before: &str, after: &str, text: &str) -> Check {
    let (before, after, text) = (plain(before), plain(after), plain(text));
    let text = text.trim();
    if text.is_empty() { return Check::Ok; }
    if after.matches(text).count() > before.matches(text).count() || after.trim() == text { return Check::Ok; }
    if after == before { return Check::Nothing; }
    let got = inserted(&before, &after).2;
    if alike(got.trim(), text) >= 0.93 { Check::Ok } else { Check::Garbled }
}

/// Part des lettres communes dans l'ordre, de 0 à 1.
fn alike(a: &str, b: &str) -> f32 {
    let (a, b): (Vec<char>, Vec<char>) = (a.to_lowercase().chars().take(1_500).collect(), b.to_lowercase().chars().take(1_500).collect());
    let longest = a.len().max(b.len());
    if longest == 0 { return 1.0; }
    if a.len().min(b.len()) * 10 < longest * 8 { return 0.0; }
    let mut row = vec![0u16; b.len() + 1];
    for x in &a {
        let mut diagonal = 0;
        for (j, y) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = if x == y { diagonal + 1 } else { above.max(row[j]) };
            diagonal = above;
        }
    }
    row[b.len()] as f32 / longest as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_place_gets_the_safest_way() {
        let long = "- Aller plus vite\n- Des fenêtres vraiment utiles";
        assert_eq!(way(long, "Notepad.exe", true), Way::Direct);
        assert_eq!(way(long, "Discord.exe", false), Way::Paste);
        assert_eq!(way("bonjour tout le monde", "opera.exe", false), Way::Paste);
        // Deux lignes dans un chat : coller n'envoie pas la première.
        assert_eq!(way("a\nb", "Discord.exe", false), Way::Paste);
        assert_eq!(way("salut", "Discord.exe", false), Way::Keys);
        assert_eq!(way("/nick quelqu'un d'autre", "Discord.exe", false), Way::Keys);
        assert_eq!(way("echo une longue commande", "WindowsTerminal.exe", false), Way::Keys);
        assert_eq!(way("echo une longue commande", "cmd.exe", true), Way::Keys);
    }

    #[test]
    fn repeated_letters_are_seen() {
        let text = "- Aller plus vite\n- Des fenêtres vraiment utiles";
        assert_eq!(check("note\r", "note\r- Aller plus vite\r- Des fenêtres vraiment utiles\r", text), Check::Ok);
        assert_eq!(check("note", "notellllllllllllllllllllllllllll", text), Check::Garbled);
        assert_eq!(check("note", "note- Aller plus viteeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee", text), Check::Garbled);
        assert_eq!(check("note", "note", text), Check::Nothing);
        assert_eq!(check("", "J’ai fini “tout”", "j'ai fini \"tout\""), Check::Ok);
        // Le même texte était déjà là : il en faut un de plus.
        assert_eq!(check("ok ok", "ok ok", "ok"), Check::Nothing);
        assert_eq!(check("ok ok", "ok ok ok", "ok"), Check::Ok);
    }

    #[test]
    fn the_damaged_part_is_located() {
        assert_eq!(inserted("abéd", "abéXXd"), (3, String::new(), "XX".into()));
        assert_eq!(inserted("😀z", "😀yyz"), (2, String::new(), "yy".into()));
        assert_eq!(inserted("abc", "abc"), (3, String::new(), String::new()));
    }
}
