//! Fenêtres de Sky : une page locale par fenêtre, sans bord ni barre de navigateur (WebView2, fourni avec Windows 11).
//! Toutes partagent un seul moteur, fermé avec la dernière fenêtre.
use crate::squares::Area;
use anyhow::{anyhow, ensure, Context, Result};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    CoreWebView2EnvironmentOptions, CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    NavigationStartingEventHandler, NewWindowRequestedEventHandler, PermissionRequestedEventHandler, ProcessFailedEventHandler, WebMessageReceivedEventHandler,
    DownloadStartingEventHandler,
};
use windows::core::{s, w, Interface, HRESULT, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{COLORREF, E_FAIL, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUNDSMALL};
use windows::Win32::Graphics::Gdi::CreateSolidBrush;
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR};
use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Couleur de fond de la page : la fenêtre n'est jamais blanche, même avant le premier affichage.
const BACK: (u8, u8, u8) = (17, 19, 26);
const LIGHT: (u8, u8, u8) = (255, 255, 255);
const GLIDE: Duration = Duration::from_millis(190);
const WAKE: u32 = WM_APP + 7;
/// Chargeur officiel de Microsoft, posé à côté des réglages au premier usage.
static LOADER: &[u8] = include_bytes!("../assets/WebView2Loader.dll");

#[derive(Debug, Clone)]
pub struct Pane { pub id: usize, pub title: String, pub url: String, pub area: Area }

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Lien cliqué : à ouvrir dans le navigateur habituel.
    Link(String),
    /// Déplacée à la souris.
    Moved(usize, Area),
    /// Fermée par l'utilisateur (Alt+F4, barre des tâches).
    Closed(usize),
    /// Le moteur ne démarre pas ou s'est arrêté.
    Failed(String),
}

enum Cmd { Add(Pane), Place(usize, Area, bool), Close(usize), Raise, CloseAll }

/// Fermer ou lâcher la poignée ferme toutes les fenêtres et libère le moteur.
pub struct Glass { tx: mpsc::Sender<Cmd>, control: isize }

impl Glass {
    /// `inside` : début des seules adresses que les fenêtres peuvent afficher.
    pub fn open(panes: Vec<Pane>, inside: String, on: impl Fn(Event) + Send + 'static) -> Result<Self> { Self::start(panes, inside, BACK, on) }
    /// Même chose pour une page à fond blanc.
    pub fn open_light(panes: Vec<Pane>, inside: String, on: impl Fn(Event) + Send + 'static) -> Result<Self> { Self::start(panes, inside, LIGHT, on) }
    fn start(panes: Vec<Pane>, inside: String, back: (u8, u8, u8), on: impl Fn(Event) + Send + 'static) -> Result<Self> {
        let (tx, rx) = mpsc::channel();
        let (ready, started) = mpsc::channel();
        std::thread::Builder::new().name("sky-panels".into()).spawn(move || {
            unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
            run(panes, inside, back, Box::new(on), rx, ready);
            unsafe { CoUninitialize(); }
        })?;
        let control = started.recv_timeout(Duration::from_secs(4)).map_err(|_| anyhow!("fenêtres bloquées"))??;
        Ok(Self { tx, control })
    }
    fn tell(&self, c: Cmd) {
        let _ = self.tx.send(c);
        unsafe { let _ = PostMessageW(HWND(self.control as *mut _), WAKE, WPARAM(0), LPARAM(0)); }
    }
    pub fn add(&self, pane: Pane) { self.tell(Cmd::Add(pane)); }
    pub fn place(&self, id: usize, to: Area, smooth: bool) { self.tell(Cmd::Place(id, to, smooth)); }
    pub fn close(&self, id: usize) { self.tell(Cmd::Close(id)); }
    pub fn raise(&self) { self.tell(Cmd::Raise); }
}
impl Drop for Glass { fn drop(&mut self) { self.tell(Cmd::CloseAll); } }

struct Window { id: usize, url: String, web: Option<ICoreWebView2Controller>, glide: Option<(Area, Area, Instant)>, dragging: bool }
struct State {
    windows: HashMap<isize, Window>,
    engine: Option<ICoreWebView2Environment>,
    rx: mpsc::Receiver<Cmd>,
    on: std::rc::Rc<dyn Fn(Event)>,
    inside: std::rc::Rc<str>,
    control: isize,
    back: (u8, u8, u8),
}
thread_local! { static STATE: RefCell<Option<State>> = const { RefCell::new(None) }; }

/// Jamais gardé pendant un appel à Windows : la même fonction peut être rappelée au milieu.
fn with<T>(f: impl FnOnce(&mut State) -> T) -> Option<T> { STATE.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.as_mut().map(f))) }
fn say(e: Event) { if let Some(on) = with(|s| s.on.clone()) { on(e); } }
fn area(hwnd: HWND) -> Area {
    let mut r = RECT::default();
    unsafe { let _ = GetWindowRect(hwnd, &mut r); }
    (r.left, r.top, r.right - r.left, r.bottom - r.top)
}
fn of(id: usize) -> Option<HWND> { with(|s| s.windows.iter().find(|(_, w)| w.id == id).map(|(h, _)| HWND(*h as *mut _))).flatten() }

fn run(panes: Vec<Pane>, inside: String, back: (u8, u8, u8), on: Box<dyn Fn(Event) + Send>, rx: mpsc::Receiver<Cmd>, ready: mpsc::Sender<Result<isize>>) {
    let control = unsafe { class().and_then(|_| {
        CreateWindowExW(WINDOW_EX_STYLE(0), w!("SkyPanel"), w!(""), WINDOW_STYLE(0), 0, 0, 0, 0, HWND_MESSAGE, None, GetModuleHandleW(None)?, None).map_err(Into::into)
    }) };
    let control = match control { Ok(h) => h, Err(e) => { let _ = ready.send(Err(e)); return } };
    let id = control.0 as isize;
    STATE.with(|s| *s.borrow_mut() = Some(State { windows: HashMap::new(), engine: None, rx, on: std::rc::Rc::new(move |e| on(e)), inside: inside.into(), control: id, back }));
    // Les carrés apparaissent tout de suite, avant même que le moteur soit prêt.
    for p in panes { add(p); }
    let _ = ready.send(Ok(id));
    if let Err(e) = start_engine() { say(Event::Failed(format!("{e:#}"))); }
    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    let left = STATE.with(|s| s.borrow_mut().take());
    drop(left);
}

unsafe fn class() -> Result<()> {
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc), hInstance: GetModuleHandleW(None)?.into(), lpszClassName: w!("SkyPanel"), hCursor: LoadCursorW(None, IDC_ARROW)?,
            hbrBackground: CreateSolidBrush(COLORREF(u32::from_le_bytes([BACK.0, BACK.1, BACK.2, 0]))),
            hIcon: LoadIconW(GetModuleHandleW(None)?, PCWSTR(1 as *const u16)).unwrap_or_default(), ..Default::default()
        };
        RegisterClassW(&class);
        // La même, à fond blanc : pas d'éclair sombre avant une page claire.
        RegisterClassW(&WNDCLASSW { lpszClassName: w!("SkyPanelClair"), hbrBackground: CreateSolidBrush(COLORREF(0x00ff_ffff)), ..class });
        Ok(())
    }
}

fn add(p: Pane) {
    let (x, y, w, h) = p.area;
    let class = if with(|s| s.back == LIGHT).unwrap_or(false) { w!("SkyPanelClair") } else { w!("SkyPanel") };
    let made = unsafe { CreateWindowExW(WS_EX_APPWINDOW, class, &HSTRING::from(p.title.as_str()), WS_POPUP | WS_CLIPCHILDREN, x, y, w, h, None, None,
        GetModuleHandleW(None).unwrap_or_default(), None) };
    let Ok(hwnd) = made else { return say(Event::Failed("fenêtre refusée par Windows".into())) };
    unsafe {
        // Windows 11 : coins doux et bord discret. Sans effet ailleurs.
        let (corner, edge) = (DWMWCP_ROUNDSMALL, COLORREF(0x00342b28));
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &corner as *const _ as *const _, 4);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, &edge as *const _ as *const _, 4);
    }
    with(|s| s.windows.insert(hwnd.0 as isize, Window { id: p.id, url: p.url, web: None, glide: None, dragging: false }));
    unsafe { let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE); }
    crate::desk::raise(hwnd.0 as isize);
    if let Some(engine) = with(|s| s.engine.clone()).flatten() { fill(&engine, hwnd); }
}

fn data_folder() -> std::path::PathBuf {
    buadive_core::paths::local_data_root().unwrap_or_else(std::env::temp_dir).join("BUADive-Computer")
}

type Create = unsafe extern "system" fn(PCWSTR, PCWSTR, *mut core::ffi::c_void, *mut core::ffi::c_void) -> HRESULT;
type Version = unsafe extern "system" fn(PCWSTR, *mut PWSTR) -> HRESULT;

/// `(créer, version)` du chargeur officiel.
fn loader() -> Result<(Create, Version)> {
    let dir = data_folder().join("panneaux");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("WebView2Loader.dll");
    // Toujours notre copie exacte, jamais un fichier modifié.
    if std::fs::read(&path).ok().as_deref() != Some(LOADER) { std::fs::write(&path, LOADER).context("chargeur WebView2")?; }
    unsafe {
        let dll = LoadLibraryExW(&HSTRING::from(path.as_path()), None, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32)?;
        let create = GetProcAddress(dll, s!("CreateCoreWebView2EnvironmentWithOptions")).context("chargeur WebView2 incomplet")?;
        let version = GetProcAddress(dll, s!("GetAvailableCoreWebView2BrowserVersionString")).context("chargeur WebView2 incomplet")?;
        Ok((std::mem::transmute::<unsafe extern "system" fn() -> isize, Create>(create), std::mem::transmute::<unsafe extern "system" fn() -> isize, Version>(version)))
    }
}

/// Version du moteur installé sur ce PC.
pub fn engine_version() -> Result<String> {
    let (_, version) = loader()?;
    let mut text = PWSTR::null();
    unsafe {
        version(PCWSTR::null(), &mut text).ok().context("WebView2 absent")?;
        ensure!(!text.is_null(), "WebView2 absent");
        let out = text.to_string()?;
        CoTaskMemFree(Some(text.0 as *const _));
        Ok(out)
    }
}

fn start_engine() -> Result<()> {
    engine_version()?;
    let (create, _) = loader()?;
    let options = CoreWebView2EnvironmentOptions::default();
    // Un seul processus pour toutes les cases, et aucun service en arrière-plan.
    unsafe { options.set_additional_browser_arguments("--process-per-site --disable-background-networking --disable-sync --disable-component-update --disable-extensions --no-first-run --no-default-browser-check".into()); }
    let options: ICoreWebView2EnvironmentOptions = options.into();
    let done = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(|result, engine| {
        match (result, engine) {
            (Ok(()), Some(engine)) => {
                let waiting: Vec<isize> = with(|s| { s.engine = Some(engine.clone()); s.windows.keys().copied().collect() }).unwrap_or_default();
                for h in waiting { fill(&engine, HWND(h as *mut _)); }
            }
            (e, _) => say(Event::Failed(format!("moteur : {:?}", e.err()))),
        }
        Ok(())
    }));
    let folder = HSTRING::from(data_folder().join("panneaux").join("donnees").as_path());
    unsafe { create(PCWSTR::null(), PCWSTR(folder.as_ptr()), options.as_raw(), done.as_raw()).ok()? };
    Ok(())
}

fn fill(engine: &ICoreWebView2Environment, hwnd: HWND) {
    let key = hwnd.0 as isize;
    let done = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |result, web| {
        let web = match (result, web) { (Ok(()), Some(w)) => w, (e, _) => { say(Event::Failed(format!("case : {:?}", e.err()))); return Ok(()) } };
        // Fermée pendant le chargement.
        let Some((url, inside)) = with(|s| s.windows.get(&key).map(|w| (w.url.clone(), s.inside.clone()))).flatten() else { unsafe { let _ = web.Close(); } return Ok(()) };
        if let Err(e) = unsafe { prepare(&web, hwnd, &url, inside) } { say(Event::Failed(format!("case : {e}"))); return Ok(()) }
        with(|s| if let Some(w) = s.windows.get_mut(&key) { w.web = Some(web); });
        Ok(())
    }));
    if let Err(e) = unsafe { engine.CreateCoreWebView2Controller(hwnd, &done) } { say(Event::Failed(format!("case : {e}"))); }
}

/// Lit puis libère un texte rendu par WebView2.
unsafe fn text(get: impl FnOnce(*mut PWSTR) -> windows::core::Result<()>) -> String {
    let mut p = PWSTR::null();
    if get(&mut p).is_err() || p.is_null() { return String::new(); }
    unsafe {
        let out = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const _));
        out
    }
}

unsafe fn prepare(web: &ICoreWebView2Controller, hwnd: HWND, url: &str, inside: std::rc::Rc<str>) -> windows::core::Result<()> {
    unsafe {
        let back = with(|s| s.back).unwrap_or(BACK);
        if let Ok(c) = web.cast::<ICoreWebView2Controller2>() { let _ = c.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 255, R: back.0, G: back.1, B: back.2 }); }
        let mut r = RECT::default();
        GetClientRect(hwnd, &mut r)?;
        web.SetBounds(r)?;
        let view = web.CoreWebView2()?;
        let set = view.Settings()?;
        set.SetAreDefaultContextMenusEnabled(false)?;
        set.SetAreDevToolsEnabled(false)?;
        set.SetIsStatusBarEnabled(false)?;
        set.SetIsZoomControlEnabled(false)?;
        set.SetAreHostObjectsAllowed(false)?;
        set.SetIsBuiltInErrorPageEnabled(false)?;
        set.SetAreDefaultScriptDialogsEnabled(false)?;
        if let Ok(s) = set.cast::<ICoreWebView2Settings3>() { let _ = s.SetAreBrowserAcceleratorKeysEnabled(false); }
        let mut token = Default::default();
        // Rien d'autre que la page de Sky ne s'affiche ici.
        view.add_NavigationStarting(&NavigationStartingEventHandler::create(Box::new(move |_, e| {
            if let Some(e) = e && !text(|p| e.Uri(p)).starts_with(&*inside) { e.SetCancel(true)?; }
            Ok(())
        })), &mut token)?;
        view.add_NewWindowRequested(&NewWindowRequestedEventHandler::create(Box::new(|_, e| {
            if let Some(e) = e {
                e.SetHandled(true)?;
                let mut user = Default::default();
                e.IsUserInitiated(&mut user)?;
                if user.as_bool() { say(Event::Link(text(|p| e.Uri(p)))); }
            }
            Ok(())
        })), &mut token)?;
        view.add_PermissionRequested(&PermissionRequestedEventHandler::create(Box::new(|_, e| {
            if let Some(e) = e { e.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?; }
            Ok(())
        })), &mut token)?;
        view.add_ProcessFailed(&ProcessFailedEventHandler::create(Box::new(|_, e| {
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            if let Some(e) = e { e.ProcessFailedKind(&mut kind)?; }
            // Le processus graphique se relance tout seul : seuls ceux-ci vident la case.
            if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED || kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
                say(Event::Failed(format!("moteur arrêté ({})", kind.0)));
            }
            Ok(())
        })), &mut token)?;
        if let Ok(v) = view.cast::<ICoreWebView2_4>() {
            v.add_DownloadStarting(&DownloadStartingEventHandler::create(Box::new(|_, e| { if let Some(e) = e { e.SetCancel(true)?; } Ok(()) })), &mut token)?;
        }
        let key = hwnd.0 as isize;
        view.add_WebMessageReceived(&WebMessageReceivedEventHandler::create(Box::new(move |_, e| {
            let Some(e) = e else { return Ok(()) };
            if text(|p| e.TryGetWebMessageAsString(p)) == "drag" {
                with(|s| if let Some(w) = s.windows.get_mut(&key) { w.glide = None; w.dragging = true; });
                let _ = ReleaseCapture();
                let _ = PostMessageW(HWND(key as *mut _), WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), LPARAM(0));
            }
            Ok(())
        })), &mut token)?;
        web.SetIsVisible(true)?;
        view.Navigate(&HSTRING::from(url)).map_err(|e| if e.code().is_ok() { E_FAIL.into() } else { e })
    }
}

fn step_glides() {
    let now = Instant::now();
    let moves: Vec<(isize, Area, bool)> = with(|s| s.windows.iter_mut().filter_map(|(h, w)| {
        let (from, to, start) = w.glide?;
        let t = (now.duration_since(start).as_secs_f32() / GLIDE.as_secs_f32()).min(1.);
        let k = 1. - (1. - t).powi(3);
        let mix = |a: i32, b: i32| a + ((b - a) as f32 * k).round() as i32;
        if t >= 1. { w.glide = None; }
        Some((*h, (mix(from.0, to.0), mix(from.1, to.1), mix(from.2, to.2), mix(from.3, to.3)), t >= 1.))
    }).collect()).unwrap_or_default();
    for (h, a, _) in &moves { unsafe { let _ = SetWindowPos(HWND(*h as *mut _), None, a.0, a.1, a.2, a.3, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOCOPYBITS); } }
    if moves.iter().all(|m| m.2) && let Some(c) = with(|s| s.control) { unsafe { let _ = KillTimer(HWND(c as *mut _), 1); } }
}

fn close(hwnd: HWND) {
    let gone = with(|s| s.windows.remove(&(hwnd.0 as isize))).flatten();
    if let Some(web) = gone.and_then(|w| w.web) { unsafe { let _ = web.Close(); } }
    unsafe { let _ = DestroyWindow(hwnd); }
}

fn obey() {
    while let Some(cmd) = with(|s| s.rx.try_recv().ok()).flatten() {
        match cmd {
            Cmd::Add(p) => add(p),
            Cmd::Place(id, to, smooth) => if let Some(h) = of(id) {
                crate::desk::raise(h.0 as isize);
                if smooth {
                    with(|s| if let Some(w) = s.windows.get_mut(&(h.0 as isize)) { w.glide = Some((area(h), to, Instant::now())); });
                    if let Some(c) = with(|s| s.control) { unsafe { SetTimer(HWND(c as *mut _), 1, 10, None); } }
                } else { unsafe { let _ = SetWindowPos(h, None, to.0, to.1, to.2, to.3, SWP_NOZORDER | SWP_NOACTIVATE); } }
            },
            Cmd::Close(id) => if let Some(h) = of(id) { close(h); },
            Cmd::Raise => for h in with(|s| s.windows.keys().copied().collect::<Vec<_>>()).unwrap_or_default() { crate::desk::raise(h); },
            Cmd::CloseAll => {
                for h in with(|s| s.windows.keys().copied().collect::<Vec<_>>()).unwrap_or_default() { close(HWND(h as *mut _)); }
                with(|s| s.engine = None);
                unsafe { PostQuitMessage(0); }
                return;
            }
        }
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let key = hwnd.0 as isize;
    match msg {
        WAKE => { obey(); LRESULT(0) }
        WM_TIMER => { step_glides(); LRESULT(0) }
        WM_SIZE => {
            if let Some(web) = with(|s| s.windows.get(&key).and_then(|w| w.web.clone())).flatten() {
                let mut r = RECT::default();
                unsafe { let _ = GetClientRect(hwnd, &mut r); let _ = web.SetBounds(r); }
            }
            LRESULT(0)
        }
        WM_MOVE => {
            if let Some(web) = with(|s| s.windows.get(&key).and_then(|w| w.web.clone())).flatten() { unsafe { let _ = web.NotifyParentWindowPositionChanged(); } }
            LRESULT(0)
        }
        WM_EXITSIZEMOVE => {
            let moved = with(|s| s.windows.get_mut(&key).and_then(|w| std::mem::take(&mut w.dragging).then_some(w.id))).flatten();
            if let Some(id) = moved { say(Event::Moved(id, area(hwnd))); }
            LRESULT(0)
        }
        WM_CLOSE => {
            let id = with(|s| s.windows.get(&key).map(|w| w.id)).flatten();
            close(hwnd);
            if let Some(id) = id { say(Event::Closed(id)); }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}
