//! Côté agent de l'arrêt : le dire tout de suite, comprendre une phrase que les mots ne suffisent pas à trancher,
//! répondre depuis le journal, reprendre ou abandonner. Rien ici n'agit sur le PC.
use crate::harness::AgentHarness;
use crate::{aside, jobs, panel};
use buadive_core::halt::{self, Why};
use buadive_core::mission::{self, heard::Ask, Kind};
use buadive_core::persona::say;
use buadive_core::{AppConfig, SteerEvent};
use serde_json::Value;
use std::time::Duration;

/// Au démarrage. L'ordre compte : la mission est figée avant d'être racontée.
pub fn install() {
    mission::load();
    buadive_core::zones::load();
    halt::tell_other_programs();
    halt::on_stop("mission", |why| {
        let jobs = jobs::stop_all();
        mission::stopped_by(why);
        // « Stop » alors que rien ne tourne ni n'attend n'a pas besoin d'un message.
        if mission::stopped() || jobs > 0 { panel::halted(&mission::halted_line(why)); }
    });
}

/// Une phrase inquiète pendant une action : tout est figé, une question courte au petit modèle décide.
pub async fn meaning(me: &AgentHarness, cfg: AppConfig, text: &str) {
    let sense = tokio::time::timeout(Duration::from_millis(5_500), aside::sense(me, &cfg, text)).await;
    match sense {
        // Seulement si la phrase n'était clairement pas un arrêt.
        Ok(Ok(aside::Reply::NotForMe)) => halt::go_on(),
        Ok(Ok(aside::Reply::Act)) => { halt::go_on(); aside::forward(me, text); }
        Ok(Ok(aside::Reply::Say(t))) => { halt::go_on(); panel::reply(&t); }
        // Un arrêt, une panne ou une IA trop lente : il reste arrêté et écoute.
        _ => me.hub.cancel(Why::Doubt),
    }
}

/// Questions et suite d'une mission arrêtée. Rend ce qu'il faut dire.
pub fn answer(me: &AgentHarness, ask: Ask) -> Option<String> {
    let m = mission::current();
    Some(match ask {
        Ask::Doing => m.as_ref().map(mission::say_doing).unwrap_or_else(|| jobs::status(&me.status(), None)),
        Ask::Next => m.as_ref().map(mission::say_next).unwrap_or_else(|| say("Rien de prévu.", "Nothing planned.").into()),
        Ask::Touched(only) => match m.or_else(|| mission::journal().pop()) {
            Some(m) => mission::say_touched(&m, only),
            None => say("Je n'ai encore rien fait.", "I haven't done anything yet.").into(),
        },
        Ask::Resume(ban) => { resume(me, ban.as_deref()); return None; }
        Ask::Drop => match mission::drop_it() {
            Some(g) => format!("{} « {} ». {}", say("J'abandonne", "Dropping"), panel::short(&g), say("Ce qui est fait reste fait.", "What is done stays done.")),
            None => say("Il n'y a rien en attente.", "Nothing is waiting.").into(),
        },
        Ask::Journal => book(),
        Ask::EraseJournal => if mission::erase_journal() { say("Journal effacé.", "Journal erased.").into() } else { say("Je n'ai pas réussi à effacer le journal.", "I couldn't erase the journal.").into() },
    })
}
/// « Ne va jamais dans... », « tu peux retourner dans... »
pub fn zone(ask: buadive_core::zones::heard::Ask) -> String {
    use buadive_core::zones::{self, heard::Ask::*};
    let same = |a: &str, b: &str| buadive_core::french::fold(a) == buadive_core::french::fold(b);
    let (r, said) = match ask {
        Forbid { what, folder } => (zones::change(|z| if folder { z.dossiers.push(what.clone()) } else { z.applis.push(what.clone()) }), format!("{} {what}. {}", say("Compris, je n'irai plus dans", "Got it, off limits:"), say("Dis « tu peux retourner dans… » pour lever l'interdit.", "Say \"you can go in…\" to lift it."))),
        Allow(what) => (zones::change(|z| for l in [&mut z.dossiers, &mut z.applis] { l.retain(|x| !same(x, &what) && !zones::means(x, &what)); }), format!("{} {what}.", say("Interdit levé :", "Allowed again:"))),
        Show => { let z = zones::all(); let all: Vec<String> = z.dossiers.into_iter().chain(z.applis).collect(); return if all.is_empty() { say("Rien n'est interdit pour l'instant.", "Nothing is off limits right now.").into() } else { format!("{} {}.", say("Interdits :", "Off limits:"), all.join(", ")) }; }
    };
    match r { Ok(()) => said, Err(e) => { tracing::warn!("Off limits not saved: {e}"); format!("{said} {}", say("Attention, je n'ai pas pu l'enregistrer : ça ne vaut que jusqu'à la fermeture.", "Warning: it could not be saved, so it only holds until I close.")) } }
}

/// Relance le but avec ce qui est déjà fait : l'IA relit l'écran et repart de l'étape en cours.
pub fn resume(me: &AgentHarness, ban: Option<&str>) {
    let Some(goal) = mission::resume(ban) else { return };
    let mut line = format!("{} « {} ».", say("Je reprends", "Resuming"), panel::short(&goal));
    if let Some(b) = ban { line += &format!(" {} {b}.", say("Interdit pour cette mission :", "Off limits for this mission:")); }
    panel::heard(&line);
    me.hub.send(SteerEvent::text_final(&goal, goal.split_whitespace().count()));
}

/// Les dernières missions, une ligne chacune, puis le détail de la dernière.
fn book() -> String {
    let all = mission::journal();
    let Some(last) = all.last() else { return say("Le journal est vide.", "The journal is empty.").into() };
    let when = |t: i64| chrono::DateTime::from_timestamp(t, 0).map(|d| d.with_timezone(&chrono::Local).format("%d/%m %H:%M").to_string()).unwrap_or_default();
    let lines: Vec<String> = all.iter().rev().take(6).map(|m| format!("{} · {} · {}", when(m.began), panel::short(&m.goal), match m.state {
        mission::State::Done => say("finie", "done"), mission::State::Failed => say("pas réussie", "not completed"),
        mission::State::Dropped => say("abandonnée", "dropped"), _ => say("arrêtée", "stopped"),
    })).collect();
    format!("{}\n\n{}\n{}", lines.join("\n"), say("Dernière :", "Latest:"), mission::say_touched(last, None))
}

/// Ce que fait un outil, pour le journal. Le texte tapé n'y est jamais.
pub(crate) fn kind_of(tool: &str, args: &Value) -> Kind {
    match tool {
        "wait" | "watch_dom" | "inspect" | "screenshot" | "snippet" | "list_windows" | "list_apps" | "list_files" | "read_file" | "memory_search" | "memory_read" | "memory_save" | "look_up"
            | "annotate_screen" | "highlight" | "clear_annotations" | "show_numbers" | "hide_numbers" | "clipboard_read" | "done" | "scroll" => Kind::Look,
        "open_app" | "open_url" | "open_path" => Kind::Open,
        "switch_tab" | "focus_window" | "window_control" => Kind::Window,
        "type_text" if args["press_enter"] == true => Kind::Send,
        "ask_ai" | "reply_for_me" => Kind::Send,
        "type_text" | "clipboard_write" => Kind::Write,
        "drag_drop" | "clipboard_copy_files" => Kind::File,
        "click" | "select" | "toggle" | "expand" | "click_number" | "hotkey" | "press" | "press_key" | "keypress" | "key" | "hold_key" => Kind::Click,
        _ => Kind::Other,
    }
}
/// Le fichier visé, par son nom ou son chemin tel que demandé.
pub(crate) fn file_of(tool: &str, args: &Value) -> Option<String> {
    let one = args["path"].as_str().map(str::to_string);
    match tool {
        "open_path" | "read_file" | "list_files" | "clipboard_copy_files" | "drag_drop" => one.or_else(|| args["paths"].as_array().map(|a| a.iter().filter_map(|v| v.as_str()).take(6).collect::<Vec<_>>().join(", "))).filter(|p| !p.is_empty()),
        _ => None,
    }
}
/// « Discord · @lea » : l'appli et sa fenêtre, sans le compte ni l'adresse.
pub(crate) fn place_of(snap: Option<&buadive_uia::UiSnapshot>) -> String {
    let Some(w) = snap.map(|s| &s.window) else { return String::new() };
    if w.title.trim().is_empty() { return w.process_name.trim_end_matches(".exe").to_string(); }
    let title: String = w.title.chars().take(48).collect();
    if w.title.chars().count() > 48 { format!("{}…", title.trim_end()) } else { title }
}
