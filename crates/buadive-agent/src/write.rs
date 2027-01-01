//! Écrire dans une appli et relire : Sky ne dit « c'est noté » que si le texte est vraiment là.
use anyhow::{ensure, Result};
use buadive_core::SteeringHub;
use buadive_cursor::typing::{self, Check, Way};
use buadive_uia::UiaEngine;
use std::time::Duration;

/// Le texte a été relu dans le champ.
pub const READ_OK: &str = "[READ BACK OK]";
/// Le champ montre autre chose : ne pas dire que c'est fait.
pub const READ_BAD: &str = "[READ BACK FAILED]";
/// Le champ ne se lit pas : regarder l'écran avant d'affirmer.
pub const READ_UNKNOWN: &str = "[NOT READ BACK]";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sure { Yes, No, Unknown }

pub struct Written { pub sure: Sure, pub way: Way, pub repaired: bool }

impl Written {
    pub fn note(&self) -> String {
        match self.sure {
            Sure::Yes if self.repaired => format!("{READ_OK} the first try came out damaged, it was replaced and is now exact"),
            Sure::Yes => READ_OK.into(),
            Sure::No => format!("{READ_BAD} the field does not show this text. Take a screenshot, clean what is wrong, and never say it is written before you see it"),
            Sure::Unknown => format!("{READ_UNKNOWN} this field cannot be read. Look at the screen before saying the text is right"),
        }
    }
}

/// Lit le champ actif : champ Windows classique d'abord (rapide), sinon par l'accessibilité.
async fn read(uia: &UiaEngine, window: isize) -> Result<Option<String>> {
    let classic = buadive_core::halt::blocking(move || typing::read_classic(window)).await.ok().flatten();
    if classic.is_some() { return Ok(classic); }
    let field = uia.read_field(None).await.unwrap_or_default();
    ensure!(!field.secret, "Blocked: this is a protected password field; enter credentials manually");
    Ok(field.text)
}

async fn put(window: isize, text: &str, process: &str, hub: Option<SteeringHub>) -> Result<Way> {
    let (text, process) = (text.to_string(), process.to_string());
    buadive_core::halt::blocking(move || typing::write_text(window, &text, &process, &|| hub.as_ref().is_some_and(|h| h.is_cancelled()))).await?
}

/// Attend que le champ montre le texte. Un champ qui change encore a droit à un peu plus de temps.
async fn verdict(uia: &UiaEngine, window: isize, before: &str, text: &str) -> (Sure, String) {
    let mut last = (Check::Nothing, before.to_string());
    for (i, wait) in [0u64, 25, 40, 60, 90, 120, 160].into_iter().enumerate() {
        tokio::time::sleep(Duration::from_millis(wait)).await;
        let Ok(Some(after)) = read(uia, window).await else { return (Sure::Unknown, String::new()) };
        let seen = typing::check(before, &after, text);
        if seen == Check::Ok { return (Sure::Yes, after); }
        // Deux lectures abîmées et identiques : ça ne changera plus.
        if seen == Check::Garbled && last == (seen, after.clone()) && i >= 3 { return (Sure::No, after); }
        last = (seen, after);
    }
    match last.0 {
        Check::Garbled => (Sure::No, last.1),
        // Rien n'a bougé : sûr dans un champ classique, mais certains éditeurs web (Google Docs) ne montrent pas leur texte.
        _ => (if typing::classic_field(window) { Sure::No } else { Sure::Unknown }, last.1),
    }
}

/// Écrit, relit, et répare une seule fois si le champ montre autre chose.
pub async fn write(uia: &UiaEngine, window: isize, process: &str, text: &str, hub: Option<SteeringHub>) -> Result<Written> {
    let before = read(uia, window).await?;
    let way = put(window, text, process, hub.clone()).await?;
    let Some(before) = before else { return Ok(Written { sure: Sure::Unknown, way, repaired: false }) };
    let (sure, after) = verdict(uia, window, &before, text).await;
    if sure != Sure::No || typing::check(&before, &after, text) != Check::Garbled { return Ok(Written { sure, way, repaired: false }); }
    let fixed = if way == Way::Direct || typing::classic_field(window) {
        let (b, a, t) = (before.clone(), after.clone(), text.to_string());
        buadive_core::halt::blocking(move || typing::repair_classic(window, &b, &a, &t)).await.unwrap_or(false)
    } else {
        undo_to(uia, window, &before).await && put(window, text, process, hub).await.is_ok()
    };
    if !fixed { return Ok(Written { sure: Sure::No, way, repaired: false }); }
    let (sure, _) = verdict(uia, window, &before, text).await;
    Ok(Written { sure, way, repaired: true })
}

/// Annule pas à pas jusqu'à retrouver exactement le champ d'avant. S'arrête dès que l'annulation touche à autre chose.
async fn undo_to(uia: &UiaEngine, window: isize, before: &str) -> bool {
    let mut length = usize::MAX;
    for _ in 0..12 {
        if buadive_cursor::send_hotkey(&crate::local::key("z")).is_err() { return false; }
        tokio::time::sleep(Duration::from_millis(60)).await;
        let Ok(Some(now)) = read(uia, window).await else { return false };
        if now == before { return true; }
        if now.len() >= length || now.len() < before.len() {
            if now.len() < before.len() { let _ = buadive_cursor::send_hotkey(crate::local::REDO); }
            return false;
        }
        length = now.len();
    }
    false
}
