//! Carries out spoken or typed commands that control BUA Dive itself.
use buadive_core::gears::{AutoOrder, Choice, Role};
use buadive_core::{AppCommand, AppConfig, SteeringHub};
use buadive_voice::VoiceEngine;
use parking_lot::RwLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::broadcast::error::RecvError;

pub fn spawn(
    rt: &tokio::runtime::Runtime,
    hub: &SteeringHub,
    voice: VoiceEngine,
    config: Arc<RwLock<AppConfig>>,
    open_window: Arc<AtomicBool>,
) {
    let mut commands = hub.subscribe_app_commands();
    rt.spawn(async move {
        loop {
            let command = match commands.recv().await {
                Ok(command) => command,
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => break,
            };
            match command {
                AppCommand::HideOutput => crate::notch::dismiss_output(),
                AppCommand::StopSpeaking => {
                    voice.speech_guard().cancel_on_barge_in();
                }
                AppCommand::StopListening => {
                    // The model can ask for this while the user is still talking. Hear them out.
                    for _ in 0..150 {
                        if voice.ui_state().partial_transcript.trim().is_empty() { break; }
                        tokio::time::sleep(Duration::from_millis(100)).await;
                    }
                    voice.stop_listening();
                }
                AppCommand::HideNotch | AppCommand::ShowNotch => {
                    let changed = {
                        let mut config = config.write();
                        set_notch(&mut config, command).then(|| config.clone())
                    };
                    if let Some(Err(e)) = changed.map(|config| config.save()) {
                        tracing::warn!("Could not save the notch setting: {e:#}");
                    }
                }
                AppCommand::PlaceNotch(corner) => {
                    let saved = {
                        let mut config = config.write();
                        // Montrée : la déplacer sans la voir n'aurait pas de sens.
                        config.hide_notch = false;
                        let screen = crate::notch::screen_key();
                        match corner.spot() { Some(s) => { config.notch_spots.insert(screen, s); } None => { config.notch_spots.remove(&screen); } }
                        config.clone()
                    };
                    if let Err(e) = saved.save() { tracing::warn!("Could not save the notch place: {e:#}"); }
                }
                AppCommand::OpenWindow => open_window.store(true, Ordering::SeqCst),
                AppCommand::Models(order) => {
                    let (reply, saved) = { let mut config = config.write(); let found = buadive_providers::discovery::found_models(&config.provider); (set_models(&mut config, order, &found), config.clone()) };
                    if let Err(e) = saved.save() { tracing::warn!("Could not save the models: {e:#}"); }
                    // Dans la carte de réponse habituelle.
                    buadive_cursor::show_caption(&reply, buadive_cursor::reading_time(&reply));
                }
            }
            crate::notch::wake();
        }
    });
}

/// « Pour les trucs simples utilise Sonnet, pour réfléchir utilise Opus » : change la paire de l'IA en cours et dit ce qui sert.
fn set_models(config: &mut AppConfig, order: AutoOrder, found: &[buadive_providers::ModelInfo]) -> String {
    let AutoOrder::Set { simple, thinking } = order else {
        config.forget_choices();
        return buadive_core::sayf!("Choix conseillés remis. {}", "Recommended choices restored. {}", config.auto_line());
    };
    let list: Vec<(String, String)> = crate::companion::offered_models(config, found).into_iter().map(|m| (m.id, m.name)).collect();
    let ai = config.provider.short_name();
    let mut missing = Vec::new();
    for (role, said) in [(Role::Simple, simple), (Role::Thinking, thinking)] {
        let Some(said) = said else { continue };
        match names_find(said.as_str(), &list) {
            Some(id) => { let effort = config.choice(role).effort; config.choose(role, Choice { model: id, effort }); }
            None => missing.push(said.as_str().to_string()),
        }
    }
    let mut text = if missing.len() == [simple, thinking].iter().flatten().count() { String::new() } else { config.auto_line() };
    if !text.is_empty() && !config.ultra_fast_mode { text += buadive_core::persona::say("\nLe mode auto est éteint : allume-le dans Réglages, Modèle, pour t’en servir.", "\nAuto mode is off: turn it on in Settings, Model, to use it."); }
    if !missing.is_empty() {
        let has = list.iter().take(5).map(|m| m.1.as_str()).collect::<Vec<_>>().join(", ");
        let gone = missing.join(", ");
        text = [text, buadive_core::sayf!("Je ne trouve pas « {gone} » chez {ai}. Il y a : {has}.", "I can't find \"{gone}\" at {ai}. Available: {has}.")].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n");
    }
    text
}
fn names_find(said: &str, list: &[(String, String)]) -> Option<String> { buadive_core::gears::find(said, list).map(|m| m.0.clone()) }

#[test]
fn models_chosen_by_voice_are_confirmed_with_their_real_names() {
    use buadive_core::{gears, ProviderKind};
    let order = |t: &str| gears::parse(t).unwrap();
    let mut c = AppConfig { provider: ProviderKind::Claude, model: "claude-sonnet-5-6".into(), ultra_fast_mode: true, ..Default::default() };
    let said = set_models(&mut c, order("Pour les trucs simples utilise Sonnet, pour réfléchir utilise Opus"), &[]);
    assert_eq!(said, "Sonnet 5.6 pour les demandes simples, Opus 5.6 quand il faut réfléchir ou quand ça bloque.");
    // Chez Google, Opus et Sonnet ne sont pas forcément proposés : la liste réelle décide.
    let google = [("gemini-helium", "Gemini Helium"), ("gemini-4-carbon", "Gemini Carbon")].map(|(id, name)| buadive_providers::ModelInfo { id: id.into(), name: name.into(), description: String::new(), supported_efforts: vec![] });
    c.provider = ProviderKind::Antigravity;
    let said = set_models(&mut c, order("Pour réfléchir utilise Carbon"), &google);
    assert!(said.contains("Helium") && said.contains("Carbon") && !said.contains("Opus"), "{said}");
    let said = set_models(&mut c, order("Pour réfléchir utilise Opus"), &google);
    assert!(said.contains("Je ne trouve pas « opus »") && c.models().1 == "gemini-4-carbon", "{said}");
    c.provider = ProviderKind::Claude;
    assert_eq!(c.models(), ("claude-sonnet-5-6".into(), "claude-opus-5-6".into()));
    assert!(set_models(&mut c, order("Remets les modèles conseillés"), &[]).contains("Haiku 5.5"));
    c.ultra_fast_mode = false;
    assert!(set_models(&mut c, order("Pour réfléchir utilise Opus"), &[]).contains("éteint"));
}

/// Returns whether the setting changed.
fn set_notch(config: &mut AppConfig, command: AppCommand) -> bool {
    let hide = command == AppCommand::HideNotch;
    std::mem::replace(&mut config.hide_notch, hide) != hide
}

#[test]
fn notch_commands_change_the_setting_once() {
    let mut config = AppConfig::default();
    assert!(!set_notch(&mut config, AppCommand::ShowNotch), "already visible");
    assert!(set_notch(&mut config, AppCommand::HideNotch) && config.hide_notch);
    assert!(!set_notch(&mut config, AppCommand::HideNotch), "nothing to save the second time");
    assert!(set_notch(&mut config, AppCommand::ShowNotch) && !config.hide_notch);
}

#[test]
#[ignore = "writes the settings file: point APPDATA at a temporary folder first"]
fn commands_reach_the_microphone_the_saved_settings_and_the_window() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let hub = SteeringHub::new();
    let voice = VoiceEngine::start(AppConfig::default().voice, hub.clone());
    let config = Arc::new(RwLock::new(AppConfig::default()));
    let open = Arc::new(AtomicBool::new(false));
    spawn(&rt, &hub, voice.clone(), Arc::clone(&config), Arc::clone(&open));
    voice.start_listening();

    let commands = buadive_core::app_command::parse("Stop listening, hide the notch and open BUA Dive").unwrap();
    assert!(hub.send_app_commands(&commands));
    for _ in 0..50 {
        if open.load(Ordering::SeqCst) { break; }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(open.load(Ordering::SeqCst));
    assert!(!voice.is_listening());
    assert!(config.read().hide_notch && AppConfig::load().hide_notch);
}
