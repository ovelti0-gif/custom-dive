use super::{Way, KEY_PAUSE_MS};
use crate::clipboard::with_borrowed_clipboard;
use anyhow::{anyhow, bail, ensure, Result};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetWindowLongPtrW, GetWindowThreadProcessId, IsHungAppWindow, IsWindowVisible, RealGetWindowClassW,
    SendMessageTimeoutW, GUITHREADINFO, GWL_STYLE, SMTO_ABORTIFHUNG,
};

const EM_SETSEL: u32 = 0x00B1;
const EM_REPLACESEL: u32 = 0x00C2;
const WM_GETTEXT: u32 = 0x000D;
const WM_GETTEXTLENGTH: u32 = 0x000E;
const ES_PASSWORD: isize = 0x0020;
const ES_READONLY: isize = 0x0800;
const LIMIT_MS: u32 = 1_500;

/// La fenêtre enfant qui a le clavier dans l'appli visée, même si l'appli est derrière une autre.
fn focus_of(window: isize) -> Option<HWND> {
    unsafe {
        let top = if window == 0 { GetForegroundWindow() } else { HWND(window as *mut _) };
        if top.0.is_null() { return None; }
        let thread = GetWindowThreadProcessId(top, None);
        let mut info = GUITHREADINFO { cbSize: std::mem::size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        GetGUIThreadInfo(thread, &mut info).ok()?;
        (!info.hwndFocus.0.is_null()).then_some(info.hwndFocus)
    }
}

fn classes(h: HWND) -> [String; 2] {
    let text = |f: unsafe fn(HWND, &mut [u16]) -> i32| { let mut b = [0u16; 128]; let n = unsafe { f(h, &mut b) }; String::from_utf16_lossy(&b[..n.max(0) as usize]).to_lowercase() };
    unsafe fn name(h: HWND, b: &mut [u16]) -> i32 { unsafe { GetClassNameW(h, b) } }
    unsafe fn real(h: HWND, b: &mut [u16]) -> i32 { unsafe { RealGetWindowClassW(h, b) as i32 } }
    [text(name), text(real)]
}

fn style(h: HWND) -> isize { unsafe { GetWindowLongPtrW(h, GWL_STYLE) } }
fn is_edit(h: HWND) -> bool { classes(h).iter().any(|c| c == "edit" || c.starts_with("richedit")) }

/// Le Bloc-notes de Windows 11 donne parfois le clavier à une fenêtre invisible posée sur son texte : prendre alors son seul champ visible.
fn only_edit(window: isize) -> Option<HWND> {
    unsafe extern "system" fn each(h: HWND, found: LPARAM) -> BOOL {
        if unsafe { IsWindowVisible(h) }.as_bool() && is_edit(h) { unsafe { &mut *(found.0 as *mut Vec<HWND>) }.push(h); }
        true.into()
    }
    let top = if window == 0 { unsafe { GetForegroundWindow() } } else { HWND(window as *mut _) };
    if top.0.is_null() || classes(top)[0] != "notepad" { return None; }
    if focus_of(window).is_some_and(|f| f != top && !classes(f)[0].contains("inputsite") && !classes(f)[0].contains("desktopchildsitebridge")) { return None; }
    let mut found: Vec<HWND> = Vec::new();
    unsafe { let _ = EnumChildWindows(top, Some(each), LPARAM(&mut found as *mut _ as isize)); }
    if let [one] = found[..] { Some(one) } else { None }
}

fn classic(window: isize) -> Option<HWND> {
    let h = focus_of(window).filter(|h| is_edit(*h)).or_else(|| only_edit(window))?;
    (is_edit(h) && style(h) & (ES_PASSWORD | ES_READONLY) == 0 && !unsafe { IsHungAppWindow(h) }.as_bool()).then_some(h)
}

pub fn classic_field(window: isize) -> bool { classic(window).is_some() }

pub fn secret_field(window: isize) -> bool {
    focus_of(window).is_some_and(|h| classes(h).iter().any(|c| c == "edit" || c.starts_with("richedit")) && style(h) & ES_PASSWORD != 0)
}

fn send(h: HWND, msg: u32, w: usize, l: isize) -> Option<usize> {
    let mut out = 0usize;
    let sent = unsafe { SendMessageTimeoutW(h, msg, WPARAM(w), LPARAM(l), SMTO_ABORTIFHUNG, LIMIT_MS, Some(&mut out)) };
    (sent.0 != 0).then_some(out)
}

pub fn read_classic(window: isize) -> Option<String> {
    let h = classic(window)?;
    let len = send(h, WM_GETTEXTLENGTH, 0, 0)?.min(400_000);
    let mut text = vec![0u16; len + 2];
    let n = send(h, WM_GETTEXT, text.len(), text.as_mut_ptr() as isize)?;
    Some(String::from_utf16_lossy(&text[..n.min(text.len())]))
}

/// Windows veut « \r\n » dans un champ classique.
fn wide(text: &str) -> Vec<u16> { text.replace("\r\n", "\n").replace('\n', "\r\n").encode_utf16().chain([0]).collect() }

pub fn replace_classic(window: isize, from: usize, to: usize, text: &str) -> bool {
    let Some(h) = classic(window) else { return false };
    // RichEdit compte une fin de ligne pour un, un champ Edit pour deux ; `from` vient d'une lecture du même champ.
    let rich = classes(h).iter().any(|c| c.starts_with("richedit"));
    let (from, to) = if rich {
        let Some(all) = read_classic(window) else { return false };
        let units: Vec<u16> = all.encode_utf16().collect();
        let skipped = |at: usize| units[..at.min(units.len())].windows(2).filter(|w| w[0] == 13 && w[1] == 10).count();
        (from - skipped(from).min(from), to - skipped(to).min(to))
    } else { (from, to) };
    let text = wide(text);
    if buadive_core::halt::check("écrire").is_err() { return false; }
    send(h, EM_SETSEL, from, to as isize).is_some() && send(h, EM_REPLACESEL, 1, text.as_ptr() as isize).is_some()
}

/// Ajoute à la fin d'un champ classique, sans toucher au clavier ni à la fenêtre de devant.
pub fn append_classic(window: isize, text: &str) -> bool {
    let Some(h) = classic(window) else { return false };
    let text = wide(text);
    if buadive_core::halt::check("écrire").is_err() { return false; }
    // Une position au-delà de la fin place le curseur à la fin.
    send(h, EM_SETSEL, 0x7FFF_FFF0, 0x7FFF_FFF0).is_some() && send(h, EM_REPLACESEL, 1, text.as_ptr() as isize).is_some()
}

fn modifier_down() -> bool {
    [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN].iter().any(|k| unsafe { GetAsyncKeyState(k.0 as i32) } as u16 & 0x8000 != 0)
}

/// L'utilisateur tient encore Ctrl ou Maj (raccourci du micro) : attendre un peu qu'il lâche.
fn wait_for_free_keyboard() {
    let start = Instant::now();
    while modifier_down() && start.elapsed() < Duration::from_millis(1_200) { std::thread::sleep(Duration::from_millis(10)); }
}

pub fn write(window: isize, text: &str, way: Way, stop: &(dyn Fn() -> bool + Sync)) -> Result<Way> {
    let _go = buadive_core::halt::gesture()?;
    crate::ensure_not_confirm_dialog(window)?;
    if way == Way::Direct {
        if let Some(h) = classic(window) {
            let text = wide(text);
            buadive_core::halt::check("écrire")?;
            if send(h, EM_REPLACESEL, 1, text.as_ptr() as isize).is_some() { return Ok(Way::Direct); }
            bail!("The text field did not answer. Look at the screen before writing again.");
        }
    }
    ensure!(window == 0 || in_front(window), "The target window is no longer in front, nothing was typed");
    wait_for_free_keyboard();
    if way != Way::Keys {
        match with_borrowed_clipboard(text, || crate::send_hotkey("ctrl+v")) {
            // Même si l'appli n'a pas encore lu le texte : l'écrire aussi au clavier le mettrait deux fois. La relecture décidera.
            Ok(_) => return Ok(Way::Paste),
            Err(e) if e.is::<buadive_core::halt::Stopped>() => return Err(e),
            // Presse-papiers impossible à rendre ou occupé : au clavier.
            Err(e) => tracing::debug!("Paste not used: {e:#}"),
        }
    }
    keys(window, text, stop)?;
    Ok(Way::Keys)
}

fn in_front(window: isize) -> bool {
    let front = unsafe { GetForegroundWindow() };
    front.0 as isize == window || crate::input::same_app(front.0 as isize, window)
}

fn keys(window: isize, text: &str, stop: &(dyn Fn() -> bool + Sync)) -> Result<()> {
    for (i, ch) in text.chars().filter(|c| *c != '\r').enumerate() {
        if i > 0 {
            std::thread::sleep(Duration::from_millis(KEY_PAUSE_MS));
            if stop() { return Err(anyhow!("Stopped after {i} characters")); }
            if window != 0 && !in_front(window) { return Err(anyhow!("Another window came to the front after {i} characters. Look at the screen before continuing.")); }
        }
        crate::input::type_one(ch)?;
    }
    Ok(())
}
