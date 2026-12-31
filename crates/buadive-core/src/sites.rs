//! « Pour tel site, toujours tel navigateur et tel profil » : appris à la voix, gardé dans `sites.json` sur ce PC.
//! Rien n'est réglé d'avance : le fichier est vide tant que l'utilisateur n'a rien demandé.
use crate::daily::work::{self, Work};
use crate::french::fold;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Site { pub site: String, /// chrome, opera, msedge, firefox, brave. Vide : celui de Windows.
    pub navigateur: String, /// Nom affiché du profil, jamais son adresse mail.
    pub profil: String }

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sites { pub sites: Vec<Site> }

fn host(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    rest.split(['/', '?', '#', ':']).next().unwrap_or("").trim_start_matches("www.").to_lowercase()
}

impl Sites {
    fn path() -> std::path::PathBuf { crate::AppConfig::config_path().with_file_name("sites.json") }
    pub fn exists() -> bool { Self::path().exists() }
    pub fn load() -> Self { std::fs::read_to_string(Self::path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default() }
    pub fn save(&self) -> std::io::Result<()> { crate::daily::routines::write(&Self::path(), &serde_json::to_string_pretty(self)?) }

    pub fn for_url(&self, url: &str) -> Option<&Site> {
        let h = host(url);
        self.sites.iter().find(|s| h == s.site || h.strip_suffix(&s.site).is_some_and(|p| p.ends_with('.')))
    }
    /// D'après un nom dit ou un titre d'onglet : « ChatGPT », « ChatGPT - Google Chrome ».
    pub fn for_name(&self, name: &str) -> Option<&Site> {
        let n = format!(" {} ", fold(name).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "));
        let site = work::SITES.iter().find(|(said, _)| n.contains(&format!(" {said} ")))?.1;
        self.sites.iter().find(|s| s.site == site)
    }
    /// Change ce qui est dit, garde le reste.
    pub fn set(&mut self, site: &str, browser: Option<&str>, profile: Option<&str>) -> &Site {
        let i = self.sites.iter().position(|s| s.site == site).unwrap_or_else(|| { self.sites.push(Site { site: site.into(), ..Default::default() }); self.sites.len() - 1 });
        let s = &mut self.sites[i];
        if let Some(b) = browser { if s.navigateur != b { s.profil.clear(); } s.navigateur = b.into(); }
        if let Some(p) = profile { s.profil = p.into(); if s.navigateur.is_empty() { s.navigateur = "chrome".into(); } }
        s
    }
    pub fn forget(&mut self, site: &str) -> bool { let n = self.sites.len(); self.sites.retain(|s| s.site != site); n != self.sites.len() }

    /// Première fois : reprend ce que l'utilisateur avait déjà demandé dans les anciennes notes.
    pub fn from_notes<'a>(notes: impl Iterator<Item = &'a str>) -> Self {
        let mut out = Self::default();
        for line in notes {
            if let Some(Work::Always { site, browser, profile }) = work::site_rule(line) { out.set(&site, browser.as_deref(), profile.as_deref()); }
        }
        out
    }
}

/// Le dossier du profil d'après son nom affiché, dans le fichier `Local State` du navigateur.
/// Accepte un nom un peu déformé par la voix, seulement s'il ne peut désigner qu'un profil.
pub fn profile_dir(local_state: &str, name: &str) -> Option<(String, String)> {
    let v: serde_json::Value = serde_json::from_str(local_state).ok()?;
    let all: Vec<(String, String)> = v["profile"]["info_cache"].as_object()?.iter().filter_map(|(dir, p)| {
        // Un simple nom de dossier : jamais un chemin.
        let safe = !dir.is_empty() && dir.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'));
        safe.then(|| Some((dir.clone(), p["name"].as_str()?.to_string()))).flatten()
    }).collect();
    let key = |s: &str| fold(s).chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let want = key(name);
    if want.is_empty() { return None; }
    if let Some(hit) = all.iter().find(|(_, n)| key(n) == want) { return Some(hit.clone()); }
    let mut near = all.iter().filter(|(_, n)| { let k = key(n); k.len() >= 3 && want.len() >= 3 && (k.starts_with(&want) || want.starts_with(&k)) });
    match (near.next(), near.next()) { (Some(one), None) => Some(one.clone()), _ => None }
}
pub fn profile_names(local_state: &str) -> Vec<String> {
    let v: serde_json::Value = serde_json::from_str(local_state).unwrap_or_default();
    v["profile"]["info_cache"].as_object().map(|o| o.values().filter_map(|p| p["name"].as_str().map(str::to_string)).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    const STATE: &str = r#"{"profile":{"info_cache":{"Default":{"name":"Perso"},"Profile 1":{"name":"Travail"},"..\\x":{"name":"Piege"}}}}"#;

    #[test]
    fn a_rule_applies_to_its_site_only() {
        let mut s = Sites::default();
        assert!(s.for_url("https://chatgpt.com/").is_none(), "rien n'est réglé d'avance");
        s.set("chatgpt.com", Some("chrome"), Some("Travail"));
        assert_eq!(s.for_url("https://chatgpt.com/c/1").unwrap().profil, "Travail");
        assert!(s.for_url("https://fauxchatgpt.com/").is_none() && s.for_url("https://chatgpt.com.pirate.fr/").is_none());
        assert!(s.for_name("ChatGPT - Google Chrome").is_some() && s.for_name("YouTube").is_none());
        // Un autre navigateur n'a pas ce profil.
        assert_eq!(s.set("chatgpt.com", Some("opera"), None).profil, "");
        assert!(s.forget("chatgpt.com") && s.sites.is_empty());
    }

    #[test]
    fn profiles_are_found_by_their_name() {
        assert_eq!(profile_dir(STATE, "travail"), Some(("Profile 1".into(), "Travail".into())));
        assert_eq!(profile_dir(STATE, "Travailler").map(|p| p.0).as_deref(), Some("Profile 1"));
        assert_eq!(profile_dir(STATE, "Perso").map(|p| p.0).as_deref(), Some("Default"));
        assert_eq!(profile_dir(STATE, "Inconnu"), None);
        assert_eq!(profile_dir(STATE, "Piege"), None);
    }

    #[test]
    fn older_notes_become_rules_once() {
        let s = Sites::from_notes(["Ne pas cliquer deux fois", "Toujours utiliser par défaut ChatGPT dans Google Chrome (pas Opera), avec le profil Chrome « Travail »."].into_iter());
        assert_eq!(s.sites, vec![Site { site: "chatgpt.com".into(), navigateur: "chrome".into(), profil: "Travail".into() }]);
    }
}
