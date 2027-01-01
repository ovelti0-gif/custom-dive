//! Les petits services : dictée, textes à soi, historique copié, texte à l'écran, moment d'une vidéo, notifications.
//! Aucun ne passe par un modèle, et rien de ce qui est lu ici ne part vers une IA.
use crate::daily::Answer::{self, Claude, Private, Quiet, Say};
use crate::executor::ToolExecutor;
use crate::write::{self, Sure};
use buadive_core::daily::extras::{self, Extra, Seek};
use buadive_core::persona::say;
use buadive_core::{copied, halt, sayf, snippets, AppConfig, SteeringHub};
use parking_lot::Mutex;
use serde_json::json;
use std::time::Duration;

/// Une phrase dictée après l'autre, dans l'ordre où elles sont dites.
static LINE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// Où la dictée écrit, et les morceaux déjà posés, pour pouvoir enlever le dernier.
struct Page { window: isize, pieces: Vec<String> }
static PAGE: Mutex<Option<Page>> = Mutex::new(None);

pub async fn act(e: Extra, text: &str, exec: &ToolExecutor, cfg: &AppConfig, hub: SteeringHub) -> Answer {
    // Seul Windows prévient quand quelque chose est copié.
    if !cfg!(windows) && matches!(e, Extra::Copied | Extra::PasteCopied(_) | Extra::KeepCopied(_)) { return Say(say("L'historique copié n'existe que sur Windows pour l'instant.", "Clipboard history only exists on Windows for now.").into()); }
    match e {
        Extra::Dictate(true) => start(exec, cfg).await,
        Extra::Dictate(false) => { extras::set_dictating(false); let n = PAGE.lock().take().map_or(0, |p| p.pieces.iter().map(|t| t.split_whitespace().count()).sum::<usize>()); Say(sayf!("Dictée finie, {n} mots.", "Dictation done, {n} words.")) }
        Extra::Dictated(t) => dictated(&t, exec, cfg, hub).await,
        Extra::Unsay => unsay(exec).await,
        Extra::Keep { name, text } => {
            let Some(text) = text.or_else(clipboard) else { return Say(say("Copie d'abord un texte.", "Copy a text first.").into()) };
            Say(match snippets::keep(&name, &text) { snippets::Kept::Yes => sayf!("Retenu. Dis « écris mon texte {name} ».", "Saved. Say \"write my text {name}\"."), snippets::Kept::Secret => say("Je ne garde pas les mots de passe ni les numéros de carte.", "I don't keep passwords or card numbers.").into(), snippets::Kept::Failed => say("Je n'ai pas réussi à l'enregistrer.", "I couldn't save it.").into() })
        }
        Extra::Put(name) => match snippets::find(&name) {
            None => Say(sayf!("Je n'ai pas de texte « {name} ». Dis « montre mes textes ».", "I have no text \"{name}\". Say \"show my texts\".")),
            Some(t) => insert(&t, exec, cfg, hub).await.map_or_else(Say, |_| Quiet),
        },
        Extra::Drop(name) => Say(if snippets::remove(&name) { sayf!("« {name} » supprimé.", "\"{name}\" deleted.") } else { sayf!("Je n'ai pas de texte « {name} ».", "I have no text \"{name}\".") }),
        Extra::Mine => { let n = snippets::names(); Private(if n.is_empty() { say("Aucun texte. Dis « retiens ce texte sous le nom signature : ... ».", "No texts yet. Say \"save this text as signature: ...\".").into() } else { n.join("\n") }) }
        Extra::Copied => { let l = copied::list(); Private(if !copied::on() { say("L'historique copié est éteint.", "Clipboard history is off.").into() } else if l.is_empty() { say("Rien de copié depuis mon démarrage.", "Nothing copied since I started.").into() } else { l.iter().take(5).enumerate().map(|(i, t)| format!("{}. {}", i + 1, short(t))).collect::<Vec<_>>().join("\n") }) }
        Extra::PasteCopied(n) => match copied::list().get(n - 1).cloned() { Some(t) => insert(&t, exec, cfg, hub).await.map_or_else(Say, |_| Quiet), None => Say(sayf!("Je n'ai pas {n} textes copiés en mémoire.", "I don't have {n} copied texts in memory.")) },
        Extra::ForgetCopied => { copied::forget(); Say(say("Historique copié effacé.", "Clipboard history erased.").into()) }
        Extra::KeepCopied(on) => { copied::set(on); Say(if on { say("OK, je retiens tes dernières copies, en mémoire seulement.", "OK, I keep your latest copies, in memory only.") } else { say("OK, je ne retiens plus ce que tu copies, et j'ai tout effacé.", "OK, I no longer keep what you copy, and I erased it all.") }.into()) }
        Extra::CopyScreen(image) => copy_screen(image, exec, cfg).await,
        Extra::Seek(s) => seek(s, text, exec, cfg).await,
        Extra::Notices | Extra::ReadNotices(_) => notices(e).await,
    }
}
fn short(t: &str) -> String { let one = t.split_whitespace().collect::<Vec<_>>().join(" "); if one.chars().count() > 70 { one.chars().take(69).collect::<String>() + "…" } else { one } }
fn clipboard() -> Option<String> { match buadive_cursor::clipboard_read(20_000).ok()? { buadive_cursor::ClipboardContent::Text(t) if !t.trim().is_empty() => Some(t), _ => None } }

/// La fenêtre devant, si l'on a le droit d'y écrire.
async fn front(exec: &ToolExecutor, cfg: &AppConfig) -> Result<buadive_uia::WindowInfo, String> {
    let w = exec.uia.foreground_window_info().await.map_err(|_| say("Je ne vois pas de fenêtre devant.", "I don't see a window in front.").to_string())?;
    if buadive_uia::is_self_window(&w) { return Err(say("Clique d'abord dans le champ où écrire.", "Click first in the field to write in.").into()); }
    if crate::fence::window(&w).is_err() || cfg.is_app_excluded(&w.process_name, &w.title) || buadive_core::privacy::is_keeper(&w.process_name, &w.title) { return Err(say("Je ne vais pas dans cette appli.", "I don't go in that app.").into()); }
    Ok(w)
}
/// Écrit dans le champ actif et relit. Jamais Entrée : rien n'est envoyé.
async fn insert(text: &str, exec: &ToolExecutor, cfg: &AppConfig, hub: SteeringHub) -> Result<isize, String> {
    let w = front(exec, cfg).await?;
    match write::write(&exec.uia, w.hwnd, &w.process_name, text, Some(hub)).await {
        Ok(r) if r.sure == Sure::No => Err(say("Le texte ne s'est pas écrit correctement. Regarde le champ.", "The text was not written correctly. Check the field.").into()),
        Ok(_) => Ok(w.hwnd),
        Err(e) if e.to_string().contains("password") => Err(say("C'est un champ de mot de passe : je n'y écris pas.", "That's a password field: I don't write there.").into()),
        Err(_) => Err(say("Je n'ai pas réussi à écrire ici. Clique dans le champ et redis-le.", "I couldn't write here. Click in the field and say it again.").into()),
    }
}

async fn start(exec: &ToolExecutor, cfg: &AppConfig) -> Answer {
    let w = match front(exec, cfg).await { Ok(w) => w, Err(e) => return Say(e) };
    *PAGE.lock() = Some(Page { window: w.hwnd, pieces: vec![] });
    extras::set_dictating(true);
    Say(say("Je t'écoute, j'écris tout. « Fin de dictée » pour finir, « efface la dernière phrase » pour corriger.", "Listening, I write everything. \"End dictation\" to finish, \"delete the last sentence\" to correct.").into())
}
/// Ce qui sépare ce morceau du précédent.
fn joined(before: Option<&String>, text: &str) -> String {
    match before { Some(b) if !b.ends_with(['\n', ' ']) && !text.starts_with(['\n', ',', '.']) => format!(" {text}"), _ => text.into() }
}
async fn dictated(text: &str, exec: &ToolExecutor, cfg: &AppConfig, hub: SteeringHub) -> Answer {
    if text.trim().is_empty() { return Quiet; }
    let _line = LINE.lock().await;
    if !extras::dictating() { return Quiet; }
    let (window, piece) = { let p = PAGE.lock(); (p.as_ref().map(|p| p.window), joined(p.as_ref().and_then(|p| p.pieces.last()), text)) };
    // Il a changé de fenêtre : la suite n'a rien à faire dans une autre appli.
    let now = exec.uia.foreground_window_info().await.map(|w| w.hwnd).ok();
    if now != window { extras::set_dictating(false); *PAGE.lock() = None; return Say(sayf!("Tu as changé de fenêtre, j'arrête la dictée. Je n'ai pas écrit : « {} »", "You switched windows, so I stopped dictation. I did not write: \"{}\"", short(text))); }
    match insert(&piece, exec, cfg, hub).await {
        Ok(_) => { if let Some(p) = PAGE.lock().as_mut() { p.pieces.push(piece); } Quiet }
        Err(why) => { extras::set_dictating(false); *PAGE.lock() = None; Say(why) }
    }
}
/// Enlève le dernier morceau, seulement s'il est encore à la fin du champ.
async fn unsay(exec: &ToolExecutor) -> Answer {
    let _line = LINE.lock().await;
    let last = PAGE.lock().as_ref().and_then(|p| p.pieces.last().cloned());
    let Some(last) = last else { return Say(say("Rien à effacer.", "Nothing to delete.").into()) };
    let plain = |t: &str| t.replace("\r\n", "\n").replace('\r', "\n").trim_end().to_string();
    let field = exec.uia.read_field(None).await.ok().and_then(|f| f.text);
    if !field.is_some_and(|f| plain(&f).ends_with(plain(&last).trim_start())) { return Say(say("Je ne retrouve pas cette phrase à la fin du champ, je ne touche à rien.", "I can't find that sentence at the end of the field, so I'm not touching anything.").into()); }
    let n = last.chars().count();
    let done = halt::blocking(move || (0..n).all(|_| buadive_cursor::send_hotkey("backspace").is_ok())).await.unwrap_or(false);
    if done { if let Some(p) = PAGE.lock().as_mut() { p.pieces.pop(); } Quiet } else { Say(say("Je n'ai pas pu tout effacer.", "I couldn't delete all of it.").into()) }
}

async fn copy_screen(image: bool, exec: &ToolExecutor, cfg: &AppConfig) -> Answer {
    let w = match front(exec, cfg).await { Ok(w) => w, Err(e) => return Say(e) };
    let mut text = String::new();
    if !image && let Ok(s) = exec.uia.snapshot_window(w.hwnd, 2_400).await { text = visible_text(&s); }
    let read = text.chars().filter(|c| c.is_alphanumeric()).count() < 20;
    if read { text = picture_text(w.hwnd).await.unwrap_or_default(); }
    if text.trim().is_empty() { return Say(say("Je n'arrive pas à lire de texte ici.", "I can't read any text here.").into()); }
    if let Err(e) = halt::check("copier").map_err(anyhow::Error::from).and_then(|_| buadive_cursor::clipboard_write_text(&text)) { tracing::warn!("Copy failed: {e:#}"); return Say(say("Le presse-papiers est occupé, réessaie.", "The clipboard is busy, try again.").into()); }
    let n = text.split_whitespace().count();
    Say(if read { sayf!("Copié : {n} mots, lus sur l'image. Relis avant de t'en servir.", "Copied: {n} words, read from the picture. Check them before use.") } else { sayf!("Copié : {n} mots.", "Copied: {n} words.") })
}
/// Le texte visible, ligne par ligne, dans l'ordre de lecture. Les boutons et les menus n'en font pas partie.
fn visible_text(s: &buadive_uia::UiSnapshot) -> String {
    let mut all: Vec<&buadive_uia::UiNode> = s.nodes.iter().filter(|n| matches!(n.role.as_str(), "text" | "heading" | "cell" | "link") && !n.is_protected && !n.rect.is_empty() && n.name.chars().any(char::is_alphanumeric)).collect();
    all.sort_by_key(|n| (n.rect.top, n.rect.left));
    let mut out: Vec<(i32, i32, String)> = Vec::new();
    for n in all {
        let name = n.name.trim();
        match out.last_mut() {
            // Le même mot vu deux fois : le lien et son texte.
            Some((_, _, l)) if l.ends_with(name) => {}
            Some((top, h, l)) if (n.rect.top - *top).abs() * 2 < *h => { l.push(' '); l.push_str(name); }
            _ => out.push((n.rect.top, (n.rect.bottom - n.rect.top).max(1), name.into())),
        }
    }
    out.into_iter().map(|(_, _, l)| l).collect::<Vec<_>>().join("\n")
}

/// Le lecteur de texte de Windows, sur ce PC. Aucune image ne sort.
async fn picture_text(hwnd: isize) -> Option<String> {
    #[cfg(windows)]
    { tokio::time::timeout(Duration::from_secs(8), halt::blocking(move || live::picture_text(hwnd))).await.ok()?.ok()?.map_err(|e| tracing::warn!("Text recognition: {e:#}")).ok() }
    #[cfg(not(windows))]
    { let _ = hwnd; None }
}

async fn seek(to: Seek, text: &str, exec: &ToolExecutor, cfg: &AppConfig) -> Answer {
    #[cfg(windows)]
    if let Ok(Ok(Some(at))) = tokio::time::timeout(Duration::from_secs(4), halt::blocking(move || live::seek(to))).await { crate::panel::heard(&clock(at)); return Quiet; }
    // Le lecteur ne répond pas à Windows : la page YouTube devant, par ses propres raccourcis ou son adresse.
    let Ok(snap) = exec.uia.snapshot_foreground(200).await else { return Claude(text.into()) };
    let address = snap.nodes.iter().find(|n| n.role == "doc").and_then(|n| n.value.clone()).unwrap_or_default();
    let Some(video) = watch_page(&address) else { return Claude(text.into()) };
    let done = match to {
        Seek::To(s) => exec.execute("open_url", &json!({ "url": format!("https://www.youtube.com/watch?v={video}&t={s}s"), "new_tab": false }), Some(&snap), cfg).await.is_ok(),
        Seek::By(d) if d.unsigned_abs() <= 300 => {
            let (n, key) = (d.unsigned_abs().div_ceil(10), if d > 0 { "l" } else { "j" });
            // Ces lettres s'écriraient dans la barre de recherche ou un commentaire.
            if snap.nodes.iter().any(|n| n.has_focus && matches!(n.role.as_str(), "edit" | "combo")) { return Claude(text.into()); }
            halt::blocking(move || (0..n).all(|_| { let ok = buadive_cursor::send_hotkey(key).is_ok(); std::thread::sleep(Duration::from_millis(60)); ok })).await.unwrap_or(false)
        }
        Seek::By(_) => return Claude(text.into()),
    };
    if done { Quiet } else { Say(say("Je n'ai pas réussi à bouger dans la vidéo.", "I couldn't move in the video.").into()) }
}
fn clock(s: u32) -> String { if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) } }
/// L'identifiant d'une vidéo YouTube, rien d'autre de l'adresse.
fn watch_page(address: &str) -> Option<String> {
    let rest = address.strip_prefix("https://")?.trim_start_matches("www.");
    let id = rest.strip_prefix("youtube.com/watch?")?.split('&').find_map(|p| p.strip_prefix("v="))?;
    (id.len() == 11 && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))).then(|| id.to_string())
}

// ----- Notifications : éteint tant qu'il ne l'a pas allumé, car ce sont des messages privés. -----

fn flag() -> std::path::PathBuf { AppConfig::config_path().with_file_name("notifications-lues") }
async fn notices(e: Extra) -> Answer {
    match e {
        Extra::ReadNotices(false) => { let gone = !flag().exists() || std::fs::remove_file(flag()).is_ok(); Say(if gone { say("OK, je ne lis plus tes notifications.", "OK, I no longer read your notifications.") } else { say("Je n'ai pas réussi à enregistrer ce réglage.", "I couldn't save that setting.") }.into()) }
        Extra::ReadNotices(true) => {
            #[cfg(windows)]
            {
                let ok = tokio::time::timeout(Duration::from_secs(60), halt::blocking(live::may_read_notices)).await;
                return Say(match ok {
                    Ok(Ok(Ok(true))) if std::fs::write(flag(), "1").is_ok() => say("OK. Dis « résume mes notifications ». Elles restent sur ton PC : aucune IA ne les lit.", "OK. Say \"summarize my notifications\". They stay on this PC: no AI reads them."),
                    Ok(Ok(Ok(false))) => say("Windows a refusé. À autoriser dans Paramètres, Confidentialité, Notifications.", "Windows refused. Allow it in Settings, Privacy, Notifications."),
                    _ => say("Windows ne me laisse pas lire les notifications sur ce PC.", "Windows won't let me read notifications on this PC."),
                }.into());
            }
            #[cfg(not(windows))]
            Say(say("Seulement sur Windows.", "Only on Windows.").into())
        }
        _ if !flag().exists() => Say(say("C'est éteint, car ce sont des messages privés. Dis « active le résumé des notifications » si tu veux.", "It's off, because those are private messages. Say \"turn on notification summary\" if you want it.").into()),
        _ => {
            #[cfg(windows)]
            if let Ok(Ok(Ok(list))) = tokio::time::timeout(Duration::from_secs(6), halt::blocking(live::notices)).await { return Private(summary(&list)); }
            Say(say("Je n'arrive pas à lire les notifications.", "I can't read the notifications.").into())
        }
    }
}
/// (appli, titre), de la plus récente à la plus ancienne : regroupées, sans le texte des messages.
fn summary(list: &[(String, String)]) -> String {
    if list.is_empty() { return say("Aucune notification.", "No notifications.").into(); }
    let mut apps: Vec<(String, usize, Vec<String>)> = Vec::new();
    for (app, title) in list {
        let i = apps.iter().position(|a| a.0 == *app).unwrap_or_else(|| { apps.push((app.clone(), 0, vec![])); apps.len() - 1 });
        apps[i].1 += 1;
        let t = short(title);
        if !t.is_empty() && t != *app && apps[i].2.len() < 4 && !apps[i].2.contains(&t) { apps[i].2.push(t); }
    }
    apps.iter().take(8).map(|(a, n, who)| format!("{a} : {n}{}", if who.is_empty() { String::new() } else { format!(" ({})", who.join(", ")) })).collect::<Vec<_>>().join("\n")
}

#[cfg(windows)]
mod live {
    use super::Seek;
    use anyhow::{Context, Result};
    use std::time::Duration;
    use windows::Foundation::Metadata::ApiInformation;
    use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::DataWriter;
    use windows::UI::Notifications::Management::{UserNotificationListener, UserNotificationListenerAccessStatus};
    use windows::UI::Notifications::NotificationKinds;

    pub fn picture_text(hwnd: isize) -> Result<String> {
        let _com = crate::sound::Com::open();
        let a = buadive_cursor::desk::area_of(hwnd).context("window gone")?;
        let engine = OcrEngine::TryCreateFromUserProfileLanguages()?;
        // Au-delà de cette taille, Windows refuse l'image : une fenêtre aussi grande est lue réduite.
        let most = OcrEngine::MaxImageDimension()? as i32;
        let (w, h) = (a.2.min(most), a.3.min(most));
        let pixels = buadive_cursor::screenshot::capture_exact(a.0, a.1, w, h)?;
        let writer = DataWriter::new()?;
        writer.WriteBytes(&pixels)?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(&writer.DetachBuffer()?, BitmapPixelFormat::Bgra8, w, h)?;
        let lines = engine.RecognizeAsync(&bitmap)?.get()?.Lines()?;
        Ok((0..lines.Size()?).filter_map(|i| lines.GetAt(i).and_then(|l| l.Text()).ok()).map(|t| t.to_string_lossy()).collect::<Vec<_>>().join("\n"))
    }

    /// `Some(position)` : demandé, et relu. `None` : ce lecteur ne se règle pas par Windows.
    pub fn seek(to: Seek) -> Option<u32> {
        buadive_core::halt::check("lecture").ok()?;
        let _com = crate::sound::Com::open();
        let s = crate::sound::playing_first()?;
        if !s.GetPlaybackInfo().and_then(|i| i.Controls()).and_then(|c| c.IsPlaybackPositionEnabled()).unwrap_or(false) { return None; }
        const TICK: i64 = 10_000_000;
        let read = || s.GetTimelineProperties().and_then(|t| Ok((t.Position()?.Duration, t.EndTime()?.Duration))).ok();
        let (now, end) = read()?;
        let want = match to { Seek::To(s) => i64::from(s) * TICK, Seek::By(d) => now + i64::from(d) * TICK }.clamp(0, if end > 0 { end } else { i64::MAX });
        if !s.TryChangePlaybackPositionAsync(want).ok()?.get().ok()? { return None; }
        // « Demandé » n'est pas « fait » : la position doit avoir bougé là où il faut.
        (0..15).any(|_| { std::thread::sleep(Duration::from_millis(80)); read().is_some_and(|(p, _)| (p - want).abs() < 4 * TICK) }).then_some((want / TICK) as u32)
    }

    fn listener() -> Result<UserNotificationListener> {
        anyhow::ensure!(ApiInformation::IsTypePresent(&"Windows.UI.Notifications.Management.UserNotificationListener".into())?, "not on this Windows");
        Ok(UserNotificationListener::Current()?)
    }
    pub fn may_read_notices() -> Result<bool> { let _com = crate::sound::Com::open(); Ok(listener()?.RequestAccessAsync()?.get()? == UserNotificationListenerAccessStatus::Allowed) }
    pub fn notices() -> Result<Vec<(String, String)>> {
        let _com = crate::sound::Com::open();
        let l = listener()?;
        anyhow::ensure!(l.GetAccessStatus()? == UserNotificationListenerAccessStatus::Allowed, "not allowed");
        let all = l.GetNotificationsAsync(NotificationKinds::Toast)?.get()?;
        let mut out = Vec::new();
        for i in 0..all.Size()?.min(200) {
            let Ok(n) = all.GetAt(i) else { continue };
            let app = n.AppInfo().and_then(|a| a.DisplayInfo()).and_then(|d| d.DisplayName()).map(|s| s.to_string_lossy()).unwrap_or_default();
            if app.is_empty() || buadive_core::zones::window(&app, "").is_err() || buadive_core::privacy::is_keeper(&app, "") { continue; }
            // La première ligne seulement : qui écrit, pas ce qui est écrit.
            let title = n.Notification().and_then(|n| n.Visual()).and_then(|v| v.Bindings()).and_then(|b| b.GetAt(0)).and_then(|b| b.GetTextElements()).and_then(|t| t.GetAt(0)).and_then(|t| t.Text()).map(|s| s.to_string_lossy()).unwrap_or_default();
            out.push((n.CreationTime().map_or(0, |t| t.UniversalTime), app, title));
        }
        out.sort_by_key(|n| std::cmp::Reverse(n.0));
        Ok(out.into_iter().map(|(_, a, t)| (a, t)).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use buadive_uia::{Rect, UiNode, UiSnapshot};
    #[test]
    fn dictated_pieces_join_like_a_text() {
        assert_eq!(joined(None, "Bonjour."), "Bonjour.");
        assert_eq!(joined(Some(&"Bonjour.".into()), "Ça va ?"), " Ça va ?");
        assert_eq!(joined(Some(&"Bonjour.\n".into()), "Ça va ?"), "Ça va ?");
    }
    #[test]
    fn the_visible_text_reads_like_the_page() {
        let n = |role: &str, name: &str, x, y| UiNode { role: role.into(), name: name.into(), rect: Rect { left: x, top: y, right: x + 50, bottom: y + 20 }, ..Default::default() };
        let s = UiSnapshot { nodes: vec![n("text", "du monde", 60, 41), n("btn", "Envoyer", 0, 80), n("heading", "Titre", 0, 0), n("text", "Bonjour", 0, 40), n("link", "ici", 0, 60), n("text", "ici", 0, 60), n("text", "—", 0, 90)], ..Default::default() };
        assert_eq!(visible_text(&s), "Titre\nBonjour du monde\nici");
    }
    #[test]
    fn only_a_real_video_page_is_moved() {
        assert_eq!(watch_page("https://www.youtube.com/watch?v=abcdefghi_1&list=x").as_deref(), Some("abcdefghi_1"));
        for a in ["https://www.youtube.com/", "https://exemple.net/watch?v=abcdefghi_1", "https://www.youtube.com/watch?v=x&t=1", ""] { assert_eq!(watch_page(a), None, "{a}"); }
        assert_eq!((clock(75), clock(3700)), ("1:15".into(), "1:01:40".into()));
    }
    #[test]
    fn notifications_are_grouped_without_their_text() {
        let l = |a: &str, t: &str| (a.to_string(), t.to_string());
        assert_eq!(summary(&[l("Discord", "Paul"), l("Discord", "Léa"), l("Courrier", ""), l("Discord", "Paul")]), "Discord : 3 (Paul, Léa)\nCourrier : 1");
        assert_eq!(summary(&[]), "Aucune notification.");
    }
}
