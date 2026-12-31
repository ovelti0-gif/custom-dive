//! L'identité visible : changer `product!` change le nom partout.
//! Ce fichier est aussi lu par crates/buadive-app/build.rs : il ne dépend de rien.

/// Le nom du produit. Une macro, pour pouvoir l'assembler dans les textes constants.
#[macro_export]
macro_rules! product { () => { "Custom Dive" } }
pub const NAME: &str = product!();
/// Le mot qui le réveille.
pub const CALL: &str = "Sky";
/// Version montrée, celle de Cargo.toml.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Programme installé, dans Programs\<NAME>.
pub const EXE: &str = "CustomDive.exe";
pub const SETUP: &str = "Custom-Dive-Setup.exe";
/// Dossier des données. Le nom d'origine reste : rien n'est déplacé.
pub const DATA_FOLDER: &str = "BUADive-Computer";

/// L'adresse publique du projet : montrée dans « Mises à jour », ouverte dans le navigateur sur un clic seulement.
pub const REPOSITORY: &str = "https://github.com/ovelti0-gif/custom-dive";
/// Anciens noms, pour reconnaître et remplacer une installation d'avant.
pub const OLD_EXES: &[&str] = &["buadive.exe", "EricAssistant.exe"];
/// Dossiers créés par les installateurs d'avant, dans Programs.
pub const OLD_FOLDERS: &[&str] = &["BUA Dive", "Eric"];
pub const OLD_SHORTCUTS: &[&str] = &["Sky.lnk", "MaxDive.lnk", "BUA Dive.lnk", "Eric.lnk"];
/// Lignes de démarrage automatique et de désinstallation d'avant.
pub const OLD_ENTRIES: &[&str] = &["BUA Dive", "Eric"];
/// Débuts de nom d'installateur reconnus, en minuscules.
pub const SETUP_NAMES: &[&str] = &["custom-dive-setup", "bua-dive-setup", "maxdive-setup", "eric-setup"];

/// Notre propre programme, sous son nom actuel ou d'avant.
pub fn is_own_process(process: &str) -> bool {
    let p = process.trim().to_ascii_lowercase();
    let p = p.strip_suffix(".exe").unwrap_or(&p);
    std::iter::once(&EXE).chain(OLD_EXES).any(|e| e.to_ascii_lowercase().trim_end_matches(".exe") == p)
}

/// Un titre ou un nom qui nous désigne : « Custom Dive », « custom-dive », « CustomDive.exe », « BUA Dive ».
pub fn is_own_name(text: &str) -> bool {
    let c: String = text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect();
    matches!(c.as_str(), "customdive" | "customdiveexe" | "buadive" | "buadiveexe" | "buadivecomputer")
}

#[test]
fn own_programs_are_known_and_games_are_not() {
    for mine in ["CustomDive.exe", "customdive", "buadive.exe", "EricAssistant.exe"] { assert!(is_own_process(mine), "{mine}"); }
    // « Sky.exe » est un jeu.
    for other in ["Sky.exe", "eric.exe", "opera.exe", ""] { assert!(!is_own_process(other), "{other}"); }
    assert!(is_own_name("Custom Dive") && is_own_name("BUA Dive") && !is_own_name("Custom Dive Shop"));
    let plain = |s: &str| s.replace([' ', '-'], "");
    assert!(plain(SETUP).starts_with(&plain(NAME)) && EXE.starts_with(&plain(NAME)));
}
