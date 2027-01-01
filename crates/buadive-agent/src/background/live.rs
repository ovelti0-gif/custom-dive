//! Le fil Windows : il dort jusqu'à un signal du système, la fin d'un installateur, ou l'heure de la prochaine lecture.
use super::notice::{Notice, Open, What};
use super::registry::{Registry, Win};
use super::rules;
use super::{Ask, Ways};
use buadive_cursor::desk;
use buadive_uia::{Glance, UiaEngine};
use parking_lot::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{GetCurrentThreadId, OpenProcess, PROCESS_SYNCHRONIZE};
use windows::Win32::UI::WindowsAndMessaging::*;

static THREAD: AtomicU32 = AtomicU32::new(0);
static ASKS: Mutex<Option<mpsc::Sender<Ask>>> = Mutex::new(None);
const WAKE: u32 = WM_APP + 71;
/// Lecture lente ou bloquée : la fenêtre est traitée comme illisible.
const PATIENCE: Duration = Duration::from_millis(1_800);
/// Le moteur de lecture se ferme quand plus rien n'est suivi.
const KEEP: Duration = Duration::from_secs(120);

pub fn ask(a: Ask) -> bool {
    let id = THREAD.load(Ordering::Acquire);
    id != 0 && ASKS.lock().as_ref().is_some_and(|tx| tx.send(a).is_ok()) && unsafe { PostThreadMessageW(id, WAKE, WPARAM(0), LPARAM(0)) }.is_ok()
}

pub fn start(ways: Ways) {
    let (tx, rx) = mpsc::channel();
    if ASKS.lock().replace(tx).is_some() { return; }
    let done = std::thread::Builder::new().name("background".into()).stack_size(256 * 1024).spawn(move || {
        if let Err(e) = run(ways, rx) { tracing::warn!("Background watching stopped: {e:#}"); }
        THREAD.store(0, Ordering::Release);
    });
    if let Err(e) = done { tracing::warn!("Background watching could not start: {e}"); }
}

/// Un installateur lancé depuis Téléchargements ou le dossier temporaire, ou celui de Windows.
fn installer(exe: &str) -> Option<String> {
    let low = exe.to_lowercase().replace('/', "\\");
    let file = low.rsplit('\\').next()?.trim_end_matches(".exe").to_string();
    let where_ = low.contains("\\downloads\\") || low.contains("\\téléchargements\\") || low.contains("\\temp\\");
    if !(where_ && ["setup", "install"].iter().any(|w| file.contains(w))) || file.contains("uninst") { return None; }
    let name: String = file.replace(['_', '-', '.'], " ").split_whitespace().filter(|w| !matches!(*w, "setup" | "installer" | "install" | "x64" | "x86" | "win" | "win64" | "windows" | "tmp") && !w.chars().all(|c| c.is_ascii_digit())).collect::<Vec<_>>().join(" ");
    Some(if name.is_empty() { file } else { name })
}

/// L'appli de messagerie de cette fenêtre, dans un navigateur aussi.
fn messenger(hwnd: isize) -> Option<String> {
    let w = desk::windows().into_iter().find(|w| w.hwnd == hwnd)?;
    let program = w.program();
    let title = w.title.to_lowercase();
    let known = [("discord", "Discord"), ("whatsapp", "WhatsApp"), ("telegram", "Telegram"), ("messenger", "Messenger"), ("instagram", "Instagram"), ("signal", "Signal"), ("slack", "Slack"), ("teams", "Teams")];
    known.iter().find(|(k, _)| program.contains(k) || rules::browser(&program) && title.contains(k)).map(|(_, n)| n.to_string())
}

struct Install { pid: u32, handle: HANDLE, name: String, since: Instant }
impl Drop for Install { fn drop(&mut self) { unsafe { let _ = CloseHandle(self.handle); } } }

struct Reader { engine: Option<UiaEngine>, used: Instant, rt: tokio::runtime::Runtime }
impl Reader {
    fn read(&mut self, hwnd: isize) -> Option<Glance> {
        if self.engine.is_none() { self.engine = UiaEngine::start().map_err(|e| tracing::warn!("Background reader: {e:#}")).ok(); }
        self.used = Instant::now();
        let engine = self.engine.as_ref()?;
        let out = self.rt.block_on(async { tokio::time::timeout(PATIENCE, engine.glance(hwnd, rules::known())).await });
        match out { Ok(Ok(g)) => Some(g), Ok(Err(_)) => None, /// Une appli bloquée bloquerait aussi la lecture suivante.
            Err(_) => { self.engine = None; None } }
    }
}

fn wins(ways: &Ways) -> Vec<Win> {
    let me = std::process::id();
    desk::windows().into_iter().filter(|t| t.pid != me).map(|t| Win { hwnd: t.hwnd, program: t.program(), title: t.title }).filter(|w| rules::allowed(&w.program, &w.title, |p, t| (ways.excluded)(p, t))).collect()
}

fn run(ways: Ways, asks: mpsc::Receiver<Ask>) -> anyhow::Result<()> {
    unsafe {
        let class = w!("CustomDiveBackground");
        let module = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(DefWindowProcW_), hInstance: module.into(), lpszClassName: class, ..Default::default() });
        // Jamais montrée. Une vraie fenêtre : celles « de message » ne reçoivent pas les signaux de la barre des tâches.
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW, class, w!(""), WS_POPUP, 0, 0, 0, 0, None, None, module, None)?;
        let shell = RegisterWindowMessageW(w!("SHELLHOOK"));
        if !RegisterShellHookWindow(hwnd).as_bool() { tracing::warn!("Shell signals unavailable, reading by the clock only"); }
        // Ce qu'il copie, en mémoire seulement.
        let _ = windows::Win32::System::DataExchange::AddClipboardFormatListener(hwnd);
        THREAD.store(GetCurrentThreadId(), Ordering::Release);

        let mut all = Registry::default();
        all.choices = rules::Choices::load();
        let mut reader = Reader { engine: None, used: Instant::now(), rt: tokio::runtime::Builder::new_current_thread().enable_time().build()? };
        let mut installs: Vec<Install> = Vec::new();
        let mut front = 0isize;
        // Un signal demande une lecture ; un jeu ou le plein écran les repousse toutes.
        let mut wake = Some(Instant::now() + Duration::from_secs(5));
        let mut paused = Instant::now();
        // Messageries où il peut répondre à sa place, et qui viennent de clignoter.
        let mut letters: Vec<(String, Instant)> = Vec::new();
        let mut answered: Vec<(String, Instant)> = Vec::new();
        loop {
            let now = Instant::now();
            let handles: Vec<HANDLE> = installs.iter().map(|i| i.handle).collect();
            // Un message qui attend son tour se retente, sinon on dort jusqu'à la prochaine lecture.
            let pending = super::queue(|q| q.any()) || !letters.is_empty();
            let until = wake.into_iter().chain(all.next()).min().map(|d| d.max(paused)).into_iter().chain(pending.then(|| now + Duration::from_secs(1))).min();
            let ms = until.map_or(FOREVER, |u| u.saturating_duration_since(now).as_millis().min(600_000) as u32 + 1);
            let woke = MsgWaitForMultipleObjects(if handles.is_empty() { None } else { Some(&handles) }, false, ms, QS_ALLINPUT);
            let at = woke.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
            if at < installs.len() {
                let i = installs.remove(at);
                if i.since.elapsed() > Duration::from_secs(15) && !all.choices.silent("installations") { super::post(Notice { name: i.name.clone(), what: What::Installer, open: Open::Nothing }); }
            }
            let mut changed = false;
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT { return Ok(()); }
                if msg.message == WM_CLIPBOARDUPDATE && buadive_core::copied::on() && !desk::windows().iter().any(|w| w.hwnd == front && (buadive_core::privacy::is_keeper(&w.exe, &w.title) || (ways.excluded)(&w.program(), &w.title))) && let Some(t) = buadive_cursor::copied_text() { buadive_core::copied::note(&t); }
                if msg.message == shell {
                    let (code, target) = ((msg.wParam.0 as u32) & 0x7fff, msg.lParam.0);
                    // Ouverte, fermée, passée devant, titre changé ou bouton qui clignote.
                    changed |= matches!(code, 1 | 2 | 4 | 6);
                    // Le bouton de la barre des tâches clignote : seul le nom de l'appli est lu.
                    if code == 6 && msg.wParam.0 as u32 & 0x8000 != 0 && let Some(app) = messenger(target) && buadive_core::replies::standing(&app) && !letters.iter().any(|(a, _)| *a == app) { letters.push((app, Instant::now())); }
                    if code == HSHELL_WINDOWCREATED && installs.len() < 8 && let Some(pid) = pid_of(target) && !installs.iter().any(|i| i.pid == pid)
                        && let Some(name) = desk::exe_of(pid).and_then(|e| installer(&e)) && let Ok(handle) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) { installs.push(Install { pid, handle, name, since: Instant::now() }); }
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if changed { let soon = Instant::now() + Duration::from_millis(250); wake = Some(wake.map_or(soon, |w| w.min(soon))); }
            while let Ok(a) = asks.try_recv() {
                let list = wins(&ways);
                match a {
                    Ask::Reload => all.choices = rules::Choices::load(),
                    Ask::Hold(h, on) => { all.held.retain(|x| *x != h); if on { all.held.push(h); } }
                    Ask::List(tx) => { let _ = tx.send(all.list()); }
                    Ask::Forget(tx) => { let _ = tx.send(all.forget_asked()); }
                    Ask::Front(tx) => { let _ = tx.send(all.name_at(front)); }
                    Ask::Watch(name, tx) => {
                        let hwnd = match &name { Some(n) => all.find(n), None => Some(front) };
                        let said = match hwnd.and_then(|h| list.iter().find(|w| w.hwnd == h)) {
                            Some(w) => { let g = reader.read(w.hwnd); all.watch(Instant::now(), w, g.as_ref()) }
                            None => match name { Some(n) => buadive_core::sayf!("Je ne vois pas de page {n} à l'écran ou dans sa propre fenêtre. Un onglet caché derrière un autre ne se lit pas.", "I don't see a {n} page on screen or in its own window. A tab hidden behind another one can't be read."), None => buadive_core::persona::say("Je ne surveille pas cette fenêtre.", "I don't watch that window.").into() },
                        };
                        let _ = tx.send(said);
                    }
                }
                wake = Some(Instant::now());
                paused = Instant::now();
            }
            // La dernière vraie fenêtre devant : la nôtre n'en est pas une.
            let f = GetForegroundWindow().0 as isize;
            if pid_of(f).is_some_and(|p| p != std::process::id()) { front = f; super::queue(|q| q.seen(f)); }
            let now = Instant::now();
            if wake.into_iter().chain(all.next()).min().is_some_and(|d| now >= d.max(paused)) {
                // En jeu ou en plein écran, rien ne se lit.
                if buadive_cursor::game_running() || desk::full_screen() { paused = now + Duration::from_secs(10); } else {
                    wake = None;
                    for n in all.tick(now, &wins(&ways), f, &mut |h| reader.read(h)) { super::post(n); }
                }
            }
            // Au calme seulement, et pas plus d'une fois par minute et par appli.
            letters.retain(|(_, t)| t.elapsed() < Duration::from_secs(600));
            answered.retain(|(_, t)| t.elapsed() < Duration::from_secs(60));
            if let Some(i) = letters.iter().position(|(a, _)| !answered.iter().any(|(b, _)| b == a)) && (ways.quiet)() && desk::idle() > Duration::from_secs(6) && !desk::full_screen() {
                let (app, _) = letters.remove(i);
                (ways.message)(&app);
                answered.push((app, Instant::now()));
            }
            super::flush(&ways);
            if reader.engine.is_some() && all.idle() && reader.used.elapsed() > KEEP { reader.engine = None; }
        }
    }
}
const FOREVER: u32 = u32::MAX;
#[allow(non_snake_case)]
unsafe extern "system" fn DefWindowProcW_(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> windows::Win32::Foundation::LRESULT { unsafe { DefWindowProcW(h, m, w, l) } }
fn pid_of(hwnd: isize) -> Option<u32> { let mut pid = 0; unsafe { GetWindowThreadProcessId(HWND(hwnd as *mut _), Some(&mut pid)); } (pid != 0).then_some(pid) }

#[cfg(test)]
mod tests {
    #[test]
    fn installers_are_told_from_other_programs() {
        for (exe, name) in [(r"C:\Users\x\Downloads\vlc-3.0-win64-setup.exe", Some("vlc")), (r"C:\Users\x\AppData\Local\Temp\is-1\OBS-Installer.tmp", Some("obs")), (r"C:\Program Files\App\setup.exe", None), (r"C:\Users\x\Downloads\jeu.exe", None)] {
            assert_eq!(super::installer(exe).as_deref(), name, "{exe}");
        }
    }
}
