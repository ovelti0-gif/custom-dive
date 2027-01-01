//! Pourquoi le PC rame : mémoire, processeur, carte graphique. Lecture seule, une seconde de mesure,
//! seulement quand on le demande.
use buadive_core::sayf;
use buadive_core::persona::say;
use std::collections::HashMap;

/// Un programme en cours, tel que Windows le donne.
#[derive(Debug, Clone, Default)]
pub struct Proc { pub pid: u32, pub parent: u32, pub name: String, pub cpu: f32, pub ram: u64, pub gpu: f32, pub window: bool }

#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub procs: Vec<Proc>,
    pub ram_total: u64, pub ram_used: u64,
    /// Processeur de tout le PC, de 0 à 100.
    pub cpu: f32,
    /// `None` : Windows ne donne pas la carte graphique de façon fiable ici.
    pub gpu: Option<f32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct App { pub name: String, pub cpu: f32, pub ram: u64, pub gpu: f32 }

/// Programmes de Windows : ils ne sont l'enfant d'aucune appli.
const SYSTEM: &[&str] = &["explorer", "services", "svchost", "wininit", "winlogon", "csrss", "smss", "system", "registry", "lsass", "userinit", "sihost", "taskhostw", "runtimebroker", "dllhost", "conhost", "cmd", "powershell", "idle", "secure system", "memory compression", "fontdrvhost", "ctfmon", "audiodg", "wmiprvse", "searchhost", "searchindexer", "startmenuexperiencehost", "shellexperiencehost", "textinputhost", "spoolsv", "msmpeng", "nissrv", "dwm"];

fn label(stem: &str) -> String {
    match stem {
        "msmpeng" | "nissrv" => say("l'antivirus de Windows", "Windows antivirus").into(),
        "dwm" => say("l'affichage de Windows", "the Windows display").into(),
        "searchindexer" | "searchhost" => say("la recherche de Windows", "Windows search").into(),
        "tiworker" | "trustedinstaller" | "wuauclt" | "mousocoreworker" => say("une mise à jour de Windows", "a Windows update").into(),
        "system" | "registry" | "svchost" | "wmiprvse" | "memory compression" | "secure system" => "Windows".into(),
        "vmmem" | "vmmemwsl" => "WSL".into(),
        _ => crate::sound::app_name(stem),
    }
}

/// Range chaque programme sous son appli : même nom, ou enfant sans fenêtre d'une appli.
pub fn apps(s: &Snapshot) -> Vec<App> {
    let by_pid: HashMap<u32, &Proc> = s.procs.iter().map(|p| (p.pid, p)).collect();
    let owner = |p: &Proc| {
        let mut at = p;
        // Un enfant sans fenêtre appartient à son parent ; huit étages suffisent, et évitent une boucle.
        for _ in 0..8 {
            if at.window || SYSTEM.contains(&at.name.as_str()) { break; }
            match by_pid.get(&at.parent) { Some(up) if up.pid != at.pid && !SYSTEM.contains(&up.name.as_str()) => at = up, _ => break }
        }
        at.name.clone()
    };
    let mut out: Vec<App> = Vec::new();
    for p in &s.procs {
        if matches!(p.name.as_str(), "" | "idle") || p.pid == 0 { continue; }
        let name = label(&owner(p));
        match out.iter_mut().find(|a| a.name == name) {
            Some(a) => { a.cpu += p.cpu; a.ram += p.ram; a.gpu += p.gpu; }
            None => out.push(App { name, cpu: p.cpu, ram: p.ram, gpu: p.gpu }),
        }
    }
    out
}

pub fn size(bytes: u64) -> String {
    let go = bytes as f64 / 1_073_741_824.;
    if go >= 1. && buadive_core::persona::english() { format!("{} GB", format!("{go:.1}").trim_end_matches(".0")) }
    else if go >= 1. { format!("{} Go", format!("{go:.1}").replace('.', ",").trim_end_matches(",0")) } else { sayf!("{} Mo", "{} MB", bytes / 1_048_576) }
}
fn percent(s: &Snapshot) -> u64 { if s.ram_total == 0 { 0 } else { s.ram_used * 100 / s.ram_total } }

/// Le coupable, en une phrase.
pub fn verdict(s: &Snapshot, me: &str) -> String {
    let apps: Vec<App> = apps(s);
    let top = |by: fn(&App) -> f64| apps.iter().filter(|a| a.name != me).max_by(|a, b| by(a).total_cmp(&by(b)));
    let ram = percent(s);
    // Le plus gênant d'abord : la mémoire pleine fige tout.
    if ram >= 88 && let Some(a) = top(|a| a.ram as f64) {
        return sayf!("Ta mémoire est presque pleine ({ram} %). Le plus gourmand : {}, {}.", "Your memory is almost full ({ram}%). The biggest user: {}, {}.", a.name, size(a.ram));
    }
    if s.cpu >= 75. && let Some(a) = top(|a| a.cpu as f64) {
        return sayf!("Ton processeur est à {:.0} %. Le plus gourmand : {}, {:.0} %.", "Your processor is at {:.0}%. The biggest user: {}, {:.0}%.", s.cpu, a.name, a.cpu.min(s.cpu));
    }
    if let Some(g) = s.gpu.filter(|g| *g >= 85.) && let Some(a) = top(|a| a.gpu as f64).filter(|a| a.gpu >= 20.) {
        return sayf!("Ta carte graphique est à {g:.0} %. Le plus gourmand : {}.", "Your graphics card is at {g:.0}%. The biggest user: {}.", a.name);
    }
    // Une appli bloquée sur un seul cœur se voit peu sur le total.
    if let Some(a) = top(|a| a.cpu as f64).filter(|a| a.cpu >= 25.) {
        return sayf!("Le PC a encore de la marge, mais {} prend {:.0} % du processeur.", "The PC still has room, but {} takes {:.0}% of the processor.", a.name, a.cpu);
    }
    let gpu = if s.gpu.is_none() { say(" Je ne peux pas lire la carte graphique.", " I can't read the graphics card.") } else { "" };
    sayf!("Rien ne force en ce moment : mémoire à {ram} %, processeur à {:.0} %.{gpu}", "Nothing is straining right now: memory at {ram}%, processor at {:.0}%.{gpu}", s.cpu)
}

/// « Combien de RAM j'utilise ? »
pub fn usage(s: &Snapshot) -> String {
    let big = apps(s).into_iter().max_by_key(|a| a.ram);
    let gpu = s.gpu.map_or(say("carte graphique : je ne peux pas la lire", "graphics card: I can't read it").to_string(), |g| sayf!("carte graphique : {g:.0} %", "graphics card: {g:.0}%"));
    let big = big.map_or(String::new(), |a| sayf!("\nLe plus gros : {}, {}.", "\nThe biggest: {}, {}.", a.name, size(a.ram)));
    sayf!("Mémoire : {} sur {} ({} %), processeur : {:.0} %, {gpu}.{big}", "Memory: {} of {} ({}%), processor: {:.0}%, {gpu}.{big}", size(s.ram_used), size(s.ram_total), percent(s), s.cpu)
}

#[cfg(windows)]
mod live {
    use super::*;
    use std::time::Duration;
    use windows::core::w;
    use windows::Win32::Foundation::{CloseHandle, FILETIME};
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    use windows::Win32::System::Performance::*;
    use windows::Win32::System::ProcessStatus::*;
    use windows::Win32::System::SystemInformation::*;
    use windows::Win32::System::Threading::*;

    fn ticks(t: FILETIME) -> u64 { (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64 }

    /// Temps de calcul utilisé depuis le lancement, et mémoire.
    fn read(pid: u32) -> Option<(u64, u64)> {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let (mut a, mut b, mut kernel, mut user) = Default::default();
            let time = GetProcessTimes(h, &mut a, &mut b, &mut kernel, &mut user).map(|_| ticks(kernel) + ticks(user)).ok();
            let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
            let ram = GetProcessMemoryInfo(h, &mut m as *mut _ as *mut PROCESS_MEMORY_COUNTERS, size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32).is_ok();
            let _ = CloseHandle(h);
            // La mémoire propre au programme, comme dans le Gestionnaire des tâches, sans compter deux fois ce qui est partagé.
            Some((time?, if ram { (if m.PrivateUsage == 0 { m.WorkingSetSize } else { m.WorkingSetSize.min(m.PrivateUsage) }) as u64 } else { 0 }))
        }
    }

    fn list() -> Vec<Proc> {
        let mut out = Vec::new();
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
            let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut more = Process32FirstW(snap, &mut e).is_ok();
            while more {
                let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
                out.push(Proc { pid: e.th32ProcessID, parent: e.th32ParentProcessID, name: buadive_cursor::desk::stem(&String::from_utf16_lossy(&e.szExeFile[..n])), ..Default::default() });
                more = Process32NextW(snap, &mut e).is_ok();
            }
            let _ = CloseHandle(snap);
        }
        out
    }

    fn system() -> (u64, u64) {
        let (mut idle, mut kernel, mut user) = Default::default();
        unsafe { let _ = GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)); }
        (ticks(idle), ticks(kernel) + ticks(user))
    }

    /// Compteurs « GPU Engine » de Windows, ceux du Gestionnaire des tâches.
    struct Gpu { query: isize, counter: isize }
    impl Gpu {
        fn open() -> Option<Self> {
            unsafe {
                let (mut query, mut counter) = (0isize, 0isize);
                if PdhOpenQueryW(None, 0, &mut query) != 0 { return None; }
                // Fermé tout seul si la suite échoue.
                let mut me = Self { query, counter: 0 };
                if PdhAddEnglishCounterW(query, w!(r"\GPU Engine(*)\Utilization Percentage"), 0, &mut counter) != 0 || PdhCollectQueryData(query) != 0 { return None; }
                me.counter = counter;
                Some(me)
            }
        }
        /// (total du moteur le plus chargé, part de chaque programme)
        fn read(&self) -> Option<(f32, HashMap<u32, f32>)> {
            unsafe {
                if PdhCollectQueryData(self.query) != 0 { return None; }
                let (mut size, mut count) = (0u32, 0u32);
                PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut size, &mut count, None);
                if size == 0 || size > 8_000_000 { return None; }
                // Aligné pour la structure.
                let mut buf = vec![0u64; size.div_ceil(8) as usize];
                if PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut size, &mut count, Some(buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W)) != 0 { return None; }
                let items = std::slice::from_raw_parts(buf.as_ptr() as *const PDH_FMT_COUNTERVALUE_ITEM_W, count as usize);
                let mut engines: HashMap<String, f32> = HashMap::new();
                let mut own: HashMap<(u32, String), f32> = HashMap::new();
                for i in items {
                    if i.FmtValue.CStatus != 0 { continue; }
                    let v = i.FmtValue.Anonymous.doubleValue as f32;
                    // pid_1234_luid_0x..._phys_0_eng_0_engtype_3D
                    let name = i.szName.to_string().unwrap_or_default();
                    let Some((pid, engine)) = name.strip_prefix("pid_").and_then(|n| n.split_once('_')).and_then(|(p, e)| Some((p.parse::<u32>().ok()?, e.to_string()))) else { continue };
                    *engines.entry(engine.clone()).or_default() += v;
                    *own.entry((pid, engine)).or_default() += v;
                }
                let total = engines.values().copied().fold(0f32, f32::max);
                let mut by_pid: HashMap<u32, f32> = HashMap::new();
                for ((pid, _), v) in own { let e = by_pid.entry(pid).or_default(); *e = e.max(v); }
                (!engines.is_empty()).then_some((total.min(100.), by_pid))
            }
        }
    }
    impl Drop for Gpu { fn drop(&mut self) { unsafe { PdhCloseQuery(self.query); } } }

    pub fn snapshot() -> Snapshot {
        let gpu = Gpu::open();
        let before: HashMap<u32, u64> = list().into_iter().filter_map(|p| Some((p.pid, read(p.pid)?.0))).collect();
        let (idle, total) = system();
        std::thread::sleep(Duration::from_millis(1_000));
        let (idle2, total2) = system();
        let span = (total2.saturating_sub(total)).max(1);
        let cpu = 100. * (1. - idle2.saturating_sub(idle) as f32 / span as f32);
        let gpu = gpu.and_then(|g| g.read());
        let windows: std::collections::HashSet<u32> = buadive_cursor::desk::windows().into_iter().map(|w| w.pid).collect();
        let mut procs = list();
        for p in &mut procs {
            p.window = windows.contains(&p.pid);
            if let Some((time, ram)) = read(p.pid) {
                p.ram = ram;
                // Né pendant la mesure : pas de point de départ.
                p.cpu = before.get(&p.pid).map_or(0., |b| 100. * time.saturating_sub(*b) as f32 / span as f32);
            }
            p.gpu = gpu.as_ref().and_then(|g| g.1.get(&p.pid)).copied().unwrap_or(0.);
        }
        let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        unsafe { let _ = GlobalMemoryStatusEx(&mut m); }
        Snapshot { procs, ram_total: m.ullTotalPhys, ram_used: m.ullTotalPhys.saturating_sub(m.ullAvailPhys), cpu: cpu.clamp(0., 100.), gpu: gpu.map(|g| g.0) }
    }
}

pub async fn snapshot() -> Option<Snapshot> {
    #[cfg(windows)]
    { tokio::time::timeout(std::time::Duration::from_secs(6), buadive_core::halt::blocking(live::snapshot)).await.ok()?.ok().filter(|s| s.ram_total > 0) }
    #[cfg(not(windows))]
    { None }
}

#[cfg(test)]
mod tests {
    use super::*;
    const GO: u64 = 1_073_741_824;
    fn p(pid: u32, parent: u32, name: &str, cpu: f32, ram: u64, window: bool) -> Proc { Proc { pid, parent, name: name.into(), cpu, ram, gpu: 0., window } }
    fn pc(procs: Vec<Proc>, used: u64, cpu: f32) -> Snapshot { Snapshot { procs, ram_total: 16 * GO, ram_used: used * GO, cpu, gpu: Some(10.) } }

    #[test]
    fn children_count_with_their_app() {
        let s = pc(vec![
            p(4, 0, "system", 1., GO / 8, false), p(10, 4, "explorer", 1., GO / 4, true),
            p(20, 10, "opera", 5., GO, true), p(21, 20, "opera", 20., 3 * GO, false), p(22, 20, "opera_crashreporter", 0., GO / 100, false),
            p(30, 10, "discord", 2., GO / 2, true), p(31, 30, "discord", 1., GO / 2, false),
            // Lancé par une appli, mais avec sa propre fenêtre : une appli à part.
            p(40, 30, "steam", 1., GO / 2, true), p(41, 40, "steamwebhelper", 1., GO / 2, false),
        ], 15, 40.);
        let all = apps(&s);
        let get = |n: &str| all.iter().find(|a| a.name == n).unwrap();
        assert!(get("Opera").ram > 4 * GO && get("Opera").cpu == 25.);
        assert_eq!((get("Discord").ram, get("Steam").ram), (GO, GO));
        assert_eq!(verdict(&s, "Custom Dive"), "Ta mémoire est presque pleine (93 %). Le plus gourmand : Opera, 4 Go.");
    }

    #[test]
    fn one_sentence_names_the_culprit() {
        let mut s = pc(vec![p(5, 0, "minecraft", 70., 4 * GO, true), p(6, 0, "msmpeng", 12., GO / 4, false)], 9, 92.);
        assert_eq!(verdict(&s, ""), "Ton processeur est à 92 %. Le plus gourmand : Minecraft, 70 %.");
        s.cpu = 40.;
        assert_eq!(verdict(&s, ""), "Le PC a encore de la marge, mais Minecraft prend 70 % du processeur.");
        s.procs[0].cpu = 3.;
        s.gpu = None;
        assert_eq!(verdict(&s, ""), "Rien ne force en ce moment : mémoire à 56 %, processeur à 40 %. Je ne peux pas lire la carte graphique.");
        s.gpu = Some(97.);
        s.procs[0].gpu = 95.;
        assert_eq!(verdict(&s, ""), "Ta carte graphique est à 97 %. Le plus gourmand : Minecraft.");
        assert_eq!(usage(&s), "Mémoire : 9 Go sur 16 Go (56 %), processeur : 40 %, carte graphique : 97 %.\nLe plus gros : Minecraft, 4 Go.");
        // Une boucle de parents ne bloque rien.
        s.procs = vec![p(1, 2, "a", 0., 1, false), p(2, 1, "b", 0., 1, false)];
        assert!(!apps(&s).is_empty());
    }
}
