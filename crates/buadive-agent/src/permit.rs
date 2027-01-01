//! Avant un envoi, un achat, une suppression : faut-il demander ? Le contrôle est refait juste avant l'outil, quel que soit
//! le chemin par lequel il arrive : sans l'accord noté ici, il ne part pas.
use crate::harness::AgentHarness;
use anyhow::Result;
use buadive_core::persona::say;
use buadive_core::trust::{self, Act, Said, Verdict};
use buadive_core::{fnv1a_64, AppConfig};
use buadive_uia::UiSnapshot;
use parking_lot::Mutex;
use serde_json::Value;
use std::time::{Duration, Instant};

/// Un oui vaut pour ce geste précis, une fois, et pas longtemps.
static YES: Mutex<Vec<(u64, Instant)>> = Mutex::new(Vec::new());
const FRESH: Duration = Duration::from_secs(60);
fn mark(tool: &str, args: &Value) -> u64 { fnv1a_64(format!("{tool}|{args}").as_bytes()) }
pub(crate) fn approve(tool: &str, args: &Value) { let mut y = YES.lock(); y.retain(|(_, t)| t.elapsed() < FRESH); y.push((mark(tool, args), Instant::now())); }
fn take(tool: &str, args: &Value) -> bool { let mut y = YES.lock(); y.retain(|(_, t)| t.elapsed() < FRESH); let m = mark(tool, args); let at = y.iter().position(|(k, _)| *k == m); at.map(|i| y.remove(i)).is_some() }

/// L'appli, ou le site dans un navigateur : « Discord », « mail.google.com ».
pub fn app_of(snap: Option<&UiSnapshot>) -> String {
    let Some(s) = snap else { return String::new() };
    let stem = s.window.process_name.trim_end_matches(".exe").trim_end_matches(".EXE");
    if !buadive_uia::is_browser_process(&s.window.process_name) { return stem.to_string(); }
    let url = s.nodes.iter().find(|n| n.role == "doc").and_then(|n| n.value.as_deref()).unwrap_or("");
    let host = url.split_once("://").map_or("", |(_, r)| r).split(['/', '?', '#']).next().unwrap_or("").rsplit('@').next().unwrap_or("").trim_start_matches("www.");
    // Sans adresse lisible, on ne retient rien : une autorisation pour « le navigateur » ouvrirait tous les sites.
    host.to_string()
}
fn sends(tool: &str, args: &Value) -> bool {
    match tool {
        "type_text" => true,
        "hotkey" | "press" | "press_key" | "keypress" | "key" | "hold_key" => crate::executor::extract_hotkey_string(args).to_lowercase().split('+').next_back().is_some_and(|k| matches!(k.trim(), "enter" | "return")),
        _ => false,
    }
}
fn judge(tool: &str, args: &Value, label: &str, snap: Option<&UiSnapshot>, cfg: &AppConfig) -> (Act, String, Verdict) {
    let (act, app) = (trust::act(label, sends(tool, args)), app_of(snap));
    let v = trust::decide(trust::level(cfg.autonomy()), act, &app);
    (act, app, v)
}

/// Demande s'il le faut. `false` : refusé.
pub async fn ask(me: &AgentHarness, tool: &str, args: &Value, snap: Option<&UiSnapshot>, cfg: &AppConfig) -> bool {
    let Some(label) = me.executor.approval_label(tool, args, snap) else { return true };
    let (act, app, verdict) = judge(tool, args, &label, snap, cfg);
    if verdict == Verdict::Go { return true; }
    let Some(handler) = me.confirm_handler.clone() else { return false };
    let mut shown = args.clone();
    shown["name"] = label.into();
    if act == Act::Final { shown["always_ask"] = true.into(); }
    if verdict == Verdict::AskApp { shown["grant_app"] = app.into(); }
    let action = crate::executor::action_caption(tool, &shown);
    let (title, detail) = (snap.map(|s| s.window.title.clone()).unwrap_or_default(), shown.to_string());
    let yes = buadive_core::halt::blocking(move || handler(&action, &title, &detail)).await.unwrap_or(false);
    // Un oui donné après un arrêt ne vaut rien.
    let yes = yes && buadive_core::halt::valid();
    if yes { approve(tool, args); }
    yes
}
/// Le dernier contrôle, dans l'exécution elle-même.
pub fn guard(tool: &str, args: &Value, label: Option<String>, snap: Option<&UiSnapshot>, cfg: &AppConfig) -> Result<()> {
    let Some(label) = label else { return Ok(()) };
    if judge(tool, args, &label, snap, cfg).2 == Verdict::Go || take(tool, args) { return Ok(()); }
    anyhow::bail!("NOT DONE: \"{label}\" needs the user's yes first. Ask in one short sentence, or finish the rest.")
}

/// « Autonomie totale », « demande-moi avant », « enlève l'autorisation pour Discord ».
pub fn said(s: Said, cfg: &parking_lot::RwLock<AppConfig>) -> String {
    match s {
        Said::Level { level, always } => {
            let running = buadive_core::mission::current().is_some();
            let still = say("Payer, effacer pour de bon, mots de passe et contrats : je demande toujours.", "Paying, deleting for good, passwords and contracts: I always ask.");
            if running && !always { trust::for_mission(Some(level)); return format!("{} {}. {still}", say("Pour cette mission :", "For this mission:"), trust::name(level)); }
            let saved = { let mut c = cfg.write(); c.set_autonomy(level); c.save() };
            trust::for_mission(None);
            let line = format!("{} {}. {still}", say("Réglage :", "Setting:"), trust::name(level));
            if let Err(e) = saved { tracing::warn!("Autonomy not saved: {e:#}"); return format!("{line} {}", say("Je n'ai pas pu l'enregistrer.", "I couldn't save it.")); }
            line
        }
        Said::Revoke(app) => if trust::revoke(&app) { format!("{} {app}.", say("OK, je redemanderai avant d'envoyer dans", "OK, I'll ask again before sending in")) } else { format!("{} {app}.", say("Je n'avais pas d'autorisation pour", "I had no permission for")) },
        Said::RevokeAll => { trust::revoke_all(); say("Plus aucune autorisation retenue : je redemanderai.", "All permissions forgotten: I'll ask again.").into() }
        Said::Show => {
            let g: Vec<String> = trust::grants().into_iter().map(|g| g.app).collect();
            format!("{} {}. {}", say("Niveau :", "Level:"), trust::name(trust::level(cfg.read().autonomy())), if g.is_empty() { say("Aucune appli autorisée d'avance.", "No app allowed in advance.").to_string() } else { format!("{} {}.", say("J'envoie sans demander dans :", "I send without asking in:"), g.join(", ")) })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use buadive_core::trust::Level;
    use buadive_uia::{UiNode, WindowInfo};
    use serde_json::json;
    fn page(process: &str, url: &str) -> UiSnapshot { UiSnapshot { window: WindowInfo { process_name: process.into(), title: "x".into(), ..Default::default() }, nodes: vec![UiNode { id: "d".into(), role: "doc".into(), value: Some(url.into()), ..Default::default() }], ..Default::default() } }

    #[test]
    fn a_permission_is_for_one_site_never_for_the_browser() {
        assert_eq!(app_of(Some(&page("opera.exe", "https://www.discord.com/channels/1"))), "discord.com");
        assert_eq!(app_of(Some(&page("opera.exe", ""))), "");
        assert_eq!(app_of(Some(&page("Discord.exe", "https://x"))), "Discord");
    }
    /// Sans oui, l'outil refuse, d'où qu'il vienne ; un oui ne sert qu'une fois et pour ce geste.
    #[test]
    fn the_last_check_needs_the_very_same_yes() {
        let mut cfg = AppConfig::default();
        cfg.set_autonomy(Level::Smart);
        let (s, args) = (page("AppliInconnueQ.exe", ""), json!({"text": "salut", "press_enter": true, "name": "Message"}));
        let label = || Some("Message".to_string());
        assert!(guard("type_text", &args, label(), Some(&s), &cfg).is_err());
        approve("type_text", &json!({"text": "autre", "press_enter": true, "name": "Message"}));
        assert!(guard("type_text", &args, label(), Some(&s), &cfg).is_err());
        approve("type_text", &args);
        assert!(guard("type_text", &args, label(), Some(&s), &cfg).is_ok());
        assert!(guard("type_text", &args, label(), Some(&s), &cfg).is_err());
        cfg.set_autonomy(Level::Full);
        assert!(guard("type_text", &args, label(), Some(&s), &cfg).is_ok());
        assert!(guard("click", &json!({"name": "Payer"}), Some("Payer".into()), Some(&s), &cfg).is_err(), "payer demande à tous les niveaux");
    }
}
