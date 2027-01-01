//! De vraies fenêtres rangées dans les carrés de l'écran : tout s'ouvre en même temps, chacune se pose dès qu'elle apparaît.
use crate::executor::ToolExecutor;
use buadive_cursor::AppCatalog;

/// Ce qu'un nom dit à voix haute désigne sur ce PC.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// `launch` : nom ou chemin à lancer. `keys` : mots qui reconnaissent sa fenêtre.
    App { name: String, launch: String, keys: Vec<String> },
    Page { name: String, url: String },
}

impl Target {
    pub fn name(&self) -> &str { match self { Self::App { name, .. } | Self::Page { name, .. } => name } }
}

/// « l'appli météo » reste inconnue : rien n'est inventé.
pub fn resolve(said: &str, apps: &AppCatalog) -> Option<Target> {
    let said = said.trim();
    let low = buadive_core::french::fold(said);
    if low.len() < 2 { return None; }
    let app = |name: &str| {
        let name = name.to_string();
        Target::App { keys: crate::executor::app_window_keys(&name, apps), launch: name.clone(), name }
    };
    let fold = |s: &str| buadive_core::french::fold(s);
    // Une appli installée qui porte exactement ce nom gagne sur le site.
    if let Some(best) = apps.search(Some(said), 5).into_iter().find(|a| fold(&a.name) == low) { return Some(app(&best.name)); }
    let english = buadive_core::french::command(&format!("ouvre {said}")).and_then(|c| c.strip_prefix("open ").map(str::to_string)).unwrap_or(low.clone());
    if let Some(url) = crate::local::known_site_url(&english) { return Some(Target::Page { name: capital(said), url: url.into() }); }
    if let Some(known) = crate::local::known_desktop_app(&english) { return Some(match app(known) { Target::App { launch, keys, .. } => Target::App { name: capital(said), launch, keys }, t => t }); }
    if low.len() >= 4 && let Some(best) = apps.search(Some(said), 8).into_iter().find(|a| {
        let n = fold(&a.name);
        n.strip_prefix(&low).is_some_and(|r| r.starts_with([' ', '-', '(']) || (low.len() >= 6 && r.len() <= 6))
    }) { return Some(app(&best.name)); }
    // « jumia.ci »
    let (host, end) = low.rsplit_once('.')?;
    let fine = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.'));
    (fine(host) && (2..=6).contains(&end.len()) && end.chars().all(|c| c.is_ascii_alphabetic())).then(|| Target::Page { name: low.clone(), url: format!("https://{low}/") })
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// Le mot qui reconnaît la fenêtre d'une page.
#[cfg_attr(not(windows), allow(dead_code))]
fn site_word(name: &str, url: &str) -> Vec<String> {
    let host = url.split_once("://").map_or(url, |u| u.1).split(['/', '?', '#']).next().unwrap_or("");
    let mut labels: Vec<&str> = host.trim_start_matches("www.").split('.').collect();
    labels.pop();
    let mut out: Vec<String> = labels.last().filter(|l| l.len() >= 3).map(|l| l.to_string()).into_iter().collect();
    let name = buadive_core::french::fold(name);
    if name.len() >= 3 && !out.contains(&name) { out.push(name); }
    if host.ends_with("google.com") { out.retain(|w| w != "google"); }
    out
}

#[cfg(windows)]
pub use live::*;

#[cfg(windows)]
mod live {
    use super::*;
    use buadive_cursor::desk::{self, Before, Top};
    use buadive_cursor::squares::{self, Area};
    use parking_lot::Mutex;
    use std::time::{Duration, Instant};

    static BEFORE: Mutex<Vec<Before>> = Mutex::new(Vec::new());
    /// Pages ouvertes par Sky dans leur propre fenêtre, pour les réutiliser.
    static PAGES: Mutex<Vec<(String, isize)>> = Mutex::new(Vec::new());
    const WAIT: Duration = Duration::from_secs(14);

    pub struct Put { pub what: Target, pub area: Area }

    fn mine(t: &Top) -> bool { t.pid == std::process::id() }
    fn browser(t: &Top) -> bool { buadive_uia::is_browser_process(&format!("{}.exe", t.program())) }

    /// Place des fenêtres déjà rangées par l'utilisateur. Une fenêtre plein écran devant : tout l'écran est à prendre.
    pub fn taken(work: Area, moving: &[Target]) -> [bool; 4] {
        let mut areas = Vec::new();
        for t in desk::windows().into_iter().filter(|t| !t.minimized) {
            if mine(&t) { continue; }
            if t.maximized || (t.area.2 >= work.2 && t.area.3 >= work.3) { break; }
            if !moving.iter().any(|m| matches!(m, Target::App { keys, .. } if belongs(&t, keys))) { areas.push(t.area); }
        }
        squares::taken(work, &areas)
    }

    fn belongs(t: &Top, keys: &[String]) -> bool {
        let program = t.program();
        if mine(t) || keys.is_empty() { return false; }
        if keys.iter().any(|k| program.contains(k.as_str())) { return true; }
        // Un onglet « Discord » n'est pas l'appli Discord.
        if browser(t) { return false; }
        let title = t.title.to_lowercase();
        keys.iter().any(|k| title.split(|c: char| !c.is_alphanumeric()).any(|w| w == k) || (k.len() >= 5 && title.contains(k.as_str())))
    }
    /// Fenêtres ouvertes d'une appli, la plus récente d'abord.
    pub fn windows_of(keys: &[String]) -> Vec<isize> { desk::windows().iter().filter(|t| belongs(t, keys)).map(|t| t.hwnd).collect() }

    /// Écran de chargement ou petite fenêtre de mise à jour : attendre la vraie.
    fn real(t: &Top) -> bool { t.sizable && !t.title.to_lowercase().contains("updater") }

    fn default_browser() -> Option<String> {
        use windows::Win32::UI::Shell::{ASSOCF_NONE, ASSOCSTR_EXECUTABLE, AssocQueryStringW};
        use windows::core::{PWSTR, w};
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        unsafe { AssocQueryStringW(ASSOCF_NONE, ASSOCSTR_EXECUTABLE, w!("https"), w!("open"), PWSTR(buf.as_mut_ptr()), &mut n) }.ok().ok()?;
        let path = String::from_utf16_lossy(&buf[..(n as usize).saturating_sub(1)]);
        std::path::Path::new(&path).exists().then_some(path)
    }

    fn open(what: &Target, apps: &AppCatalog) -> anyhow::Result<()> {
        match what {
            Target::App { launch, .. } => { apps.launch_app(launch, None)?; }
            Target::Page { url, .. } => match default_browser() {
                // Sa propre fenêtre : un onglet ne se range pas dans un carré.
                Some(exe) => {
                    let flag = if desk::stem(&exe).contains("firefox") { "-new-window" } else { "--new-window" };
                    buadive_core::halt::check("ouvrir")?;
                    std::process::Command::new(exe).args([flag, url.as_str()]).spawn()?;
                }
                None => { AppCatalog::open_url(url)?; }
            },
        }
        Ok(())
    }

    /// Ouvre ce qui manque, tout en même temps, et range chaque fenêtre. Rend ce qui n'est pas venu.
    /// Bloquant : à lancer dans un fil à part.
    pub fn arrange(puts: Vec<Put>, apps: &AppCatalog, work: Area, locked: bool, stop: &dyn Fn() -> bool) -> Vec<String> {
        let mut found: Vec<Option<isize>> = vec![None; puts.len()];
        let start = desk::windows();
        let mut used: Vec<isize> = Vec::new();
        for (i, p) in puts.iter().enumerate() {
            found[i] = match &p.what {
                Target::App { keys, .. } => start.iter().find(|t| real(t) && belongs(t, keys) && !used.contains(&t.hwnd)).map(|t| t.hwnd),
                Target::Page { url, .. } => PAGES.lock().iter().find(|(u, h)| u == url && !used.contains(h) && start.iter().any(|t| t.hwnd == *h && browser(t))).map(|(_, h)| *h),
            };
            used.extend(found[i]);
        }
        let mut failed = vec![false; puts.len()];
        // Un navigateur lancé pour lui-même et une page : la page prend une nouvelle fenêtre.
        for (i, p) in puts.iter().enumerate() {
            if found[i].is_none() && let Err(e) = open(&p.what, apps) { tracing::warn!("Tile {}: {e:#}", p.what.name()); failed[i] = true; }
        }
        let old: Vec<isize> = start.iter().map(|t| t.hwnd).collect();
        let mut placed: Vec<Option<Area>> = vec![None; puts.len()];
        let mut target: Vec<Area> = puts.iter().map(|p| p.area).collect();
        let began = Instant::now();
        let mut last = Instant::now();
        while began.elapsed() < WAIT && !stop() {
            let now = desk::windows();
            for (i, p) in puts.iter().enumerate() {
                if found[i].is_some() || failed[i] { continue; }
                let fresh = |t: &&Top| real(t) && !mine(t) && !found.contains(&Some(t.hwnd));
                let hit = match &p.what {
                    Target::App { keys, .. } => now.iter().filter(fresh).find(|t| belongs(t, keys)),
                    Target::Page { name, url } => {
                        let words = site_word(name, url);
                        let new: Vec<&Top> = now.iter().filter(fresh).filter(|t| browser(t) && !old.contains(&t.hwnd)).collect();
                        // Le titre met un instant à arriver : après deux secondes, l'ordre d'ouverture suffit.
                        new.iter().copied().find(|t| { let l = buadive_core::french::fold(&t.title); words.iter().any(|w| l.contains(w.as_str())) })
                            .or_else(|| (began.elapsed() > Duration::from_secs(2)).then(|| new.last().copied()).flatten())
                    }
                }.map(|t| t.hwnd);
                if let Some(h) = hit {
                    found[i] = Some(h);
                    if let Target::Page { url, .. } = &p.what { let mut m = PAGES.lock(); m.retain(|(u, _)| u != url); m.push((url.clone(), h)); }
                }
            }
            for i in 0..puts.len() {
                let Some(h) = found[i] else { continue };
                let off = |a: Option<Area>| a.is_none_or(|a| !squares::same(a, target[i]) && placed[i].is_none_or(|p| !squares::same(a, p)));
                // Certaines applis reprennent leur ancienne place en finissant de s'ouvrir : on repose, sans insister.
                if placed[i].is_some() && (last.elapsed() > Duration::from_millis(1_800) || !off(desk::area_of(h))) { continue; }
                if placed[i].is_none() { if let Some(b) = desk::remember(h) { BEFORE.lock().push(b); } last = Instant::now(); }
                placed[i] = desk::place(h, target[i]).or(Some(target[i]));
            }
            if (0..puts.len()).all(|i| placed[i].is_some() || failed[i]) && (found.iter().flatten().all(|h| old.contains(h)) || last.elapsed() > Duration::from_millis(1_500)) { break; }
            std::thread::sleep(Duration::from_millis(50));
        }
        // Une appli qui refuse d'être petite : ses voisines lui font de la place.
        let least: Vec<(i32, i32)> = placed.iter().zip(&target).map(|(p, t)| p.map_or((0, 0), |p| (if p.2 > t.2 + 24 { p.2 } else { 0 }, if p.3 > t.3 + 24 { p.3 } else { 0 }))).collect();
        if least.iter().any(|m| *m != (0, 0)) {
            let better = squares::fit(work, &target, &least, locked);
            for i in 0..puts.len() { if let Some(h) = found[i] && better[i] != target[i] { desk::place(h, better[i]); } }
            target = better;
        }
        let _ = target;
        puts.iter().zip(&placed).filter(|(_, p)| p.is_none()).map(|(p, _)| p.what.name().to_string()).collect()
    }

    /// « Remets comme avant » : chaque fenêtre reprend sa place d'origine. Rend le nombre remis.
    pub fn restore() -> usize {
        let list = std::mem::take(&mut *BEFORE.lock());
        let mut seen = Vec::new();
        // La toute première place compte, pas les étapes suivantes.
        list.iter().filter(|b| { let new = !seen.contains(&b.hwnd()); seen.push(b.hwnd()); new }).filter(|b| desk::put_back(b)).count()
    }
}

/// Ouvre et range des applis et des pages, avec les curseurs de couleur. Rend la phrase à dire si quelque chose manque.
#[cfg(windows)]
pub async fn side_by_side(exec: &ToolExecutor, wanted: Vec<(Target, Option<String>)>, hub: Option<buadive_core::SteeringHub>) -> Vec<String> {
    use buadive_cursor::{desk, squares};
    let work = desk::work_area();
    let targets: Vec<Target> = wanted.iter().map(|w| w.0.clone()).collect();
    let taken = taken(work, &targets);
    let auto = squares::share(work, wanted.len(), taken);
    let areas: Vec<_> = wanted.iter().zip(&auto).map(|((_, p), a)| p.as_deref().and_then(|p| squares::spot(work, p)).unwrap_or(*a)).collect();
    point_at(work, &areas);
    let puts = targets.into_iter().zip(areas).map(|(what, area)| Put { what, area }).collect();
    let apps = exec.apps.clone();
    let epoch = hub.as_ref().map(|h| h.cancel_epoch());
    buadive_core::halt::blocking(move || arrange(puts, &apps, work, taken.contains(&true), &|| hub.as_ref().map(|h| h.cancel_epoch()) != epoch)).await.unwrap_or_default()
}

/// Les curseurs de couleur vont chacun à leur carré. Décor seulement.
#[cfg(windows)]
pub fn point_at(work: buadive_cursor::squares::Area, areas: &[buadive_cursor::squares::Area]) {
    buadive_cursor::hands::show((work.0 + work.2 / 2, work.1 + work.3 / 2), areas.iter().map(|a| (a.0 + a.2 / 2, a.1 + a.3 / 2)).collect());
}

#[cfg(not(windows))]
pub async fn side_by_side(exec: &ToolExecutor, wanted: Vec<(Target, Option<String>)>, _hub: Option<buadive_core::SteeringHub>) -> Vec<String> {
    wanted.into_iter().filter(|(t, _)| match t {
        Target::App { launch, .. } => exec.apps.launch_app(launch, None).is_err(),
        Target::Page { url, .. } => AppCatalog::open_url(url).is_err(),
    }).map(|(t, _)| t.name().to_string()).collect()
}
#[cfg(not(windows))]
pub fn restore() -> usize { 0 }

#[test]
fn spoken_names_become_apps_or_pages() {
    let apps = AppCatalog::default();
    let page = |s: &str| match resolve(s, &apps) { Some(Target::Page { url, .. }) => url, other => format!("{other:?}") };
    assert_eq!(page("YouTube"), "https://www.youtube.com/");
    assert_eq!(page("ChatGPT"), "https://chatgpt.com/");
    assert_eq!(page("jumia.ci"), "https://jumia.ci/");
    assert!(matches!(resolve("Discord", &apps), Some(Target::App { keys, .. }) if keys == ["discord"]));
    assert!(matches!(resolve("la calculatrice", &apps), Some(Target::App { launch, .. }) if launch == "calculator"));
    for unknown in ["l'actu de l'IA", "un tableau", "météo", ""] { assert_eq!(resolve(unknown, &apps), None, "{unknown}"); }
    assert_eq!(site_word("YouTube", "https://www.youtube.com/"), ["youtube"]);
    assert_eq!(site_word("Gmail", "https://mail.google.com/"), ["gmail"]);
}
