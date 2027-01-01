//! Le son du PC : qui en fait, et ce qui passe. On lit seulement le niveau de chaque appli et le titre
//! que l'appli donne à Windows. Rien n'est écouté, rien n'est enregistré.
use buadive_core::sayf;
use buadive_core::persona::say;
use buadive_core::daily::{routines::list, Move};
use buadive_core::daily::volume::Level;
use std::time::Duration;

/// Une appli qui fait du son en ce moment. `level` va de 0 à 1.
#[derive(Debug, Clone, PartialEq)]
pub struct Loud { pub app: String, pub pid: u32, pub level: f32 }

/// Ce qu'une appli dit jouer (Spotify, un navigateur, VLC...).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Track { pub app: String, pub title: String, pub artist: String, pub playing: bool, pub current: bool }

impl Track {
    fn said(&self) -> String {
        match (self.title.trim(), self.artist.trim()) {
            ("", _) => self.app.clone(),
            (t, "") => sayf!("« {t} » sur {}", "\"{t}\" on {}", self.app),
            (t, a) if t.contains(a) => sayf!("« {t} » sur {}", "\"{t}\" on {}", self.app),
            (t, a) => sayf!("« {t} », {a}, sur {}", "\"{t}\", {a}, on {}", self.app),
        }
    }
}

/// En dessous, c'est du silence avec un peu de souffle.
const HEARD: f32 = 0.004;

/// « OperaSoftware.OperaGXWebBrowser.1689 », « SpotifyAB.SpotifyMusic_zpd!Spotify », « chrome.exe ».
pub fn app_name(id: &str) -> String {
    let low = id.to_lowercase();
    for (key, name) in [("spotify", "Spotify"), ("operagx", "Opera GX"), ("opera", "Opera"), ("chrome", "Chrome"), ("msedge", "Edge"), ("microsoftedge", "Edge"), ("308046b0af4a39cb", "Firefox"), ("firefox", "Firefox"),
        ("brave", "Brave"), ("vivaldi", "Vivaldi"), ("vlc", "VLC"), ("deezer", "Deezer"), ("zunemusic", say("Lecteur multimédia", "Media Player")), ("zunevideo", say("Films et TV", "Movies & TV")), ("discord", "Discord"), ("applemusic", "Apple Music"), ("itunes", "iTunes"),
        ("steam", "Steam"), ("netflix", "Netflix"), ("tidal", "Tidal"), ("whatsapp", "WhatsApp"), ("mspaint", "Paint"), ("winword", "Word"), ("powerpnt", "PowerPoint"), ("chatgpt", "ChatGPT"), ("capcut", "CapCut"), ("obs64", "OBS"), ("javaw", "Minecraft (Java)"), ("robloxplayer", "Roblox"), ("robloxstudio", "Roblox Studio"), ("calculatorapp", say("Calculatrice", "Calculator")), ("notepad", say("Bloc-notes", "Notepad"))] {
        if low.contains(key) { return name.into(); }
    }
    let last = low.rsplit(['!', '\\', '/']).next().unwrap_or(&low);
    let last = last.strip_suffix(".exe").unwrap_or(last);
    let mut c = last.chars();
    c.next().map_or_else(|| say("Une appli", "An app").into(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}

/// « Qui fait du bruit ? »
pub fn who(loud: &[Loud], tracks: &[Track]) -> String {
    let mut names: Vec<String> = Vec::new();
    for l in loud.iter().filter(|l| l.level >= HEARD) {
        let said = tracks.iter().find(|t| t.playing && t.app == l.app && !t.title.trim().is_empty()).map_or_else(|| l.app.clone(), Track::said);
        if !names.contains(&said) { names.push(said); }
    }
    match names.len() {
        0 => match tracks.iter().find(|t| t.playing) {
            // L'appli dit jouer, mais rien ne sort : volume coupé, ou passage silencieux.
            Some(t) => sayf!("{} est en lecture, mais aucun son ne sort.", "{} is playing, but no sound comes out.", t.said()),
            None => say("Aucune appli ne fait de son en ce moment.", "No app is making sound right now.").into(),
        },
        1 => sayf!("Le son vient de : {}.", "The sound comes from: {}.", names[0]),
        _ => sayf!("Le son vient de : {}.", "The sound comes from: {}.", list(&names)),
    }
}

/// « C'est quoi cette musique ? »
pub fn title(tracks: &[Track], loud: &[Loud]) -> String {
    let best = tracks.iter().filter(|t| !t.title.trim().is_empty()).max_by_key(|t| (t.playing, t.current));
    match best {
        Some(t) if t.playing => sayf!("C'est {}.", "It's {}.", t.said()),
        Some(t) => sayf!("Rien ne joue. En pause : {}.", "Nothing is playing. Paused: {}.", t.said()),
        None => match loud.iter().find(|l| l.level >= HEARD) {
            Some(l) => sayf!("Le son vient de {}, mais l'appli ne donne pas le titre.", "The sound comes from {}, but the app doesn't give the title.", l.app),
            None => say("Rien ne joue en ce moment.", "Nothing is playing right now.").into(),
        },
    }
}

/// La demande lance ou coupe de la musique ou une vidéo : vérifier le son avant de dire que c'est fait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wish { Plays, Silent }
pub fn wish(goal: &str) -> Option<Wish> {
    let text = buadive_core::french::request(goal);
    let words: Vec<&str> = text.split(' ').collect();
    let about = words.iter().any(|w| matches!(*w, "musique" | "musiques" | "chanson" | "morceau" | "playlist" | "album" | "titre" | "video" | "clip" | "radio" | "podcast" | "film" | "episode" | "song" | "music" | "spotify" | "deezer" | "son"));
    if !about || words.len() > 25 { return None; }
    let verb = words[0];
    let has = |w: &str| words.contains(&w);
    if has("pause") || (matches!(verb, "coupe" | "arrete" | "stoppe" | "stop" | "pause") && !has("volume")) { return Some(Wish::Silent); }
    // « Mets le son moins fort », « cherche une vidéo » ne lancent rien.
    if ["fort", "volume", "moins", "file", "attente", "plein", "ecran", "sous", "titres", "cote", "vue", "en"].iter().any(|w| has(w)) { return None; }
    matches!(verb, "mets" | "remets" | "joue" | "lance" | "relance" | "play" | "ecoute" | "reprends").then_some(Wish::Plays)
}

#[cfg(windows)]
mod live {
    use super::*;
    use windows::core::Interface;
    use windows::Media::Control::{GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status};
    use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
    use windows::Win32::Media::Audio::*;
    use windows::Win32::System::Com::*;

    /// COM ouvert sur ce fil le temps d'une lecture.
    pub(crate) struct Com(bool);
    impl Com { pub(crate) fn open() -> Self { Self(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok()) } }
    impl Drop for Com { fn drop(&mut self) { if self.0 { unsafe { CoUninitialize() } } } }

    unsafe fn meters() -> windows::core::Result<Vec<(u32, IAudioMeterInformation)>> {
        unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            // Le casque et les enceintes : une appli peut jouer ailleurs que sur la sortie habituelle.
            let devices = all.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            let mut out = Vec::new();
            for d in 0..devices.GetCount()?.min(8) {
                let Ok(manager) = devices.Item(d).and_then(|d| d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)) else { continue };
                let Ok(sessions) = manager.GetSessionEnumerator() else { continue };
                for i in 0..sessions.GetCount()?.min(64) {
                    let Ok(one) = sessions.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                    if one.GetState().is_ok_and(|s| s != AudioSessionStateActive) { continue; }
                    // Les sons de Windows lui-même n'ont pas de programme.
                    let pid = one.GetProcessId().unwrap_or(0);
                    if pid != 0 && let Ok(meter) = one.cast::<IAudioMeterInformation>() { out.push((pid, meter)); }
                }
            }
            Ok(out)
        }
    }

    /// Écoute le niveau pendant `during`. S'arrête dès qu'un son est net si `quick`.
    pub fn loud(during: Duration, quick: bool) -> Vec<Loud> {
        let _com = Com::open();
        let Ok(meters) = (unsafe { meters() }) else { return vec![] };
        let mut peaks = vec![0f32; meters.len()];
        let end = std::time::Instant::now() + during;
        loop {
            for ((_, m), p) in meters.iter().zip(&mut peaks) { *p = p.max(unsafe { m.GetPeakValue() }.unwrap_or(0.)); }
            if std::time::Instant::now() >= end || (quick && peaks.iter().any(|p| *p >= HEARD)) { break; }
            std::thread::sleep(Duration::from_millis(40));
        }
        let mut out: Vec<Loud> = Vec::new();
        for ((pid, _), level) in meters.iter().zip(peaks) {
            // Sky lui-même ne compte pas.
            if *pid == std::process::id() { continue; }
            let app = app_name(&buadive_cursor::desk::exe_of(*pid).unwrap_or_default());
            match out.iter_mut().find(|l| l.app == app) { Some(l) => l.level = l.level.max(level), None => out.push(Loud { app, pid: *pid, level }) }
        }
        out.sort_by(|a, b| b.level.total_cmp(&a.level));
        out
    }

    fn sessions() -> windows::core::Result<Vec<(Session, bool)>> {
        let manager = Manager::RequestAsync()?.get()?;
        let current = manager.GetCurrentSession().ok().and_then(|s| s.SourceAppUserModelId().ok());
        let all = manager.GetSessions()?;
        Ok((0..all.Size()?).filter_map(|i| all.GetAt(i).ok()).map(|s| { let mine = current.is_some() && s.SourceAppUserModelId().ok() == current; (s, mine) }).collect())
    }
    fn plays(s: &Session) -> bool { s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|s| s == Status::Playing) }

    /// Ce qui joue, sinon ce que Windows met en avant.
    pub fn playing_first() -> Option<Session> {
        let all = sessions().ok()?;
        all.iter().filter(|(s, _)| plays(s)).max_by_key(|(_, c)| *c).or_else(|| all.iter().max_by_key(|(_, c)| *c)).map(|(s, _)| s.clone())
    }

    pub fn tracks() -> Vec<Track> {
        let _com = Com::open();
        sessions().unwrap_or_default().iter().map(|(s, current)| {
            let app = s.SourceAppUserModelId().map(|h| app_name(&h.to_string_lossy())).unwrap_or_default();
            let info = s.TryGetMediaPropertiesAsync().and_then(|p| p.get());
            let text = |r: windows::core::Result<windows::core::HSTRING>| r.map(|h| h.to_string_lossy()).unwrap_or_default();
            let (title, artist) = info.map(|p| (text(p.Title()), text(p.Artist()))).unwrap_or_default();
            Track { app, title, artist, playing: plays(s), current: *current }
        }).collect()
    }

    pub fn media_of(what: Move, app: &str) -> Option<bool> {
        buadive_core::halt::check("lecture").ok()?;
        let _com = Com::open();
        let all: Vec<Session> = sessions().ok()?.into_iter().map(|(s, _)| s).filter(|s| s.SourceAppUserModelId().is_ok_and(|h| is_player(&app_name(&h.to_string_lossy()), app))).collect();
        let first = all.first()?;
        let wait = |ok: &dyn Fn() -> bool| (0..30).any(|_| { if ok() { return true; } std::thread::sleep(Duration::from_millis(50)); false });
        match what {
            Move::Pause => {
                let playing: Vec<&Session> = all.iter().filter(|s| plays(s)).collect();
                if playing.is_empty() { return Some(false); }
                for s in &playing { let _ = s.TryPauseAsync(); }
                wait(&|| playing.iter().all(|s| !plays(s))).then_some(true)
            }
            Move::Play => {
                if all.iter().any(plays) { return Some(false); }
                let _ = first.TryPlayAsync();
                wait(&|| plays(first)).then_some(true)
            }
            Move::Next => { let _ = first.TrySkipNextAsync(); Some(true) }
            Move::Previous => { let _ = first.TrySkipPreviousAsync(); Some(true) }
        }
    }

    /// Volume du PC ou d'une appli, de 0 à 100. Rend la valeur obtenue, et si le son est coupé.
    pub fn volume(level: Level, app: Option<&str>) -> windows::core::Result<Option<(u8, bool)>> {
        if buadive_core::halt::check("son").is_err() { return Ok(None); }
        let _com = Com::open();
        let next = |now: f32| match level { Level::By(d) => (now + f32::from(d) / 100.).clamp(0., 1.), Level::To(v) => f32::from(v) / 100., _ => now };
        let mute = |was: bool| match level { Level::Mute => true, Level::Unmute | Level::To(_) => false, Level::By(d) => was && d < 0 };
        unsafe {
            let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let Some(app) = app else {
                let v: IAudioEndpointVolume = all.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
                v.SetMasterVolumeLevelScalar(next(v.GetMasterVolumeLevelScalar()?), std::ptr::null())?;
                v.SetMute(mute(v.GetMute()?.as_bool()), std::ptr::null())?;
                return Ok(Some(((v.GetMasterVolumeLevelScalar()? * 100.).round() as u8, v.GetMute()?.as_bool())));
            };
            let devices = all.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            let mut got = None;
            for d in 0..devices.GetCount()?.min(8) {
                let Ok(sessions) = devices.Item(d).and_then(|d| d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)).and_then(|m| m.GetSessionEnumerator()) else { continue };
                for i in 0..sessions.GetCount()?.min(64) {
                    let Ok(one) = sessions.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                    let pid = one.GetProcessId().unwrap_or(0);
                    if pid == 0 || !is_player(&app_name(&buadive_cursor::desk::exe_of(pid).unwrap_or_default()), app) { continue; }
                    let v: ISimpleAudioVolume = one.cast()?;
                    v.SetMasterVolume(next(v.GetMasterVolume()?), std::ptr::null())?;
                    v.SetMute(mute(v.GetMute()?.as_bool()), std::ptr::null())?;
                    got = Some(((v.GetMasterVolume()? * 100.).round() as u8, v.GetMute()?.as_bool()));
                }
            }
            Ok(got)
        }
    }

    /// `Some(vrai)` : fait et vérifié. `Some(faux)` : c'était déjà le cas. `None` : aucune appli ne répond, essayer autrement.
    pub fn media(what: Move) -> Option<bool> {
        buadive_core::halt::check("lecture").ok()?;
        let _com = Com::open();
        let all = sessions().ok().filter(|a| !a.is_empty())?;
        let title = |s: &Session| s.TryGetMediaPropertiesAsync().and_then(|p| p.get()).and_then(|p| p.Title()).ok();
        let wait = |ok: &dyn Fn() -> bool| (0..30).any(|_| { if ok() { return true; } std::thread::sleep(Duration::from_millis(50)); false });
        // Celle qui joue d'abord, puis celle que Windows met en avant.
        let best = |playing: bool| all.iter().filter(|(s, _)| plays(s) == playing).max_by_key(|(_, c)| *c).map(|(s, _)| s);
        match what {
            Move::Pause => {
                let playing: Vec<&Session> = all.iter().map(|(s, _)| s).filter(|s| plays(s)).collect();
                if playing.is_empty() { return Some(false); }
                for s in &playing { let _ = s.TryPauseAsync(); }
                wait(&|| playing.iter().all(|s| !plays(s))).then_some(true)
            }
            Move::Play => {
                if best(true).is_some() { return Some(false); }
                let s = best(false)?;
                let _ = s.TryPlayAsync();
                wait(&|| plays(s)).then_some(true)
            }
            Move::Next | Move::Previous => {
                let s = best(true).or(best(false))?;
                let can = s.GetPlaybackInfo().and_then(|i| i.Controls()).and_then(|c| if what == Move::Next { c.IsNextEnabled() } else { c.IsPreviousEnabled() }).unwrap_or(false);
                if !can { return None; }
                let before = title(s);
                let _ = if what == Move::Next { s.TrySkipNextAsync() } else { s.TrySkipPreviousAsync() };
                // Le titre peut rester le même (retour au début du morceau) : la demande est partie, ne pas la refaire.
                wait(&|| title(s) != before);
                Some(true)
            }
        }
    }
}

#[cfg(windows)]
pub(crate) use live::{playing_first, Com};

/// Une appli nommée par l'utilisateur, ou « YouTube » pour ce qui joue dans un navigateur.
pub fn is_player(track_app: &str, said: &str) -> bool {
    let (app, said) = (buadive_core::french::fold(track_app), buadive_core::french::fold(said));
    if said.is_empty() { return true; }
    let browser = ["opera", "chrome", "edge", "firefox", "brave", "vivaldi"].iter().any(|b| app.contains(b));
    if ["youtube", "video", "navigateur", "netflix", "twitch"].iter().any(|w| said.contains(w)) { return browser; }
    app.contains(&said) || said.contains(&app)
}

#[test]
fn a_named_player_is_found() {
    assert!(is_player("Spotify", "Spotify") && is_player("Opera GX", "la vidéo YouTube") && is_player("Opera GX", "Opera"));
    assert!(!is_player("Spotify", "YouTube") && !is_player("Opera GX", "Spotify"));
}

/// Lecture ou pause d'une appli précise, sans toucher à la souris ni au clavier.
/// `Some(vrai)` : fait et vérifié. `Some(faux)` : c'était déjà le cas. `None` : cette appli ne répond pas à Windows.
pub async fn media_of(what: Move, app: &str) -> Option<bool> {
    #[cfg(windows)]
    { let app = app.to_string(); off_thread(move || live::media_of(what, &app)).await.flatten() }
    #[cfg(not(windows))]
    { let _ = (what, app); None }
}

#[cfg(windows)]
async fn off_thread<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    tokio::time::timeout(Duration::from_secs(4), buadive_core::halt::blocking(f)).await.ok()?.ok()
}

/// Lit le son et les titres. `None` si Windows ne répond pas.
pub async fn now() -> Option<(Vec<Loud>, Vec<Track>)> {
    #[cfg(windows)]
    { off_thread(|| (live::loud(Duration::from_millis(600), false), live::tracks())).await }
    #[cfg(not(windows))]
    { None }
}

/// `None` : Windows ne répond pas, ou cette appli ne fait aucun son en ce moment.
pub async fn volume(level: Level, app: Option<String>) -> Option<(u8, bool)> {
    #[cfg(windows)]
    { off_thread(move || live::volume(level, app.as_deref())).await?.ok().flatten() }
    #[cfg(not(windows))]
    { let _ = (level, app); None }
}

pub async fn media(what: Move) -> Option<bool> {
    #[cfg(windows)]
    { off_thread(move || live::media(what)).await.flatten() }
    #[cfg(not(windows))]
    { let _ = what; None }
}

/// Avant de dire « c'est lancé » : la note à donner au modèle si l'oreille n'est pas d'accord.
pub async fn check(goal: &str) -> Option<String> {
    let wish = wish(goal)?;
    #[cfg(windows)]
    {
        let (loud, tracks) = off_thread(move || {
            // Une vidéo met parfois deux secondes à partir ; une pause est immédiate.
            let loud = live::loud(Duration::from_millis(if wish == Wish::Plays { 3_000 } else { 700 }), wish == Wish::Plays);
            (loud, live::tracks())
        }).await?;
        verdict(wish, &loud, &tracks)
    }
    #[cfg(not(windows))]
    { let _ = wish; None }
}

#[cfg_attr(not(windows), allow(dead_code))]
fn verdict(wish: Wish, loud: &[Loud], tracks: &[Track]) -> Option<String> {
    let heard: Vec<&Loud> = loud.iter().filter(|l| l.level >= HEARD).collect();
    let playing: Vec<&Track> = tracks.iter().filter(|t| t.playing).collect();
    match wish {
        Wish::Plays if heard.is_empty() && playing.is_empty() => Some("No app on this PC is playing anything yet. Look at the player and press play once; do not ask the user whether it plays.".into()),
        Wish::Plays if heard.is_empty() => Some(format!("{} is in playback but no sound comes out: it may be muted or still loading. Check the player once; do not ask the user.", playing[0].app)),
        // Un jeu ou un appel peut continuer à faire du bruit : seule une lecture en cours contredit la pause.
        Wish::Silent if !playing.is_empty() => Some(format!("{} is still playing. Pause it; do not ask the user.", playing[0].app)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn l(app: &str, level: f32) -> Loud { Loud { app: app.into(), pid: 1, level } }
    fn t(app: &str, title: &str, artist: &str, playing: bool) -> Track { Track { app: app.into(), title: title.into(), artist: artist.into(), playing, current: playing } }

    #[test]
    fn says_who_makes_noise_and_what_plays() {
        let yt = t("Opera", "Lofi pour dormir", "Chillhop", true);
        assert_eq!(who(&[l("Opera", 0.3), l("Discord", 0.0)], &[yt.clone()]), "Le son vient de : « Lofi pour dormir », Chillhop, sur Opera.");
        assert_eq!(who(&[l("Discord", 0.2), l("Opera", 0.1)], &[]), "Le son vient de : Discord et Opera.");
        assert_eq!(who(&[], &[]), say("Aucune appli ne fait de son en ce moment.", "No app is making sound right now."));
        assert_eq!(who(&[l("Opera", 0.0)], &[yt.clone()]), "« Lofi pour dormir », Chillhop, sur Opera est en lecture, mais aucun son ne sort.");
        assert_eq!(title(&[t("Spotify", "Nuit", "Jul", false), yt], &[]), "C'est « Lofi pour dormir », Chillhop, sur Opera.");
        assert_eq!(title(&[t("Spotify", "Nuit", "Jul", false)], &[]), "Rien ne joue. En pause : « Nuit », Jul, sur Spotify.");
        assert_eq!(title(&[], &[l("Minecraft", 0.4)]), "Le son vient de Minecraft, mais l'appli ne donne pas le titre.");
    }

    #[test]
    fn app_ids_become_names() {
        for (id, want) in [("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", "Spotify"), (r"C:\Users\a\AppData\Local\Programs\Opera GX\opera.exe", "Opera"), ("chrome.exe", "Chrome"), (r"C:\Jeux\skyrim.exe", "Skyrim"), ("308046B0AF4A39CB", "Firefox")] {
            assert_eq!(app_name(id), want, "{id}");
        }
    }

    #[test]
    fn only_requests_that_start_or_stop_sound_are_checked() {
        for g in ["Mets la musique de Jul sur YouTube", "Lance une playlist lofi", "Relance la vidéo", "Joue un morceau de piano"] { assert_eq!(wish(g), Some(Wish::Plays), "{g}"); }
        for g in ["Mets la vidéo en pause", "Coupe la musique"] { assert_eq!(wish(g), Some(Wish::Silent), "{g}"); }
        for g in ["Mets le son moins fort", "Cherche une vidéo de chats", "Ouvre Opera", "Mets la vidéo en plein écran", "Écris une chanson", "Mets Spotify et Discord en 2"] { assert_eq!(wish(g), None, "{g}"); }
        assert!(verdict(Wish::Plays, &[], &[]).is_some() && verdict(Wish::Plays, &[l("Opera", 0.2)], &[]).is_none());
        assert!(verdict(Wish::Silent, &[l("Opera", 0.2)], &[t("Opera", "x", "", true)]).is_some() && verdict(Wish::Silent, &[l("Jeu", 0.2)], &[]).is_none());
    }
}
