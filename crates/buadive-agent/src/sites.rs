//! Ouvrir un site dans le navigateur et le profil que l'utilisateur a choisis pour lui.
use anyhow::{Result, anyhow, ensure};
use buadive_core::sites::{Site, Sites, profile_dir, profile_names};
use buadive_cursor::AppCatalog;
use buadive_uia::{UiSnapshot, WindowInfo};
use serde_json::Value;

pub const BROWSERS: &[&str] = &["chrome", "opera", "msedge", "firefox", "brave"];

/// Le navigateur nommé dans un texte : « Google Chrome », « ChatGPT – Opera ».
pub fn browser_in(text: &str) -> Option<&'static str> {
    let t = text.to_lowercase();
    if t.contains("edge") { return Some("msedge"); }
    BROWSERS.iter().copied().find(|b| t.contains(b))
}

/// Où ouvrir cette adresse. Un navigateur demandé dans la phrase passe avant la règle gardée.
pub fn wish(url: &str, args: &Value) -> Option<Site> {
    let rule = Sites::load().for_url(url).cloned();
    let asked = args["browser"].as_str().and_then(browser_in);
    let profile = args["profile"].as_str().map(str::trim).filter(|p| !p.is_empty());
    match (rule, asked) {
        (Some(r), Some(b)) if r.navigateur == b => Some(Site { profil: profile.map_or(r.profil, str::to_string), ..r }),
        (Some(r), None) => Some(Site { profil: profile.map_or(r.profil, str::to_string), ..r }),
        (_, Some(b)) => Some(Site { site: String::new(), navigateur: b.into(), profil: profile.unwrap_or("").into() }),
        (None, None) => None,
    }
}

/// Fenêtre du bon navigateur.
pub fn right_browser(w: &WindowInfo, site: &Site) -> bool {
    site.navigateur.is_empty() || w.process_name.to_lowercase().trim_end_matches(".exe") == site.navigateur
}

/// Chrome ajoute le nom du profil après son propre nom quand il y en a plusieurs. `None` : rien n'est dit.
pub fn profile_shown(snap: &UiSnapshot) -> Option<String> {
    snap.nodes.iter().take(6).find_map(|n| {
        let (_, tail) = n.name.rsplit_once("Google Chrome")?;
        let p = tail.trim_start().trim_start_matches(['–', '-', '—']).trim();
        (!p.is_empty() && tail.len() > 2).then(|| p.to_string())
    })
}
pub fn right_profile(shown: Option<&str>, site: &Site) -> bool {
    let key = |s: &str| buadive_core::french::fold(s).chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    // Un seul profil ouvert ne s'affiche pas : on ne peut rien lui reprocher.
    site.profil.is_empty() || shown.is_none_or(|s| { let (a, b) = (key(s), key(&site.profil)); a == b || a.len() >= 3 && b.len() >= 3 && (a.starts_with(&b) || b.starts_with(&a)) })
}

fn local_state(browser: &str) -> Option<String> {
    let dir = match browser { "chrome" => r"Google\Chrome\User Data", "msedge" => r"Microsoft\Edge\User Data", "brave" => r"BraveSoftware\Brave-Browser\User Data", _ => return None };
    std::fs::read_to_string(buadive_core::paths::local_data_root()?.join(dir).join("Local State")).ok()
}

/// La ligne de commande, et une remarque si le profil n'existe pas.
fn command(url: &str, site: &Site, state: Option<&str>) -> Result<(String, String)> {
    ensure!(url.starts_with("https://") || url.starts_with("http://"), "Only http/https pages can be opened here");
    // L'adresse vient parfois d'une page : aucun moyen d'ajouter une option au navigateur.
    ensure!(!url.chars().any(|c| c.is_whitespace() || c.is_control() || matches!(c, '"' | '<' | '>' | '\\' | '^' | '|')), "This address contains characters that are not allowed");
    if site.profil.is_empty() { return Ok((format!("\"{url}\""), String::new())); }
    match state.and_then(|s| profile_dir(s, &site.profil)) {
        Some((dir, name)) => Ok((format!("--profile-directory=\"{dir}\" \"{url}\""), format!(" with the profile \"{name}\""))),
        None => {
            let known = state.map(profile_names).unwrap_or_default();
            Ok((format!("\"{url}\""), format!(" [PROFILE \"{}\" NOT FOUND in this browser. Existing profiles: {}. Tell the user in one short sentence]", site.profil, if known.is_empty() { "unknown".into() } else { known.join(", ") })))
        }
    }
}

pub fn open(url: &str, site: &Site, apps: &AppCatalog) -> Result<String> {
    if site.navigateur.is_empty() { return AppCatalog::open_url(url); }
    let (args, note) = command(url, site, local_state(&site.navigateur).as_deref())?;
    apps.launch_app(&site.navigateur, Some(&args)).map_err(|e| anyhow!("{} did not open ({e:#}). It may not be installed on this PC.", site.navigateur))?;
    Ok(format!("Opened {url} in {}{note}", site.navigateur))
}

#[cfg(test)]
mod tests {
    use super::*;
    use buadive_uia::UiNode;
    const STATE: &str = r#"{"profile":{"info_cache":{"Default":{"name":"Perso"},"Profile 1":{"name":"Travail"}}}}"#;
    fn site(p: &str) -> Site { Site { site: "chatgpt.com".into(), navigateur: "chrome".into(), profil: p.into() } }

    #[test]
    fn the_profile_is_given_to_the_browser_and_nothing_can_be_injected() {
        assert_eq!(command("https://chatgpt.com/", &site("Travail"), Some(STATE)).unwrap().0, "--profile-directory=\"Profile 1\" \"https://chatgpt.com/\"");
        let (args, note) = command("https://chatgpt.com/", &site("Autre"), Some(STATE)).unwrap();
        assert!(!args.contains("profile-directory") && note.contains("Perso, Travail"), "{note}");
        for bad in ["https://a.fr/\" --load-extension=\"x", "file:///c:/x", "javascript:alert(1)", "https://a.fr/ --x"] { assert!(command(bad, &site(""), None).is_err(), "{bad}"); }
    }

    #[test]
    fn the_browser_named_in_the_sentence_wins() {
        assert_eq!(browser_in("Google Chrome"), Some("chrome"));
        assert_eq!(browser_in("ChatGPT – Opera"), Some("opera"));
        assert_eq!(browser_in("ChatGPT"), None);
        let w = |p: &str| WindowInfo { process_name: p.into(), ..Default::default() };
        assert!(right_browser(&w("chrome.exe"), &site("")) && !right_browser(&w("opera.exe"), &site("")));
    }

    #[test]
    fn the_shown_profile_is_read_from_the_window() {
        let snap = |n: &str| UiSnapshot { nodes: vec![UiNode { name: "ChatGPT - Google Chrome".into(), ..Default::default() }, UiNode { name: n.into(), ..Default::default() }], ..Default::default() };
        let p = profile_shown(&snap("ChatGPT - Google Chrome – Travail"));
        assert_eq!(p.as_deref(), Some("Travail"));
        assert!(right_profile(p.as_deref(), &site("Travail")) && !right_profile(p.as_deref(), &site("Perso")));
        assert!(right_profile(profile_shown(&snap("Barre")).as_deref(), &site("Perso")));
    }
}
