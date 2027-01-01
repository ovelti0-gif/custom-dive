//! La main de l'utilisateur, pendant une action : Échap deux fois, ou la souris reprise. Vaut même micro coupé.
//! Windows dit de quel appareil vient chaque geste : ceux du programme n'en ont pas, ils ne comptent jamais.
//! Hors d'une action, rien n'est écouté.
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sign { EscapeTwice, Mouse }

const TWICE: Duration = Duration::from_millis(700);
const SWEEP: Duration = Duration::from_millis(400);
/// Un vrai geste, pas une main posée sur la table. Moins loin quand le programme tient la souris (dessin, jeu).
const FAR: i32 = 420;
const FAR_HELD: i32 = 90;
/// Il n'y a de souris à reprendre que si le programme vient de s'en servir.
const JUST_NOW: Duration = Duration::from_millis(1_500);

#[derive(Debug, Default)]
pub struct Hand { escape: Option<Instant>, sweep: Option<(Instant, i32)> }
impl Hand {
    /// Échap enfoncé par l'utilisateur.
    pub fn escape(&mut self, now: Instant) -> Option<Sign> {
        let twice = self.escape.is_some_and(|t| now.saturating_duration_since(t) <= TWICE);
        self.escape = (!twice).then_some(now);
        twice.then_some(Sign::EscapeTwice)
    }
    /// Sa souris a bougé de `d` pixels. `ours` : depuis quand le programme n'a plus fait de geste.
    pub fn moved(&mut self, d: i32, ours: Option<Duration>, held: bool, now: Instant) -> Option<Sign> {
        if ours.is_none_or(|t| t > JUST_NOW) { self.sweep = None; return None; }
        let (since, far) = self.sweep.filter(|(t, _)| now.saturating_duration_since(*t) <= SWEEP).unwrap_or((now, 0));
        let far = far + d;
        self.sweep = Some((since, far));
        if far < if held { FAR_HELD } else { FAR } { return None; }
        self.sweep = None;
        Some(Sign::Mouse)
    }
}

#[cfg(windows)]
pub use platform::{start, watch};
#[cfg(not(windows))]
pub fn start(_: impl Fn(Sign) + Send + 'static) {}
#[cfg(not(windows))]
pub fn watch(_: bool) {}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicIsize, Ordering};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Input::{GetRawInputData, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RIDEV_INPUTSINK, RIDEV_REMOVE, RID_INPUT, RIM_TYPEKEYBOARD, RIM_TYPEMOUSE};
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
    use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, PostMessageW, RegisterClassW, HWND_MESSAGE, MSG, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_INPUT, WNDCLASSW};
    use windows::core::w;

    static WINDOW: AtomicIsize = AtomicIsize::new(0);
    type Tell = Box<dyn Fn(Sign)>;
    thread_local! { static STATE: RefCell<(Hand, Option<Tell>)> = RefCell::new((Hand::default(), None)); }

    unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        match msg {
            WM_APP => { listen(h, wp.0 == 1); LRESULT(0) }
            WM_INPUT => { read(HRAWINPUT(lp.0 as *mut _)); unsafe { DefWindowProcW(h, msg, wp, lp) } }
            _ => unsafe { DefWindowProcW(h, msg, wp, lp) },
        }
    }
    /// Clavier (6) et souris (2), même quand une autre appli est devant.
    fn listen(h: HWND, on: bool) {
        STATE.with(|s| s.borrow_mut().0 = Hand::default());
        let list = [6u16, 2].map(|usage| RAWINPUTDEVICE { usUsagePage: 1, usUsage: usage, dwFlags: if on { RIDEV_INPUTSINK } else { RIDEV_REMOVE }, hwndTarget: if on { h } else { HWND::default() } });
        if let Err(e) = unsafe { RegisterRawInputDevices(&list, size_of::<RAWINPUTDEVICE>() as u32) } { tracing::warn!("The user's hand cannot be watched: {e}"); }
    }
    fn read(handle: HRAWINPUT) {
        let mut raw = RAWINPUT::default();
        let mut size = size_of::<RAWINPUT>() as u32;
        let got = unsafe { GetRawInputData(handle, RID_INPUT, Some(&mut raw as *mut _ as *mut _), &mut size, size_of::<RAWINPUTHEADER>() as u32) };
        // Pas d'appareil : c'est le programme, ou un autre outil, pas la main.
        if got == u32::MAX || raw.header.hDevice.is_invalid() { return; }
        let now = Instant::now();
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            let sign = if raw.header.dwType == RIM_TYPEKEYBOARD.0 {
                let k = unsafe { raw.data.keyboard };
                // Le bit 0 : la touche se relève.
                (k.VKey == VK_ESCAPE.0 && k.Flags & 1 == 0).then(|| s.0.escape(now)).flatten()
            } else if raw.header.dwType == RIM_TYPEMOUSE.0 {
                let m = unsafe { raw.data.mouse };
                // Bit 0 : position absolue (tablette, bureau à distance), sans distance utile.
                if m.usFlags.0 & 1 != 0 { return; }
                let ours = buadive_core::halt::last_gesture().map(|t| t.elapsed());
                s.0.moved(m.lLastX.abs() + m.lLastY.abs(), ours, crate::held_inputs_count().1 > 0, now)
            } else { None };
            if let (Some(sign), Some(tell)) = (sign, &s.1) { tell(sign); }
        });
    }

    pub fn start(tell: impl Fn(Sign) + Send + 'static) {
        let spawned = std::thread::Builder::new().name("sentinelle".into()).stack_size(128 * 1024).spawn(move || unsafe {
            STATE.with(|s| s.borrow_mut().1 = Some(Box::new(tell)));
            let Ok(module) = GetModuleHandleW(None) else { return };
            let class = w!("CustomDiveSentinel");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: module.into(), lpszClassName: class, ..Default::default() });
            let Ok(h) = CreateWindowExW(WINDOW_EX_STYLE(0), class, w!(""), WINDOW_STYLE(0), 0, 0, 0, 0, HWND_MESSAGE, None, module, None) else { return };
            WINDOW.store(h.0 as isize, Ordering::SeqCst);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() { DispatchMessageW(&msg); }
        });
        if let Err(e) = spawned { tracing::warn!("The user's hand cannot be watched: {e}"); }
    }
    /// Seulement pendant une action.
    pub fn watch(on: bool) {
        let h = WINDOW.load(Ordering::SeqCst);
        if h != 0 { unsafe { let _ = PostMessageW(HWND(h as *mut _), WM_APP, WPARAM(on as usize), LPARAM(0)); } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ms(n: u64) -> Duration { Duration::from_millis(n) }

    #[test]
    fn escape_twice_and_only_twice() {
        let (mut h, t) = (Hand::default(), Instant::now());
        assert_eq!(h.escape(t), None);
        assert_eq!(h.escape(t + ms(1_500)), None, "trop loin l'un de l'autre");
        assert_eq!(h.escape(t + ms(1_900)), Some(Sign::EscapeTwice));
        assert_eq!(h.escape(t + ms(2_000)), None, "le compte repart");
    }
    #[test]
    fn taking_the_mouse_back_is_a_clear_move() {
        let (mut h, t) = (Hand::default(), Instant::now());
        let ours = Some(ms(200));
        // Une main qui tremble : jamais.
        for i in 0..100 { assert_eq!(h.moved(3, ours, false, t + ms(i * 16)), None); }
        // Un geste franc.
        let signs: Vec<_> = (0..12).filter_map(|i| h.moved(60, ours, false, t + ms(5_000 + i * 16))).collect();
        assert_eq!(signs, [Sign::Mouse]);
        // Pendant un trait, un petit geste suffit.
        assert_eq!((0..5).filter_map(|i| h.moved(25, ours, true, t + ms(9_000 + i * 16))).next(), Some(Sign::Mouse));
        // Le programme lit une page depuis dix secondes : la souris est à l'utilisateur.
        assert!((0..60).all(|i| h.moved(80, Some(ms(10_000)), false, t + ms(20_000 + i * 16)).is_none()));
    }
}
