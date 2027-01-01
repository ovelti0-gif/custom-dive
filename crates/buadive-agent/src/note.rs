//! « Mets ça dans ma note » : ajoute à la fin du Bloc-notes ouvert, et relit avant de dire que c'est fait.
use buadive_core::persona::say;
use crate::executor::ToolExecutor;
use crate::write::Sure;
use anyhow::{bail, Result};
use buadive_core::SteeringHub;
use buadive_cursor::typing::{self, Check};
use std::time::Duration;

async fn notepad(exec: &ToolExecutor) -> Option<buadive_uia::WindowInfo> {
    exec.uia.list_windows().await.ok()?.into_iter().find(|w| w.process_name.to_lowercase().trim_end_matches(".exe") == "notepad")
}

/// Une écriture à la fois : les parties d'un rapport arrivent de plusieurs chercheurs.
static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub async fn append(exec: &ToolExecutor, text: &str, hub: Option<SteeringHub>) -> Result<Sure> {
    let _turn = TURN.lock().await;
    let window = match notepad(exec).await {
        Some(w) => w,
        None => {
            exec.apps.launch_app("notepad", None)?;
            let mut found = None;
            for _ in 0..40 {
                tokio::time::sleep(Duration::from_millis(120)).await;
                found = notepad(exec).await;
                if found.is_some() { break; }
            }
            // La zone de texte arrive un instant après la fenêtre.
            tokio::time::sleep(Duration::from_millis(350)).await;
            match found { Some(w) => w, None => bail!("{}", say("Le Bloc-notes ne s'est pas ouvert.", "Notepad didn't open.")) }
        }
    };
    let h = window.hwnd;
    let before = buadive_core::halt::blocking(move || typing::read_classic(h)).await.ok().flatten();
    if let Some(before) = before {
        // Un saut de ligne seulement s'il y a déjà quelque chose.
        let gap = if before.trim().is_empty() { "" } else if before.ends_with(['\r', '\n']) { "\n" } else { "\n\n" };
        let added = format!("{gap}{}", text.trim_end());
        let (sent, after) = { let added = added.clone(); buadive_core::halt::blocking(move || (typing::append_classic(h, &added), { std::thread::sleep(Duration::from_millis(40)); typing::read_classic(h) })).await? };
        if sent && let Some(after) = after { return Ok(if typing::check(&before, &after, text) == Check::Ok { Sure::Yes } else { Sure::No }); }
    }
    buadive_cursor::focus_window_by_hwnd(h)?;
    tokio::time::sleep(Duration::from_millis(80)).await;
    buadive_cursor::send_hotkey(crate::executor::MOVE_TO_END)?;
    crate::write::write(&exec.uia, h, &window.process_name, &format!("\n{}", text.trim_end()), hub).await.map(|w| w.sure)
}
