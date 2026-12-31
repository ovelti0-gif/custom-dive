//! Click-through layered window.
use anyhow::{anyhow, Result};
use tiny_skia::Pixmap;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetMonitorInfoW,
    MonitorFromPoint, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, PeekMessageW,
    RegisterClassW, SetWindowDisplayAffinity, SetWindowPos, ShowWindow, TranslateMessage,
    UpdateLayeredWindow, CS_HREDRAW, CS_VREDRAW, HWND_TOPMOST, MSG, PM_REMOVE, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WDA_EXCLUDEFROMCAPTURE,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

unsafe extern "system" fn panel_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Must be used only on the thread that created it.
pub(crate) struct Panel(HWND, std::cell::RefCell<Option<Surface>>);

/// L'image de la fenêtre, gardée d'une image à l'autre tant que la taille ne change pas.
struct Surface { dc: HDC, bitmap: HBITMAP, old: HGDIOBJ, bits: *mut u8, w: i32, h: i32, shown: (i32, i32) }
impl Surface {
    fn new(w: i32, h: i32) -> Option<Self> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() { return None; }
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            match CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(bitmap) if !bits.is_null() => { let old = SelectObject(dc, bitmap); Some(Self { dc, bitmap, old, bits: bits as *mut u8, w, h, shown: (w, h) }) }
                other => { if let Ok(b) = other { let _ = DeleteObject(b); } let _ = DeleteDC(dc); None }
            }
        }
    }
}
impl Drop for Surface {
    fn drop(&mut self) { unsafe { SelectObject(self.dc, self.old); let _ = DeleteObject(self.bitmap); let _ = DeleteDC(self.dc); } }
}

impl Panel {
    pub fn new(class: &str, title: &str) -> Result<Self> {
        let (class, title) = (HSTRING::from(class), HSTRING::from(title));
        unsafe {
            let hinstance = GetModuleHandleW(None)?;
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(panel_wnd_proc),
                hInstance: hinstance.into(),
                lpszClassName: PCWSTR(class.as_ptr()),
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);

            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                &class,
                &title,
                WS_POPUP,
                0,
                0,
                16,
                16,
                None,
                None,
                hinstance,
                None,
            )?;
            if hwnd.0.is_null() {
                return Err(anyhow!("CreateWindowExW for an overlay returned null"));
            }
            // Keep cursor and screen-annotation overlays out of AI observation captures.
            let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
            let panel = Self(hwnd, Default::default());
            panel.raise();
            Ok(panel)
        }
    }

    pub fn present(&self, x: i32, y: i32, pixmap: &Pixmap, opacity: f32) {
        let (w, h) = (pixmap.width() as i32, pixmap.height() as i32);
        let mut slot = self.1.borrow_mut();
        // Une image qui grandit garde la même surface : la refaire à chaque image coûterait plus que la dessiner.
        if slot.as_ref().is_none_or(|s| s.w < w || s.h < h || s.w * s.h > (w * h).max(40_000) * 6) { let (ow, oh) = slot.as_ref().map_or((0, 0), |s| (s.w, s.h)); let (nw, nh) = if ow == 0 { (w, h) } else { (ow.max(w + w / 4), oh.max(h + h / 4)) }; *slot = None; *slot = Surface::new(nw, nh).or_else(|| Surface::new(w, h)); }
        let Some(surface) = slot.as_mut() else { return };
        surface.shown = (w, h);
        unsafe {
            // tiny-skia range rouge, vert, bleu ; Windows attend bleu, vert, rouge.
            let out = std::slice::from_raw_parts_mut(surface.bits, (surface.w * surface.h * 4) as usize);
            for (from, to) in pixmap.data().chunks_exact(w as usize * 4).zip(out.chunks_exact_mut(surface.w as usize * 4)) { for (s, d) in from.chunks_exact(4).zip(to.chunks_exact_mut(4)) { d.copy_from_slice(&[s[2], s[1], s[0], s[3]]); } }
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: (255. * opacity).round() as u8, AlphaFormat: AC_SRC_ALPHA as u8 };
            let _ = UpdateLayeredWindow(self.0, None, Some(&POINT { x, y }), Some(&SIZE { cx: w, cy: h }), surface.dc, Some(&POINT { x: 0, y: 0 }), COLORREF(0), Some(&blend), ULW_ALPHA);
        }
    }

    /// Change la transparence de l'image déjà posée, sans la redessiner.
    pub fn fade(&self, opacity: f32) {
        let slot = self.1.borrow();
        let Some(s) = slot.as_ref() else { return };
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: (255. * opacity).round() as u8, AlphaFormat: AC_SRC_ALPHA as u8 };
        unsafe { let _ = UpdateLayeredWindow(self.0, None, None, Some(&SIZE { cx: s.shown.0, cy: s.shown.1 }), s.dc, Some(&POINT { x: 0, y: 0 }), COLORREF(0), Some(&blend), ULW_ALPHA); }
    }
    /// Vrai si Windows laisse bien cette fenêtre hors des captures (Windows 10 2004 et plus).
    pub fn hidden_from_capture(&self) -> bool {
        use windows::Win32::UI::WindowsAndMessaging::GetWindowDisplayAffinity;
        let mut seen = 0u32;
        unsafe { GetWindowDisplayAffinity(self.0, &mut seen) }.is_ok() && seen == WDA_EXCLUDEFROMCAPTURE.0
    }

    /// Déplace sans redessiner.
    pub fn move_to(&self, x: i32, y: i32) { unsafe { let _ = SetWindowPos(self.0, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE); } }

    pub fn hwnd(&self) -> HWND { self.0 }

    /// La fenêtre choisit elle-même la forme de la souris.
    pub fn own_cursor(&self) {
        use windows::Win32::UI::WindowsAndMessaging::{SetClassLongPtrW, GCLP_HCURSOR};
        unsafe { SetClassLongPtrW(self.0, GCLP_HCURSOR, 0); }
    }

    pub fn raise(&self) {
        unsafe {
            let _ = SetWindowPos(
                self.0,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    pub fn set_visible(&self, visible: bool) {
        unsafe {
            let _ = ShowWindow(self.0, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

/// `(left, top, right, bottom)` of the monitor nearest to a point.
pub(crate) fn monitor_at(x: i32, y: i32) -> Option<(i32, i32, i32, i32)> {
    let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let monitor = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) };
    unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool().then(|| {
        let r = info.rcMonitor;
        (r.left, r.top, r.right, r.bottom)
    })
}

/// Échelle de l'écran sous un point : 1 pour 100 %, 1,5 pour 150 %.
pub(crate) fn scale_at(x: i32, y: i32) -> f32 {
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    let (mut dx, mut dy) = (96, 96);
    unsafe { let _ = GetDpiForMonitor(MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST), MDT_EFFECTIVE_DPI, &mut dx, &mut dy); }
    (dx as f32 / 96.).clamp(1., 4.)
}

pub(crate) fn escape_down() -> bool {
    unsafe { (GetAsyncKeyState(VK_ESCAPE.0 as i32) as u16 & 0x8000) != 0 }
}

pub(crate) fn pump_messages() {
    let mut msg = MSG::default();
    unsafe {
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
