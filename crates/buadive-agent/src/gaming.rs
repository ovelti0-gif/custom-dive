//! Mode jeu : propose de fermer ce qui ne sert pas, attend un oui clair, puis demande poliment à chaque appli.
//! Jamais de force. Sky, Windows, les jeux, les anti-triche et le travail peut-être pas enregistré ne sont pas proposés.
use buadive_core::sayf;
use buadive_core::persona::say;
use buadive_core::daily::{routines::list, sound_key, Said};
use parking_lot::Mutex;

/// Une appli ouverte.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Open { pub name: String, pub stem: String, pub exe: String, pub titles: Vec<String>, pub windows: Vec<(isize, u32)>, pub ram: u64 }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind { Close, Talk, Work, Never, Unknown }

/// Se rouvre comme avant : les navigateurs gardent leurs onglets.
const EASY: &[&str] = &["opera", "chrome", "msedge", "firefox", "brave", "vivaldi", "arc", "zen", "spotify", "deezer", "vlc", "whatsapp", "telegram", "slack", "teams", "ms-teams", "messenger", "signal", "skype", "zoom", "netflix", "itunes", "applemusic", "calculatorapp", "calculator", "photos", "video.ui", "microsoft.media.player", "chatgpt", "claude", "gemini", "outlook", "olk", "phoneexperiencehost", "acrobat", "acrord32", "systemsettings", "winstore.app", "disneyplus", "primevideo"];
/// Souvent utile en jouant.
const TALK: &[&str] = &["discord", "discordcanary", "discordptb", "teamspeak", "ts3client_win64", "mumble"];
const WORK: &[&str] = &["winword", "excel", "powerpnt", "onenote", "notepad", "notepad++", "wordpad", "mspaint", "paintstudio.view", "photoshop", "illustrator", "gimp", "krita", "blender", "capcut", "adobe premiere pro", "afterfx", "resolve", "code", "cursor", "devenv", "idea64", "pycharm64", "webstorm64", "studio64", "unity", "unityeditor", "unrealeditor", "robloxstudiobeta", "figma", "obs64", "obs32", "audacity", "fl64", "ableton live", "soffice", "soffice.bin", "obsidian", "notion", "windowsterminal", "cmd", "powershell", "pwsh", "conhost", "wsl", "filezilla", "taskmgr", "setup", "installer"];
const SYSTEM: &[&str] = &["explorer", "applicationframehost", "textinputhost", "shellexperiencehost", "startmenuexperiencehost", "searchhost", "lockapp", "dwm", "sihost", "securityhealthsystray", "nvidia app", "nvcontainer", "radeonsoftware", "msiafterburner", "rtss", "razer synapse 3", "lghub", "icue"];
const GAMES: &[&str] = &["steam", "steamwebhelper", "epicgameslauncher", "riotclientux", "riotclientservices", "leagueclientux", "battle.net", "eadesktop", "ealauncher", "origin", "upc", "ubisoftconnect", "galaxyclient", "xboxpcapp", "gamebar", "minecraft", "minecraftlauncher", "minecraft.windows", "javaw", "robloxplayerbeta", "osu!", "fortniteclient-win64-shipping", "valorant-win64-shipping", "playnite.desktopapp", "rockstarlauncher", "launcher"];
const CHEAT_GUARD: &[&str] = &["easyanticheat", "beservice", "battleye", "vgtray", "vgc", "faceit", "eaanticheat", "punkbuster"];

pub fn kind(o: &Open, mine: bool) -> Kind {
    let (stem, exe) = (o.stem.as_str(), o.exe.to_lowercase().replace('/', "\\"));
    if mine || stem.is_empty() || buadive_core::brand::is_own_process(stem) || SYSTEM.contains(&stem) || GAMES.contains(&stem) || CHEAT_GUARD.iter().any(|c| stem.contains(c))
        || [r"\steamapps\", r"\epic games\", r"\riot games\", r"\xboxgames\", r"\roblox\", r"\ubisoft game launcher\games\", r"\ea games\", r"\gog games\", r"\.minecraft\", r"\windows\system32\"].iter().any(|p| exe.contains(p)) && !WORK.contains(&stem) && !EASY.contains(&stem) { return Kind::Never; }
    // Le point ou l'étoile dans le titre : pas enregistré.
    if WORK.contains(&stem) || o.titles.iter().any(|t| t.starts_with(['*', '●', '•']) || t.contains("- Modifié") || t.contains("(non enregistré)")) { return Kind::Work; }
    if TALK.contains(&stem) { return Kind::Talk; }
    if EASY.contains(&stem) { Kind::Close } else { Kind::Unknown }
}

/// Ce qui sera fermé si l'utilisateur dit oui.
static PLAN: Mutex<Vec<Open>> = Mutex::new(Vec::new());

/// La question à poser, et la liste gardée pour la réponse. `None` : rien à fermer.
pub fn propose(open: Vec<Open>, mine: impl Fn(&Open) -> bool, downloading: bool) -> Result<String, String> {
    let (mut close, mut left) = (Vec::new(), Vec::new());
    for o in open {
        match kind(&o, mine(&o)) {
            // Un navigateur qui télécharge perdrait le fichier.
            Kind::Close if downloading && buadive_uia::is_browser_process(&format!("{}.exe", o.stem)) => left.push(sayf!("{} (téléchargement en cours)", "{} (download in progress)", o.name)),
            Kind::Close => close.push(o),
            Kind::Never => {}
            Kind::Talk | Kind::Unknown => left.push(o.name),
            Kind::Work => left.push(sayf!("{} (travail peut-être pas enregistré)", "{} (maybe unsaved work)", o.name)),
        }
    }
    close.sort_by_key(|o| std::cmp::Reverse(o.ram));
    let left = if left.is_empty() { String::new() } else { sayf!(" Je laisse {}.", " I'm leaving {}.", list(&left)) };
    if close.is_empty() { PLAN.lock().clear(); return Err(sayf!("Rien d'inutile à fermer.{left}", "Nothing useless to close.{left}")); }
    let names: Vec<String> = close.iter().map(|o| if o.ram > 50 << 20 { format!("{} ({})", o.name, crate::perf::size(o.ram)) } else { o.name.clone() }).collect();
    *PLAN.lock() = close;
    Ok(sayf!("Je peux fermer {}.{left} Je ferme ?", "I can close {}.{left} Close them?", list(&names)))
}

fn same(o: &Open, said: &Said) -> bool {
    let (want, name, stem) = (sound_key(&said.name), sound_key(&o.name), sound_key(&o.stem));
    !want.is_empty() && (want == name || want == stem || (want.len() >= 4 && (name.starts_with(&want) || want.starts_with(&name))))
}

/// Après le oui : (à fermer, refusées avec la raison). « et Discord aussi » ajoute, sauf ce qui ne se touche jamais.
pub fn accepted(except: &[Said], also: &[Said], open: Vec<Open>, mine: impl Fn(&Open) -> bool) -> (Vec<Open>, Vec<String>) {
    let mut out: Vec<Open> = std::mem::take(&mut *PLAN.lock()).into_iter().filter(|o| !except.iter().any(|s| same(o, s))).collect();
    let mut refused = Vec::new();
    for s in also {
        let Some(o) = open.iter().find(|o| same(o, s)) else { refused.push(sayf!("{} n'est pas ouvert", "{} is not open", s.name)); continue };
        match kind(o, mine(o)) {
            Kind::Never => refused.push(sayf!("je ne touche pas à {}", "I don't touch {}", o.name)),
            Kind::Work => refused.push(sayf!("{} a peut-être du travail pas enregistré, ferme-le toi-même", "{} may have unsaved work, close it yourself", o.name)),
            _ => if !out.iter().any(|x| x.stem == o.stem) { out.push(o.clone()) },
        }
    }
    (out, refused)
}

/// Applis ouvertes, regroupées, avec leur mémoire.
#[cfg(windows)]
pub fn open_apps(ram: &[crate::perf::App]) -> Vec<Open> {
    let mut out: Vec<Open> = Vec::new();
    for w in buadive_cursor::desk::windows() {
        let stem = w.program();
        if w.pid == std::process::id() { continue; }
        match out.iter_mut().find(|o| o.stem == stem) {
            Some(o) => { o.titles.push(w.title); o.windows.push((w.hwnd, w.pid)); }
            None => {
                let name = crate::sound::app_name(&stem);
                let ram = ram.iter().find(|a| a.name == name).map_or(0, |a| a.ram);
                out.push(Open { name, stem, exe: w.exe, titles: vec![w.title], windows: vec![(w.hwnd, w.pid)], ram });
            }
        }
    }
    out
}

/// Demande à chaque fenêtre de se fermer, attend trois secondes, dit ce qui reste.
#[cfg(windows)]
pub fn close(list_: &[Open]) -> (Vec<String>, Vec<String>) {
    use buadive_cursor::desk;
    let still = |o: &Open| desk::windows().iter().any(|w| o.windows.contains(&(w.hwnd, w.pid)));
    for o in list_ {
        let now = desk::windows();
        // Un numéro de fenêtre peut resservir : le programme doit être le même.
        for (hwnd, pid) in &o.windows { if now.iter().any(|w| w.hwnd == *hwnd && w.pid == *pid && w.program() == o.stem) { desk::ask_to_close(*hwnd); } }
    }
    for _ in 0..30 {
        if !list_.iter().any(|o| still(o)) { break; }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let (open, gone): (Vec<&Open>, Vec<&Open>) = list_.iter().partition(|o| still(o));
    (gone.iter().map(|o| o.name.clone()).collect(), open.iter().map(|o| o.name.clone()).collect())
}

pub fn report(gone: &[String], open: &[String], refused: &[String]) -> String {
    let mut out = Vec::new();
    if !gone.is_empty() { out.push(sayf!("Fermé : {}.", "Closed: {}.", list(gone))); }
    if !open.is_empty() { out.push(sayf!("Encore ouvert : {}, il attend peut-être une réponse de toi.", "Still open: {}, it may be waiting for an answer from you.", list(open))); }
    for r in refused { let mut c = r.chars(); out.push(c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str() + ".")); }
    if out.is_empty() { say("Je n'ai rien fermé.", "I closed nothing.").into() } else { out.join(" ") }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn o(stem: &str, exe: &str, title: &str) -> Open { Open { name: crate::sound::app_name(stem), stem: stem.into(), exe: exe.into(), titles: vec![title.into()], windows: vec![(1, 1)], ram: 600 << 20 } }
    fn said(n: &str) -> Said { Said { name: n.into(), ..Default::default() } }

    #[test]
    fn work_games_and_the_system_are_never_offered() {
        for (stem, exe, title, want) in [
            ("opera", r"C:\Users\a\AppData\Local\Programs\Opera\opera.exe", "YouTube - Opera", Kind::Close), ("spotify", "", "Spotify", Kind::Close), ("discord", "", "Discord", Kind::Talk),
            ("mspaint", r"C:\Program Files\WindowsApps\x\mspaint.exe", "Sans titre - Paint", Kind::Work), ("capcut", "", "CapCut", Kind::Work), ("truc", r"C:\truc\truc.exe", "*notes", Kind::Work),
            ("cs2", r"C:\Program Files (x86)\Steam\steamapps\common\cs2\cs2.exe", "Counter-Strike 2", Kind::Never), ("steam", "", "Steam", Kind::Never), ("vgtray", "", "Vanguard", Kind::Never), ("easyanticheat_eos", "", "EAC", Kind::Never),
            ("explorer", "", "Documents", Kind::Never), ("buadive", "", "BUA Dive", Kind::Never), ("inconnu", r"C:\inconnu.exe", "Inconnu", Kind::Unknown),
        ] { assert_eq!(kind(&o(stem, exe, title), false), want, "{stem}"); }
        assert_eq!(kind(&o("opera", "", ""), true), Kind::Never);
    }

    #[test]
    fn nothing_closes_without_a_yes_and_exceptions_count() {
        let open = || vec![o("opera", "", "x"), o("spotify", "", "x"), o("discord", "", "x"), o("mspaint", "", "x"), o("steam", "", "x")];
        assert_eq!(propose(open(), |_| false, false).unwrap(), "Je peux fermer Opera (600 Mo) et Spotify (600 Mo). Je laisse Discord et Paint (travail peut-être pas enregistré). Je ferme ?");
        let (list, refused) = accepted(&[said("Opéra")], &[said("Discord"), said("Steam"), said("Paint"), said("Zoom")], open(), |_| false);
        assert_eq!(list.iter().map(|o| o.name.as_str()).collect::<Vec<_>>(), ["Spotify", "Discord"]);
        assert_eq!(refused.len(), 3);
        // Un oui ne sert qu'une fois.
        assert!(accepted(&[], &[], open(), |_| false).0.is_empty());
        assert!(propose(vec![o("opera", "", "x")], |_| false, true).unwrap_err().contains("téléchargement en cours"));
        assert_eq!(report(&["Opera".into()], &["Spotify".into()], &[]), "Fermé : Opera. Encore ouvert : Spotify, il attend peut-être une réponse de toi.");
    }
}
