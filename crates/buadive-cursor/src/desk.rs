//! Les vraies fenêtres du bureau : les lister, les ranger dans un carré, les remettre comme avant.
use crate::squares::Area;
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Debug, Clone)]
pub struct Top {
    pub hwnd: isize, pub pid: u32, pub title: String,
    /// Chemin complet du programme.
    pub exe: String,
    pub class: String, pub area: Area, pub minimized: bool, pub maximized: bool,
    /// Peut changer de taille : pas un écran de chargement.
    pub sizable: bool,
}

impl Top {
    /// « opera » pour `C:\...\opera.exe`.
    pub fn program(&self) -> String { stem(&self.exe) }
}

/// Depuis quand l'utilisateur n'a touché ni souris ni clavier.
pub fn idle() -> std::time::Duration {
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    let mut i = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    let ms = unsafe { if GetLastInputInfo(&mut i).as_bool() { GetTickCount().wrapping_sub(i.dwTime) } else { 0 } };
    std::time::Duration::from_millis(ms.into())
}

pub fn stem(exe: &str) -> String {
    let file = exe.rsplit(['\\', '/']).next().unwrap_or(exe).to_lowercase();
    file.strip_suffix(".exe").unwrap_or(&file).to_string()
}

fn raw(hwnd: isize) -> HWND { HWND(hwnd as *mut _) }

pub fn exe_of(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(process);
        ok.then(|| String::from_utf16_lossy(&buf[..n as usize]))
    }
}

/// Le cadre visible, sans la bordure transparente que Windows ajoute.
fn frame(hwnd: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    unsafe {
        if DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as *mut _, size_of::<RECT>() as u32).is_err() || r.right <= r.left {
            GetWindowRect(hwnd, &mut r).ok()?;
        }
    }
    Some(r)
}
fn area(r: RECT) -> Area { (r.left, r.top, r.right - r.left, r.bottom - r.top) }
pub fn area_of(hwnd: isize) -> Option<Area> { frame(raw(hwnd)).map(area) }

/// Fenêtres d'applis visibles, de l'avant vers l'arrière. Sans le bureau, la barre des tâches ni les bulles.
pub fn windows() -> Vec<Top> {
    unsafe extern "system" fn each(hwnd: HWND, out: LPARAM) -> BOOL {
        let out = unsafe { &mut *(out.0 as *mut Vec<Top>) };
        if let Some(t) = unsafe { look(hwnd) } { out.push(t); }
        BOOL(1)
    }
    let mut out: Vec<Top> = Vec::new();
    unsafe { let _ = EnumWindows(Some(each), LPARAM(&mut out as *mut _ as isize)); }
    out
}

unsafe fn look(hwnd: HWND) -> Option<Top> {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() { return None; }
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        if ex & WS_EX_TOOLWINDOW.0 != 0 && ex & WS_EX_APPWINDOW.0 == 0 { return None; }
        if GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.0.is_null()) && ex & WS_EX_APPWINDOW.0 == 0 { return None; }
        // Fenêtre d'un autre bureau, ou appli du Store en veille : visible pour l'API, pas pour l'utilisateur.
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4);
        if cloaked != 0 { return None; }
        let mut buf = [0u16; 512];
        let n = GetClassNameW(hwnd, &mut buf).max(0) as usize;
        let class = String::from_utf16_lossy(&buf[..n]);
        if matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "NotifyIconOverflowWindow" | "Windows.UI.Core.CoreWindow") { return None; }
        let n = GetWindowTextW(hwnd, &mut buf).max(0) as usize;
        let title = String::from_utf16_lossy(&buf[..n]);
        if title.trim().is_empty() { return None; }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        // Appli du Store : la fenêtre appartient à un hôte, le vrai programme est dedans.
        if class == "ApplicationFrameWindow" && let Some(inner) = store_pid(hwnd, pid) { pid = inner; }
        Some(Top { hwnd: hwnd.0 as isize, pid, title, exe: exe_of(pid).unwrap_or_default(), class, area: frame(hwnd).map(area)?,
            minimized: IsIconic(hwnd).as_bool(), maximized: IsZoomed(hwnd).as_bool(),
            sizable: GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & (WS_THICKFRAME.0 | WS_MAXIMIZEBOX.0) != 0 })
    }
}

unsafe fn store_pid(hwnd: HWND, host: u32) -> Option<u32> {
    unsafe extern "system" fn each(child: HWND, out: LPARAM) -> BOOL {
        let out = unsafe { &mut *(out.0 as *mut (u32, Option<u32>)) };
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(child, Some(&mut pid)) };
        if pid != 0 && pid != out.0 { out.1 = Some(pid); return BOOL(0); }
        BOOL(1)
    }
    let mut out = (host, None);
    unsafe { let _ = EnumChildWindows(hwnd, Some(each), LPARAM(&mut out as *mut _ as isize)); }
    out.1
}

fn monitor(hwnd: HWND) -> Option<MONITORINFO> {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY), &mut info) }.as_bool().then_some(info)
}

/// La place utilisable de l'écran où l'utilisateur travaille, sans la barre des tâches.
pub fn work_area() -> Area { monitor(unsafe { GetForegroundWindow() }).map_or((0, 0, 1920, 1040), |m| area(m.rcWork)) }
pub fn screen_of(hwnd: isize) -> Option<Area> { monitor(raw(hwnd)).map(|m| area(m.rcMonitor)) }

pub fn alive(hwnd: isize) -> bool { unsafe { IsWindow(raw(hwnd)).as_bool() } }

/// Range la fenêtre, sans lui donner le clavier. Rend la place vraiment prise : certaines applis ont une taille minimale.
pub fn place(hwnd: isize, to: Area) -> Option<Area> {
    let h = raw(hwnd);
    buadive_core::halt::check("ranger").ok()?;
    unsafe {
        if IsHungAppWindow(h).as_bool() { return None; }
        if IsIconic(h).as_bool() || IsZoomed(h).as_bool() {
            let _ = ShowWindowAsync(h, SW_SHOWNOACTIVATE);
            for _ in 0..30 {
                if !IsIconic(h).as_bool() && !IsZoomed(h).as_bool() { break; }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
        // Deux passes : la bordure transparente n'est connue qu'une fois la fenêtre posée.
        for _ in 0..2 {
            let mut outer = RECT::default();
            GetWindowRect(h, &mut outer).ok()?;
            let seen = frame(h)?;
            let (l, t, r, b) = (seen.left - outer.left, seen.top - outer.top, outer.right - seen.right, outer.bottom - seen.bottom);
            let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS;
            let _ = SetWindowPos(h, None, to.0 - l, to.1 - t, to.2 + l + r, to.3 + t + b, flags);
            let want = RECT { left: to.0, top: to.1, right: to.0 + to.2, bottom: to.1 + to.3 };
            for _ in 0..12 {
                std::thread::sleep(std::time::Duration::from_millis(8));
                if frame(h).is_some_and(|f| crate::squares::same(area(f), area(want))) { break; }
            }
        }
        raise(hwnd);
        frame(h).map(area)
    }
}

/// Devant les autres, sans prendre le clavier.
pub fn raise(hwnd: isize) { if buadive_core::halt::check("montrer").is_ok() { lift(hwnd); } }
/// Nos propres fenêtres : rien à demander.
pub(crate) fn lift(hwnd: isize) {
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
    unsafe {
        let _ = SetWindowPos(raw(hwnd), HWND_TOPMOST, 0, 0, 0, 0, flags);
        let _ = SetWindowPos(raw(hwnd), HWND_NOTOPMOST, 0, 0, 0, 0, flags);
    }
}

/// Montre une fenêtre déjà ouverte.
pub fn show(hwnd: isize) {
    if buadive_core::halt::check("montrer").is_err() { return; }
    unsafe { if IsIconic(raw(hwnd)).as_bool() { let _ = ShowWindowAsync(raw(hwnd), SW_RESTORE); } }
    raise(hwnd);
}

/// Demande poliment de se fermer. L'appli garde le droit de refuser ou de poser une question.
pub fn ask_to_close(hwnd: isize) -> bool { buadive_core::halt::check("fermer").is_ok() && unsafe { PostMessageW(raw(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok() } }

#[derive(Clone)]
pub struct Before { hwnd: isize, pid: u32, place: WINDOWPLACEMENT }
impl Before { pub fn hwnd(&self) -> isize { self.hwnd } }

pub fn remember(hwnd: isize) -> Option<Before> {
    let mut place = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    let mut pid = 0;
    unsafe {
        GetWindowPlacement(raw(hwnd), &mut place).ok()?;
        GetWindowThreadProcessId(raw(hwnd), Some(&mut pid));
    }
    Some(Before { hwnd, pid, place })
}

/// Remet une fenêtre comme elle était. Faux si elle n'existe plus.
pub fn put_back(b: &Before) -> bool {
    if buadive_core::halt::check("ranger").is_err() { return false; }
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(raw(b.hwnd), Some(&mut pid));
        // Un numéro de fenêtre peut resservir pour une autre appli.
        if pid == 0 || pid != b.pid { return false; }
        let mut place = b.place;
        place.flags = WPF_ASYNCWINDOWPLACEMENT;
        if place.showCmd == SW_SHOWNORMAL.0 as u32 { place.showCmd = SW_SHOWNOACTIVATE.0 as u32; }
        if place.showCmd == SW_SHOWMINIMIZED.0 as u32 { place.showCmd = SW_SHOWMINNOACTIVE.0 as u32; }
        SetWindowPlacement(raw(b.hwnd), &place).is_ok()
    }
}

/// Un jeu, une vidéo ou une présentation prend tout l'écran.
pub fn full_screen() -> bool {
    unsafe {
        use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN};
        if SHQueryUserNotificationState().is_ok_and(|s| s == QUNS_BUSY || s == QUNS_RUNNING_D3D_FULL_SCREEN || s == QUNS_PRESENTATION_MODE) { return true; }
        let front = GetForegroundWindow();
        let mut buf = [0u16; 64];
        let n = GetClassNameW(front, &mut buf).max(0) as usize;
        if matches!(String::from_utf16_lossy(&buf[..n]).as_str(), "Progman" | "WorkerW" | "#32769" | "") { return false; }
        let (Some(r), Some(m)) = (frame(front), monitor(front)) else { return false };
        r.left <= m.rcMonitor.left && r.top <= m.rcMonitor.top && r.right >= m.rcMonitor.right && r.bottom >= m.rcMonitor.bottom && !IsZoomed(front).as_bool()
    }
}
