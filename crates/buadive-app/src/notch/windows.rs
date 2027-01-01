//! Win32 layered window, tray icon and hotkey behind the notch.
use super::*;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, ScreenToClient, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, ReleaseCapture, SetCapture, GetAsyncKeyState, RegisterHotKey, SetFocus, TrackMouseEvent, UnregisterHotKey, HOT_KEY_MODIFIERS,
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE, VK_SPACE,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, GetCursorPos, GetMessageW, GetSystemMetrics, IsWindowVisible, KillTimer,
    LoadCursorW, LoadIconW, PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW,
    SetCursor, SetForegroundWindow, SetTimer, SetWindowDisplayAffinity, SetWindowPos, ShowWindow,
    TrackPopupMenu, TranslateMessage, UpdateLayeredWindow, CS_HREDRAW, CS_VREDRAW, HTCLIENT,
    HWND_TOPMOST, IDC_ARROW, IDC_HAND, IDI_APPLICATION, GetForegroundWindow, MA_NOACTIVATE, MF_SEPARATOR, MF_STRING,
    MSG, SM_CXSCREEN, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE,
    SW_SHOWNOACTIVATE, TPM_BOTTOMALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, ULW_ALPHA,
    WDA_EXCLUDEFROMCAPTURE, WM_APP, WM_CHAR, WM_DESTROY, WM_DISPLAYCHANGE, WM_HOTKEY, WM_KILLFOCUS, WM_LBUTTONDOWN,
    WM_CANCELMODE, WM_CAPTURECHANGED, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCHITTEST, WM_NULL, WM_RBUTTONUP,
    WM_SETCURSOR, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

pub(super) type Window = HWND;

const HOTKEY_TOGGLE_ID: i32 = 0xBD01;
const HOTKEY_LENS_ID: i32 = 0xBD03;
const TIMER_ANIM_ID: usize = 1;
const TIMER_KEEPALIVE_ID: usize = 2;
const TIMER_POINTER_ID: usize = 3;
const TIMER_HOLD_ID: usize = 4;
static HELD_CHORD: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn chord_down(chord: u32, down: impl Fn(i32) -> bool) -> bool {
    let mods = chord & 0xffff;
    down((chord >> 16) as i32)
        && (mods & MOD_CONTROL.0 == 0 || down(0x11))
        && (mods & MOD_SHIFT.0 == 0 || down(0x10))
        && (mods & MOD_ALT.0 == 0 || down(0x12))
}

#[test]
fn releasing_any_required_key_finishes_a_hold() {
    let chord = (0x20 << 16) | MOD_ALT.0 | MOD_SHIFT.0;
    for released in [0x20, 0x12, 0x10] {
        assert!(!chord_down(chord, |vk| vk != released));
    }
    assert!(chord_down(chord, |vk| vk != 0x11));
}
const TRAY_ICON_ID: u32 = 0xBD02;
const WM_TRAY_ICON: u32 = WM_APP + 17;
const WM_MOUSELEAVE_MSG: u32 = 0x02A3;

const RELEASE_HOTKEY: u32 = WM_APP + 20;
const REBIND: u32 = WM_APP + 19;
const WAKE: u32 = WM_APP + 18;
static ACTIVE_KEY: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
static LENS_KEY_ACTIVE: AtomicBool = AtomicBool::new(false);
static NOTCH_HWND: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

pub fn release_shortcut() {
    let raw = NOTCH_HWND.load(Ordering::Acquire);
    if raw != 0 {
        unsafe {
            windows::Win32::UI::WindowsAndMessaging::SendMessageW(
                HWND(raw as *mut _),
                RELEASE_HOTKEY,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}

/// L'encoche se redessine, et la bulle de l'icône change de langue. Le menu est traduit à chaque ouverture.
pub fn language_changed() {
    let raw = NOTCH_HWND.load(Ordering::Acquire);
    if raw != 0 && TRAY_READY.load(Ordering::Acquire) {
        let mut nid = NOTIFYICONDATAW { cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32, hWnd: HWND(raw as *mut _), uID: TRAY_ICON_ID, uFlags: NIF_TIP, ..Default::default() };
        for (dst, src) in nid.szTip.iter_mut().zip(crate::lang::tr(super::TRAY_TIP).encode_utf16()) { *dst = src; }
        unsafe { let _ = Shell_NotifyIconW(windows::Win32::UI::Shell::NIM_MODIFY, &nid); }
    }
    wake();
}

pub fn wake() {
    let raw = NOTCH_HWND.load(Ordering::Acquire);
    if raw != 0 {
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                HWND(raw as *mut _),
                WAKE,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}

// Only the window thread owns the active display. Presentation already holds
// the animation state lock, so it must not acquire that lock again.
thread_local! {
    static SPOT: std::cell::Cell<Option<buadive_core::place::Spot>> = const { std::cell::Cell::new(None) };
    static DISPLAY: std::cell::Cell<Option<(i32, i32, i32, i32)>> = const { std::cell::Cell::new(None) };
}

fn pointer_display() -> buadive_cursor::MonitorBinding {
    let (x, y) = if buadive_cursor::input::is_synthetic_pointer_active() {
        DISPLAY.get().map(|(left, top, _, _)| (left, top))
    } else {
        buadive_cursor::cursor_pos()
    }.unwrap_or((0, 0));
    buadive_cursor::MonitorBinding::from_physical_point(x, y)
}

fn update_display(st: &mut NotchWindowState, display: &buadive_cursor::MonitorBinding) -> bool {
    let bounds = display.monitor_rect;
    let width = (bounds.2 - bounds.0 - 32).max(1);
    let scale = display.scale.clamp(1.0, 2.5).min(width as f32 / EXP_W as f32);
    let moved = DISPLAY.replace(Some(bounds)) != Some(bounds);
    *SHOWN_ON.lock() = bounds;
    let resized = (st.scale - scale).abs() > 0.01;
    st.scale = scale;
    moved || resized
}

fn sync_pointer_timer(hwnd: HWND) {
    use windows::Win32::UI::WindowsAndMessaging::SM_CMONITORS;
    unsafe {
        if GetSystemMetrics(SM_CMONITORS) > 1 {
            let _ = SetTimer(hwnd, TIMER_POINTER_ID, 100, None);
        } else {
            let _ = KillTimer(hwnd, TIMER_POINTER_ID);
        }
    }
}

/// L'écran où est l'encoche.
/// Lu par d'autres fils : `DISPLAY` n'existe que dans celui de l'encoche.
static SHOWN_ON: parking_lot::Mutex<(i32, i32, i32, i32)> = parking_lot::Mutex::new((0, 0, 0, 0));
pub(super) fn shown_on() -> (i32, i32, i32, i32) { *SHOWN_ON.lock() }
pub(super) fn screen() -> Option<(i32, i32, i32, i32)> { DISPLAY.get() }
/// La souris tient l'encoche : elle suit. `true` : c'est un déplacement, pas un clic.
fn drag(hwnd: HWND, end: bool) -> bool {
    let mouse = { let mut p = POINT::default(); if unsafe { GetCursorPos(&mut p) }.is_err() { return false; } (p.x, p.y) };
    let moved = {
        let mut guard = state_slot().lock();
        let Some(st) = guard.as_mut() else { return false };
        let Some(mut d) = st.drag else { return false };
        let at = d.to(mouse);
        st.drag = (!end).then_some(d);
        let mut r = windows::Win32::Foundation::RECT::default();
        let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut r) };
        // Posée sur un autre écran : c'est là qu'elle habite désormais.
        let under = buadive_cursor::MonitorBinding::from_physical_point(mouse.0, mouse.1);
        if at.is_some() { update_display(st, &under); }
        let b = under.monitor_rect;
        let Some(at) = at else { return false };
        let spot = buadive_core::place::dropped(b, r.right - r.left, r.bottom - r.top, at);
        st.press_origin = None;
        st.motion.pressed = false;
        st.moving = if end { place::keep(st, b, spot); None } else { spot.or(Some(buadive_core::place::Spot { x: 0.5, y: 0. })) };
        true
    };
    if moved { render_and_present(hwnd); }
    moved
}
fn check_pointer(hwnd: HWND) {
    if state_slot().lock().as_ref().is_some_and(|st| st.drag.is_some_and(|d| d.moving)) { return; }
    if buadive_cursor::input::is_synthetic_pointer_active() {
        return;
    }
    let Some((x, y)) = buadive_cursor::cursor_pos() else { return };
    if DISPLAY.get().is_some_and(|(l, t, r, b)| x >= l && x < r && y >= t && y < b) {
        return;
    }
    let display = buadive_cursor::MonitorBinding::from_physical_point(x, y);
    let changed = state_slot().lock().as_mut().is_some_and(|st| update_display(st, &display));
    if changed {
        render_and_present(hwnd);
    }
}

pub(super) fn run_notch_window(shared: Arc<NotchShared>) -> Result<()> {
    let display = pointer_display();
    let (init_x, top) = panel_origin(display.monitor_rect, IDLE_W, 0);

    let hwnd = unsafe {
        let hinstance = GetModuleHandleW(None)?;
        let class_name = w!("BUADiveDynamicNotchClass");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(notch_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class_name,
            &HSTRING::from(concat!(buadive_core::product!(), " Dynamic Notch")),
            WS_POPUP,
            init_x,
            top,
            IDLE_W,
            IDLE_H,
            None,
            None,
            hinstance,
            None,
        )?;
        if hwnd.0.is_null() {
            return Err(anyhow!("CreateWindowExW for Dynamic Notch returned null"));
        }
        // Exclude the Dynamic Notch from desktop screenshots sent to AI models.
        let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);

        let (hotkey_str, lens_hotkey_str) = {
            let c = shared.config.read();
            (c.hotkeys.toggle_notch.clone(), c.hotkeys.dive_lens.clone())
        };
        if let Ok((mods, vk)) = parse_hotkey(&hotkey_str) {
            if RegisterHotKey(hwnd, HOTKEY_TOGGLE_ID, mods | MOD_NOREPEAT, vk).is_ok() {
                ACTIVE_KEY.store(HOTKEY_TOGGLE_ID, Ordering::Release);
            } else if RegisterHotKey(hwnd, HOTKEY_TOGGLE_ID, MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, VK_SPACE.0 as u32).is_ok() {
                // Pris par un autre programme : l'ancien raccourci prend le relais.
                ACTIVE_KEY.store(HOTKEY_TOGGLE_ID, Ordering::Release);
                shared.config.write().hotkeys.toggle_notch = "Alt+Shift+Space".into();
            } else {
                tracing::warn!(
                    "Shortcut {hotkey_str} unavailable. Click the notch or change it in Controls."
                );
            }
        }
        if let Ok((mods, vk)) = parse_hotkey(&lens_hotkey_str) {
            if RegisterHotKey(hwnd, HOTKEY_LENS_ID, mods | MOD_NOREPEAT, vk).is_ok() {
                LENS_KEY_ACTIVE.store(true, Ordering::Release);
            } else {
                tracing::debug!("Dive Lens shortcut {lens_hotkey_str} unavailable.");
            }
        }

        let _ = SetWindowPos(hwnd, HWND_TOPMOST, init_x, top, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
        sync_visibility(hwnd, shared.config.read().hide_notch);
        add_tray_icon(hwnd);
        hwnd
    };

    NOTCH_HWND.store(hwnd.0 as isize, Ordering::Release);
    if let Some(st) = state_slot().lock().as_mut() {
        update_display(st, &display);
    }
    // Always-on low-frequency keepalive (1.5s, ~0% CPU) keeps the notch pinned HWND_TOPMOST
    // and recovers instantly after Win+D, Snipping Tool, UWP overlays, or fullscreen exits!
    unsafe {
        let _ = SetTimer(hwnd, TIMER_KEEPALIVE_ID, 1500, None);
    }
    sync_pointer_timer(hwnd);
    wake();
    render_and_present(hwnd);

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = KillTimer(hwnd, TIMER_KEEPALIVE_ID);
        let _ = KillTimer(hwnd, TIMER_POINTER_ID);
        remove_tray_icon(hwnd);
        let _ = UnregisterHotKey(hwnd, ACTIVE_KEY.swap(0, Ordering::AcqRel));
        if LENS_KEY_ACTIVE.swap(false, Ordering::AcqRel) {
            let _ = UnregisterHotKey(hwnd, HOTKEY_LENS_ID);
        }
        let _ = DestroyWindow(hwnd);
    }
    Ok(())
}

fn add_tray_icon(hwnd: HWND) { TRAY_READY.store(tray(hwnd, NIM_ADD, TRAY_LISTENS.load(Ordering::Relaxed)), Ordering::Release); }
/// Micro ouvert : un point rouge sur l'icône, même quand l'encoche est cachée.
static TRAY_LISTENS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub(super) fn tray_listens(hwnd: Window, on: bool) {
    if TRAY_LISTENS.swap(on, Ordering::Relaxed) != on && TRAY_READY.load(Ordering::Acquire) { tray(hwnd, windows::Win32::UI::Shell::NIM_MODIFY, on); }
}
fn tray(hwnd: HWND, what: windows::Win32::UI::Shell::NOTIFY_ICON_MESSAGE, listens: bool) -> bool {
    unsafe {
        let plain = LoadIconW(GetModuleHandleW(None).unwrap_or_default(), windows::core::PCWSTR(1usize as _)).or_else(|_| LoadIconW(None, IDI_APPLICATION)).unwrap_or_default();
        // Fabriquée une fois, gardée jusqu'à la fin.
        static DOTTED: OnceLock<isize> = OnceLock::new();
        let icon = if listens { let h = *DOTTED.get_or_init(|| dotted(plain).map_or(0, |i| i.0 as isize)); if h == 0 { plain } else { windows::Win32::UI::WindowsAndMessaging::HICON(h as *mut _) } } else { plain };
        let mut nid = NOTIFYICONDATAW { cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: TRAY_ICON_ID, uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP, uCallbackMessage: WM_TRAY_ICON, hIcon: icon, ..Default::default() };
        let tip = if listens { format!("{} · {}", crate::lang::tr(super::TRAY_TIP), crate::lang::tr("Microphone on")) } else { crate::lang::tr(super::TRAY_TIP).into_owned() };
        for (dst, src) in nid.szTip.iter_mut().take(127).zip(tip.encode_utf16()) { *dst = src; }
        Shell_NotifyIconW(what, &nid).as_bool()
    }
}
/// L'icône du programme avec un point rouge en bas à droite.
fn dotted(icon: windows::Win32::UI::WindowsAndMessaging::HICON) -> Option<windows::Win32::UI::WindowsAndMessaging::HICON> {
    use windows::Win32::Graphics::Gdi::{CreateBitmap, DIB_RGB_COLORS};
    use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, DrawIconEx, DI_NORMAL, ICONINFO, SM_CXSMICON};
    unsafe {
        let n = GetSystemMetrics(SM_CXSMICON).clamp(16, 64);
        let dc = CreateCompatibleDC(None);
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: n, biHeight: -n, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let colour = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok().filter(|_| !bits.is_null());
        let made = colour.and_then(|colour| {
            let old = SelectObject(dc, colour);
            let _ = DrawIconEx(dc, 0, 0, icon, n, n, 0, None, DI_NORMAL);
            SelectObject(dc, old);
            let px = std::slice::from_raw_parts_mut(bits as *mut u8, (n * n * 4) as usize);
            let (r, c) = (n as f32 * 0.24, n as f32 * 0.76);
            for y in 0..n { for x in 0..n {
                let d = ((x as f32 + 0.5 - c).powi(2) + (y as f32 + 0.5 - c).powi(2)).sqrt();
                if d <= r + 0.5 { let i = ((y * n + x) * 4) as usize; px[i..i + 4].copy_from_slice(&[52, 52, 235, 255]); }
            } }
            let mask = CreateBitmap(n, n, 1, 1, None);
            let made = CreateIconIndirect(&ICONINFO { fIcon: true.into(), xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: colour }).ok();
            let _ = DeleteObject(mask);
            let _ = DeleteObject(colour);
            made
        });
        let _ = DeleteDC(dc);
        made
    }
}

/// Broadcast by Explorer when the taskbar is recreated, which drops every tray icon.
fn taskbar_created() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}

/// Shows the tray menu at the pointer and waits for a choice. Do not hold the state lock here:
/// the menu runs its own message loop, which keeps delivering timers to the notch.
fn pick_tray_command(hwnd: HWND) -> Option<TrayCommand> {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return Some(TrayCommand::Open);
        };
        let _ = AppendMenuW(menu, MF_STRING, TrayCommand::Open.id(), &HSTRING::from(&*crate::lang::tr(super::MENU_OPEN)));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, TrayCommand::Quit.id(), &HSTRING::from(&*crate::lang::tr(super::MENU_QUIT)));
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        // Windows only dismisses a tray menu on an outside click if its owner is in the foreground.
        let _ = SetForegroundWindow(hwnd);
        let picked = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
            pt.x,
            pt.y,
            0,
            hwnd,
            None,
        );
        let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        TrayCommand::from_id(picked.0 as usize)
    }
}

fn remove_tray_icon(hwnd: HWND) {
    TRAY_READY.store(false, Ordering::Release);
    unsafe {
        let nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: TRAY_ICON_ID,
            ..Default::default()
        };
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

unsafe extern "system" fn notch_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        RELEASE_HOTKEY => {
            NOTCH_HWND.store(0, Ordering::Release);
            let old = ACTIVE_KEY.swap(0, Ordering::AcqRel);
            if old != 0 {
                let _ = unsafe { UnregisterHotKey(hwnd, old) };
            }
            if LENS_KEY_ACTIVE.swap(false, Ordering::AcqRel) {
                let _ = unsafe { UnregisterHotKey(hwnd, HOTKEY_LENS_ID) };
            }
            remove_tray_icon(hwnd);
            let _ = unsafe { ShowWindow(hwnd, SW_HIDE) };
            let _ = unsafe { DestroyWindow(hwnd) };
            LRESULT(0)
        }
        REBIND => {
            let previous = ACTIVE_KEY.load(Ordering::Acquire);
            let new = if previous == HOTKEY_TOGGLE_ID {
                HOTKEY_TOGGLE_ID + 1
            } else {
                HOTKEY_TOGGLE_ID
            };
            let mods = HOT_KEY_MODIFIERS(wparam.0 as u32);
            if unsafe { RegisterHotKey(hwnd, new, mods | MOD_NOREPEAT, lparam.0 as u32) }.is_err() {
                return LRESULT(0);
            }
            ACTIVE_KEY.store(new, Ordering::Release);
            if previous != 0 {
                let _ = unsafe { UnregisterHotKey(hwnd, previous) };
            }
            LRESULT(1)
        }
        WM_HOTKEY => {
            let id = wparam.0 as i32;
            if id == ACTIVE_KEY.load(Ordering::Acquire) {
                let hold = state_slot().lock().as_ref()
                    .is_some_and(|st| st.shared.config.read().hotkeys.hold_to_talk);
                if hold {
                    // WM_HOTKEY carries the actual modifiers and VK. Only check
                    // release while held, including when the notch is hidden.
                    if HELD_CHORD.load(Ordering::Relaxed) == 0
                        && unsafe { SetTimer(hwnd, TIMER_HOLD_ID, 16, None) } != 0
                    {
                        HELD_CHORD.store(lparam.0 as u32, Ordering::Relaxed);
                        if let Some(st) = state_slot().lock().as_mut() {
                            if !st.shared.voice.is_listening() {
                                st.shared.voice.start_listening();
                                st.shared.hub.send(buadive_core::SteerEvent::prepare_session(""));
                            }
                            start_animation(hwnd, st);
                        }
                    }
                } else {
                    toggle_mic(hwnd);
                }
            } else if id == HOTKEY_LENS_ID {
                trigger_dive_lens_point(hwnd);
            }
            LRESULT(0)
        }
        WM_TRAY_ICON => {
            let ev = (lparam.0 & 0xFFFF) as u32;
            if ev == WM_LBUTTONUP {
                toggle_mic(hwnd);
            } else if ev == WM_RBUTTONUP {
                if let Some(command) = pick_tray_command(hwnd) {
                    if let Some(st) = state_slot().lock().as_ref() {
                        command.signal(&st.shared.open_companion, &st.shared.quit);
                    }
                }
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            if drag(hwnd, false) { return LRESULT(0); }
            let changed = {
                let mut guard = state_slot().lock();
                if let Some(st) = guard.as_mut() {
                    if !st.tracking_mouse {
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        unsafe {
                            let _ = TrackMouseEvent(&mut tme);
                        }
                        st.tracking_mouse = true;
                    }
                    let prev_row = st.hovered_row;
                    let prev_stop = st.hovered_stop;
                    let prev_hide = st.hovered_hide;
                    let inside = inside_notch(st, x, y);
                    drag_preview(hwnd, st, inside);
                    update_hover(st, x, y);
                    prev_row != st.hovered_row
                        || prev_stop != st.hovered_stop
                        || prev_hide != st.hovered_hide
                } else {
                    false
                }
            };
            if changed {
                render_and_present(hwnd);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE_MSG => {
            let changed = {
                let mut guard = state_slot().lock();
                if let Some(st) = guard.as_mut() {
                    st.tracking_mouse = false;
                    let had = st.hovered_row.is_some() || st.hovered_stop || st.hovered_hide;
                    st.hovered_row = None;
                    st.hovered_stop = false;
                    st.hovered_hide = false;
                    had
                } else {
                    false
                }
            };
            if changed {
                render_and_present(hwnd);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            unsafe { let _ = SetCapture(hwnd); }
            notch_button(hwnd, ButtonPhase::Down, x, y);
            // Seulement sur le fond de l'encoche : ses boutons restent des boutons.
            if let Some(st) = state_slot().lock().as_mut().filter(|st| st.press_origin.is_some()) {
                let (mut p, mut r) = (POINT::default(), windows::Win32::Foundation::RECT::default());
                if unsafe { GetCursorPos(&mut p).is_ok() && windows::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut r).is_ok() } { st.drag = Some(place::Drag::new((p.x, p.y), (r.left, r.top))); }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            if !drag(hwnd, true) { notch_button(hwnd, ButtonPhase::Up, x, y); }
            unsafe {
                if GetCapture() == hwnd { let _ = ReleaseCapture(); }
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED | WM_CANCELMODE => {
            notch_button(hwnd, ButtonPhase::Cancel, 0, 0);
            if let Some(st) = state_slot().lock().as_mut() { (st.drag, st.moving) = (None, None); }
            unsafe {
                if GetCapture() == hwnd { let _ = ReleaseCapture(); }
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            toggle_notch_mode(hwnd);
            LRESULT(0)
        }
        WM_NCHITTEST => LRESULT(HTCLIENT as isize),
        WM_SETCURSOR => {
            let hand = is_cursor_over_interactive(hwnd);
            if let Ok(cur) = unsafe { LoadCursorW(None, if hand { IDC_HAND } else { IDC_ARROW }) } {
                unsafe { SetCursor(cur) };
                return LRESULT(1);
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_CHAR => {
            if let Some(ch) = char::from_u32(wparam.0 as u32) {
                handle_notch_char(hwnd, ch);
            }
            LRESULT(0)
        }
        WM_KILLFOCUS => {
            handle_notch_kill_focus(hwnd);
            LRESULT(0)
        }
        WAKE => {
            if let Some(st) = state_slot().lock().as_mut() {
                st.last_tick = Instant::now();
                ensure_timer(hwnd, st, true);
            }
            LRESULT(0)
        }
        windows::Win32::UI::WindowsAndMessaging::WM_SETTINGCHANGE => {
            keep_notch_always_on_top(hwnd, true);
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            sync_pointer_timer(hwnd);
            keep_notch_always_on_top(hwnd, true);
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_HOLD_ID {
                let chord = HELD_CHORD.load(Ordering::Relaxed);
                if chord != 0 && !chord_down(chord, |vk| unsafe { GetAsyncKeyState(vk) < 0 }) {
                    HELD_CHORD.store(0, Ordering::Relaxed);
                    let _ = unsafe { KillTimer(hwnd, TIMER_HOLD_ID) };
                    if let Some(st) = state_slot().lock().as_mut() {
                        st.shared.voice.finish_listening();
                        st.mic_until = None;
                        start_animation(hwnd, st);
                    }
                }
            } else if wparam.0 == TIMER_ANIM_ID {
                tick_notch_animation(hwnd);
            } else if wparam.0 == TIMER_POINTER_ID {
                check_pointer(hwnd);
            } else if wparam.0 == TIMER_KEEPALIVE_ID {
                keep_notch_always_on_top(hwnd, false);
                rest_memory();
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        m if m == taskbar_created() => {
            add_tray_icon(hwnd);
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

pub(super) fn hide(hwnd: Window) {
    sync_visibility(hwnd, true);
}

/// Shows or hides the notch window and returns whether that changed anything. The window itself
/// stays alive while hidden because it owns the shortcuts, the tray icon and the Esc check.
fn sync_visibility(hwnd: HWND, hide: bool) -> bool {
    unsafe {
        if IsWindowVisible(hwnd).as_bool() != hide {
            return false;
        }
        let _ = ShowWindow(hwnd, if hide { SW_HIDE } else { SW_SHOWNOACTIVATE });
    }
    true
}

/// Au repos depuis une minute : rend à Windows la mémoire qui ne sert pas. Une seule fois par
/// période de repos ; ce qui est encore utile revient tout seul.
fn rest_memory() {
    use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
    static IDLE: parking_lot::Mutex<Option<(Instant, bool)>> = parking_lot::Mutex::new(None);
    let busy = state_slot().lock().as_ref().is_some_and(|st| st.shared.voice.is_listening() || st.shared.harness.status().running);
    let mut idle = IDLE.lock();
    if busy { *idle = None; return; }
    let (since, done) = *idle.get_or_insert((Instant::now(), false));
    if !done && since.elapsed() > Duration::from_secs(60) {
        buadive_agent::rest_memory();
        let _ = unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
        *idle = Some((since, true));
    }
}

fn keep_notch_always_on_top(hwnd: HWND, force_redraw: bool) {
    let display = pointer_display();
    let mut needs_redraw = force_redraw;
    let mut hide = false;
    if let Some(st) = state_slot().lock().as_mut() {
        hide = st.shared.config.read().hide_notch;
        needs_redraw |= update_display(st, &display);
    }
    needs_redraw |= sync_visibility(hwnd, hide);
    // Une nouvelle couleur d'encoche se voit tout de suite, même au repos.
    static WORN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let turn = buadive_core::style::turn();
    needs_redraw |= WORN.swap(turn, std::sync::atomic::Ordering::Relaxed) != turn;
    if hide {
        return;
    }
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
    if needs_redraw {
        render_and_present(hwnd);
    }
}

pub(super) fn ensure_timer(hwnd: HWND, st: &mut NotchWindowState, run: bool) {
    if run && !st.timer_running {
        unsafe {
            let _ = SetTimer(hwnd, TIMER_ANIM_ID, 16, None);
        }
        st.timer_running = true;
    } else if !run && st.timer_running {
        unsafe {
            let _ = KillTimer(hwnd, TIMER_ANIM_ID);
        }
        st.timer_running = false;
    }
}

fn is_cursor_over_interactive(hwnd: HWND) -> bool {
    let guard = state_slot().lock();
    let Some(st) = guard.as_ref() else { return false };
    if !st.expanded {
        return true;
    }
    let mut pt = POINT::default();
    unsafe {
        if GetCursorPos(&mut pt).is_err() || !ScreenToClient(hwnd, &mut pt).as_bool() {
            return false;
        }
    }
    hit_test_expanded(st, pt.x, pt.y) != NotchHit::None
}

static PREVIOUS_WINDOW: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

pub(super) fn activate_focus(hwnd: HWND) {
    unsafe {
        let previous = GetForegroundWindow();
        if previous != hwnd {
            PREVIOUS_WINDOW.store(previous.0 as isize, Ordering::Relaxed);
        }
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(hwnd);
    }
}

pub(super) fn deactivate_focus(hwnd: HWND) {
    let previous = PREVIOUS_WINDOW.swap(0, Ordering::Relaxed);
    unsafe {
        if previous != 0 && GetForegroundWindow() == hwnd {
            let _ = SetForegroundWindow(HWND(previous as *mut _));
        }
    }
}

pub(super) fn escape_down() -> bool {
    unsafe { GetAsyncKeyState(VK_ESCAPE.0 as i32) < 0 }
}

pub(super) fn present(hwnd: Window, frame: &Pixmap, scale: f32, lift: f32, bottom: bool, spot: Option<buadive_core::place::Spot>) {
    SPOT.set(spot);
    let x = (unsafe { GetSystemMetrics(SM_CXSCREEN) } - frame.width() as i32) / 2;
    let gap = (FLOATING_GAP * scale * lift).round() as i32;
    present_layered(hwnd, x, gap, frame, lift, bottom);
}

fn bottom_y(top: i32, bottom: i32, height: i32, gap: i32) -> i32 {
    (bottom - height - gap).max(top)
}

#[test]
fn bottom_panel_expands_upward_on_offset_displays() {
    assert_eq!(bottom_y(0, 1040, 32, 10), 998);
    assert_eq!(bottom_y(-1080, -40, 300, 20), -360);
    assert_eq!(bottom_y(100, 400, 340, 10), 100);
}

fn present_layered(hwnd: HWND, screen_x: i32, screen_y: i32, pixmap: &Pixmap, lift: f32, bottom: bool) {
    let w = pixmap.width() as i32;
    let h = pixmap.height() as i32;
    let (screen_x, screen_y) = DISPLAY.get()
        .map_or((screen_x, screen_y), |bounds| panel_origin(bounds, w, screen_y));
    unsafe {
        let mem_dc = CreateCompatibleDC(None);
        if mem_dc.is_invalid() {
            return;
        }
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits_ptr: *mut core::ffi::c_void = std::ptr::null_mut();
        let Ok(hbmp) = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0)
        else {
            let _ = DeleteDC(mem_dc);
            return;
        };
        let src = pixmap.data();
        let dst = std::slice::from_raw_parts_mut(bits_ptr as *mut u8, (w * h * 4) as usize);
        for (s, d) in src.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
            d[0] = s[2];
            d[1] = s[1];
            d[2] = s[0];
            d[3] = s[3];
        }
        let old = SelectObject(mem_dc, hbmp);
        let mut dst_pt = POINT { x: screen_x, y: screen_y };
        // Use the chosen display's work area, including taskbars and negative origins.
        if bottom || lift > 0. || SPOT.get().is_some() {
            use windows::Win32::Graphics::Gdi::{
                GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
            };
            let monitor = MonitorFromPoint(POINT { x: screen_x + w / 2, y: screen_y }, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut info).as_bool() {
                if let Some(spot) = SPOT.get() {
                    // Dans l'écran entier : elle a le droit d'aller sur la barre des tâches.
                    let m = info.rcMonitor;
                    (dst_pt.x, dst_pt.y) = buadive_core::place::origin((m.left, m.top, m.right, m.bottom), w, h, spot);
                } else if bottom {
                    dst_pt.y = bottom_y(info.rcWork.top, info.rcWork.bottom, h, screen_y - info.rcMonitor.top);
                } else {
                    dst_pt.y += ((info.rcWork.top - info.rcMonitor.top) as f32 * lift).round() as i32;
                }
            }
        }
        let size = SIZE { cx: w, cy: h };
        let src_pt = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let _ = UpdateLayeredWindow(
            hwnd,
            None,
            Some(&dst_pt),
            Some(&size),
            mem_dc,
            Some(&src_pt),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        let _ = SelectObject(mem_dc, old);
        let _ = DeleteObject(hbmp);
        let _ = DeleteDC(mem_dc);
    }
}

fn parse_hotkey(spec: &str) -> Result<(HOT_KEY_MODIFIERS, u32)> {
    let mut mods = HOT_KEY_MODIFIERS(0);
    let mut key = None;
    for part in spec.split('+').map(|s| s.trim().to_ascii_uppercase()) {
        let modifier = match part.as_str() {
            "ALT" => MOD_ALT,
            "CTRL" | "CONTROL" => MOD_CONTROL,
            "SHIFT" => MOD_SHIFT,
            s => {
                anyhow::ensure!(key.is_none(), "Use only one key with the modifiers");
                key = Some(match s {
                    "SPACE" => VK_SPACE.0 as u32,
                    s if s.len() == 1 && s.as_bytes()[0].is_ascii_alphanumeric() => {
                        s.as_bytes()[0] as u32
                    }
                    s if s.starts_with('F') => {
                        let f = s[1..].parse::<u32>().unwrap_or_default();
                        anyhow::ensure!(
                            (1..=24).contains(&f) && f != 12,
                            "Choose F1–F11 or F13–F24"
                        );
                        0x70 + f - 1
                    }
                    _ => {
                        return Err(anyhow!(
                            "Use Ctrl, Shift or Alt with Space, a letter, number or function key"
                        ))
                    }
                });
                continue;
            }
        };
        anyhow::ensure!(mods.0 & modifier.0 == 0, "Remove the duplicate modifier");
        mods |= modifier;
    }
    let key = key.ok_or_else(|| anyhow!("Add a key such as Space"))?;
    // Seules les touches F1 à F24 peuvent servir seules : les autres servent à écrire.
    anyhow::ensure!(mods.0 != 0 || (0x70..=0x87).contains(&key), "Include Ctrl, Alt or Shift");
    Ok((mods, key))
}

pub fn registered() -> bool {
    ACTIVE_KEY.load(Ordering::Acquire) != 0
}

pub fn rebind(previous: &str, requested: &str) -> Result<()> {
    let (mods, key) = parse_hotkey(requested)?;
    if registered() && parse_hotkey(previous).ok() == Some((mods, key)) {
        return Ok(());
    }
    let raw = NOTCH_HWND.load(Ordering::Acquire);
    anyhow::ensure!(raw != 0, "The notch is still starting");
    let result = unsafe {
        windows::Win32::UI::WindowsAndMessaging::SendMessageW(
            HWND(raw as *mut _),
            REBIND,
            WPARAM(mods.0 as usize),
            LPARAM(key as isize),
        )
    };
    anyhow::ensure!(
        result.0 == 1,
        "Shortcut unavailable. Try a different combination."
    );
    Ok(())
}

#[test]
fn validate_shortcuts_without_silent_fallbacks() {
    assert_eq!(parse_hotkey(" Ctrl + alt + k ").unwrap(), (MOD_ALT | MOD_CONTROL, 75));
    assert_eq!(parse_hotkey("Shift+F9").unwrap().1, 0x78);
    assert_eq!(parse_hotkey("F9").unwrap(), (HOT_KEY_MODIFIERS(0), 0x78));
    for invalid in ["", "Alt", "A", "Space", "Alt+Shift+X+Y", "Ctrl+Ctrl+K", "Ctrl+F12", "Alt+Unknown"] {
        assert!(parse_hotkey(invalid).is_err());
    }
}

#[test]
fn hidden_notch_window_stays_alive_and_can_be_shown_again() {
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | windows::Win32::UI::WindowsAndMessaging::WS_EX_NOACTIVATE,
            w!("STATIC"),
            w!("BUADive visibility test"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            None,
            None,
        )
    }
    .unwrap();
    let visible = || unsafe { IsWindowVisible(hwnd) }.as_bool();

    assert!(!sync_visibility(hwnd, true), "already hidden at launch");
    assert!(sync_visibility(hwnd, false));
    assert!(visible());
    assert!(!sync_visibility(hwnd, false), "no redraw when nothing changed");
    assert!(sync_visibility(hwnd, true));
    assert!(!visible());
    // The same window still exists, so its shortcuts and tray icon keep working.
    assert!(sync_visibility(hwnd, false));
    assert!(visible());
    unsafe { DestroyWindow(hwnd) }.unwrap();
}
