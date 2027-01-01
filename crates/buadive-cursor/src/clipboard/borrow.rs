//! Emprunte le presse-papiers le temps d'un collage, puis rend à l'utilisateur ce qu'il avait copié (texte, image,
//! fichiers...). Le texte est fourni au moment où l'appli le lit : on sait donc quand il est vraiment lu, et l'ancien
//! contenu ne peut pas être collé à sa place. Windows est prié de ne pas le garder dans l'historique.
use anyhow::{anyhow, ensure, Result};
use parking_lot::Mutex;
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData, GetClipboardOwner, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, MsgWaitForMultipleObjects, PeekMessageW, RegisterClassW, HWND_MESSAGE,
    MSG, PM_REMOVE, QS_ALLINPUT, WINDOW_EX_STYLE, WINDOW_STYLE, WM_RENDERALLFORMATS, WM_RENDERFORMAT, WNDCLASSW,
};

const TEXT: u32 = 13;
/// Au-delà, copier l'ancien contenu prendrait trop de temps : on écrit au clavier à la place.
const MAX_KEPT: usize = 96 * 1024 * 1024;
/// Temps laissé à l'appli pour lire le texte, puis temps de garde après la lecture.
const READ_LIMIT: Duration = Duration::from_millis(1_500);
const LATE_READER: Duration = Duration::from_secs(6);
const AFTER_READ: Duration = Duration::from_millis(350);

/// Un seul usage du presse-papiers à la fois : une lecture attend que l'ancien contenu soit rendu.
static TURN: Mutex<()> = Mutex::new(());
static LENT: Mutex<Vec<u16>> = Mutex::new(Vec::new());
/// Une appli a demandé le texte.
static WAS_READ: AtomicBool = AtomicBool::new(false);

/// À prendre avant toute autre lecture ou écriture du presse-papiers par Sky.
pub(super) fn turn() -> parking_lot::MutexGuard<'static, ()> { TURN.lock() }

struct Open;
impl Open {
    fn new(owner: HWND) -> Result<Self> {
        for _ in 0..40 {
            if unsafe { OpenClipboard(owner) }.is_ok() { return Ok(Self); }
            std::thread::sleep(Duration::from_millis(10));
        }
        Err(anyhow!("the clipboard is busy"))
    }
}
impl Drop for Open { fn drop(&mut self) { unsafe { let _ = CloseClipboard(); } } }

fn global(bytes: &[u8]) -> Result<HANDLE> {
    unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1))?;
        let to = GlobalLock(mem) as *mut u8;
        ensure!(!to.is_null(), "no memory for the clipboard");
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), to, bytes.len());
        let _ = GlobalUnlock(mem);
        Ok(HANDLE(mem.0))
    }
}

fn put(format: u32, bytes: &[u8]) -> Result<()> { unsafe { SetClipboardData(format, global(bytes)?)?; } Ok(()) }

/// Formats liés à l'écran ou à l'appli qui les a posés, et ceux que Windows refait seul à partir d'un autre.
fn not_kept(format: u32, all: &[u32]) -> bool {
    match format {
        2 | 9 | 0x80..=0x8F | 0x200..=0x3FF => true,
        1 | 7 | 16 => all.contains(&TEXT),
        8 => all.contains(&17) && all.iter().position(|f| *f == 17) < all.iter().position(|f| *f == 8),
        _ => false,
    }
}

/// Copie de tout ce que l'utilisateur avait. Une erreur : son contenu ne pourrait pas être rendu.
fn keep(owner: HWND) -> Result<Vec<(u32, Vec<u8>)>> {
    let _open = Open::new(owner)?;
    let mut all = Vec::new();
    let mut f = 0;
    loop {
        f = unsafe { EnumClipboardFormats(f) };
        if f == 0 { break; }
        all.push(f);
    }
    // Un dessin vectoriel seul (3, 14) ne se copie pas ainsi.
    let names = [w!("DataObject"), w!("Ole Private Data")].map(|n| unsafe { RegisterClipboardFormatW(n) });
    let mut kept = Vec::new();
    let mut total = 0;
    let start = Instant::now();
    for &f in &all {
        if not_kept(f, &all) || matches!(f, 3 | 14) || names.contains(&f) { continue; }
        let Ok(h) = (unsafe { GetClipboardData(f) }) else { continue };
        let size = unsafe { GlobalSize(HGLOBAL(h.0)) };
        if size == 0 { continue; }
        total += size;
        ensure!(total <= MAX_KEPT && start.elapsed() < Duration::from_millis(900), "the copied content is too big to be put back");
        let from = unsafe { GlobalLock(HGLOBAL(h.0)) } as *const u8;
        if from.is_null() { continue; }
        kept.push((f, unsafe { std::slice::from_raw_parts(from, size) }.to_vec()));
        unsafe { let _ = GlobalUnlock(HGLOBAL(h.0)); }
    }
    ensure!(all.is_empty() || !kept.is_empty(), "the copied content cannot be put back");
    Ok(kept)
}

fn give_back(owner: HWND, kept: &[(u32, Vec<u8>)]) -> Result<()> {
    let _open = Open::new(owner)?;
    unsafe { EmptyClipboard()? };
    for (f, bytes) in kept { if let Err(e) = put(*f, bytes) { tracing::debug!("Clipboard format {f} not put back: {e:#}"); } }
    // Ce contenu est déjà dans l'historique de Windows, il n'a pas à y revenir.
    if !kept.is_empty() { hide_from_history(); }
    Ok(())
}

fn hide_from_history() {
    for (name, value) in [(w!("ExcludeClipboardContentFromMonitorProcessing"), 1u32), (w!("CanIncludeInClipboardHistory"), 0), (w!("CanUploadToCloudClipboard"), 0)] {
        let format = unsafe { RegisterClipboardFormatW(name) };
        if format != 0 { let _ = put(format, &value.to_le_bytes()); }
    }
}

fn lent_bytes() -> Vec<u8> { LENT.lock().iter().flat_map(|u| u.to_le_bytes()).collect() }

unsafe extern "system" fn owner_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_RENDERFORMAT if wp.0 as u32 == TEXT => {
            // Le lecteur a déjà ouvert le presse-papiers.
            let _ = put(TEXT, &lent_bytes());
            WAS_READ.store(true, Ordering::SeqCst);
            LRESULT(0)
        }
        // La fenêtre se ferme : rien à laisser derrière elle.
        WM_RENDERALLFORMATS => LRESULT(0),
        _ => unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
}

fn owner_window() -> Result<HWND> {
    const CLASS: PCWSTR = w!("SkyClipboard");
    unsafe {
        let module = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(owner_proc), hInstance: module.into(), lpszClassName: CLASS, ..Default::default() });
        Ok(CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, w!(""), WINDOW_STYLE(0), 0, 0, 0, 0, HWND_MESSAGE, None, module, None)?)
    }
}

/// Répond aux demandes de lecture pendant `limit`, ou jusqu'à ce que `done` soit vrai.
fn serve(limit: Duration, done: impl Fn() -> bool) {
    let end = Instant::now() + limit;
    while !done() {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() { return; }
        unsafe {
            MsgWaitForMultipleObjects(None, false, left.as_millis().clamp(1, 50) as u32, QS_ALLINPUT);
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&msg); }
        }
    }
}

/// L'appli qui a copié demande que personne ne le garde.
pub(super) fn kept_out() -> bool {
    use windows::Win32::System::DataExchange::{GetClipboardData, IsClipboardFormatAvailable, RegisterClipboardFormatW};
    unsafe {
        if IsClipboardFormatAvailable(RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"))).is_ok() || IsClipboardFormatAvailable(RegisterClipboardFormatW(w!("Clipboard Viewer Ignore"))).is_ok() { return true; }
        let history = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));
        if IsClipboardFormatAvailable(history).is_err() { return false; }
        // Illisible : par prudence, comme un refus.
        let Ok(_open) = Open::new(HWND::default()) else { return true };
        let Ok(h) = GetClipboardData(history) else { return true };
        let p = GlobalLock(windows::Win32::Foundation::HGLOBAL(h.0)) as *const u32;
        if p.is_null() { return true; }
        let no = *p == 0;
        let _ = GlobalUnlock(windows::Win32::Foundation::HGLOBAL(h.0));
        no
    }
}

/// Met `text` dans le presse-papiers, appelle `paste` (Ctrl+V), et rend l'ancien contenu un peu après la lecture.
/// Rend `true` quand l'appli a bien lu le texte. Une erreur : rien n'a été collé et l'ancien contenu est intact.
pub fn with_borrowed_clipboard(text: &str, paste: impl FnOnce() -> Result<()> + Send) -> Result<bool> {
    let units: Vec<u16> = text.replace("\r\n", "\n").replace('\n', "\r\n").encode_utf16().chain([0]).collect();
    let (ready_tx, ready) = mpsc::channel::<Result<()>>();
    let (go_tx, go) = mpsc::channel::<bool>();
    let (read_tx, read) = mpsc::channel::<bool>();
    std::thread::Builder::new().name("sky-clipboard".into()).spawn(move || {
        let _turn = TURN.lock();
        let prepared = (|| {
            let owner = owner_window()?;
            let kept = keep(owner).inspect_err(|_| unsafe { let _ = DestroyWindow(owner); })?;
            *LENT.lock() = units;
            WAS_READ.store(false, Ordering::SeqCst);
            let lend = || -> Result<()> {
                let _open = Open::new(owner)?;
                unsafe { EmptyClipboard()? };
                hide_from_history();
                // Sans contenu : Windows le demandera à notre fenêtre quand une appli le lira.
                unsafe { let _ = SetClipboardData(TEXT, HANDLE::default()); }
                Ok(())
            };
            if let Err(e) = lend() {
                let _ = give_back(owner, &kept);
                unsafe { let _ = DestroyWindow(owner); }
                return Err(e);
            }
            Ok((owner, kept))
        })();
        let (owner, kept) = match prepared { Ok(p) => p, Err(e) => { let _ = ready_tx.send(Err(e)); return; } };
        // Un gestionnaire de presse-papiers peut lire tout de suite : on ne saura alors pas quand l'appli lit.
        serve(Duration::from_millis(12), || false);
        let early = WAS_READ.load(Ordering::SeqCst);
        let _ = ready_tx.send(Ok(()));
        let sent = Cell::new(None);
        serve(Duration::from_secs(3), || { if let Ok(ok) = go.try_recv() { sent.set(Some(ok)); } sent.get().is_some() });
        if sent.get() == Some(true) {
            let seen = || WAS_READ.load(Ordering::SeqCst);
            serve(READ_LIMIT, seen);
            let _ = read_tx.send(seen());
            // Une appli lente finit par lire : ne pas lui donner l'ancien contenu à la place.
            if !seen() { serve(LATE_READER, seen); }
            serve(if early { AFTER_READ * 3 } else { AFTER_READ }, || false);
        }
        // L'utilisateur a copié autre chose entre-temps : c'est à lui, on n'y touche pas.
        let still_ours = unsafe { GetClipboardOwner() }.is_ok_and(|h| h == owner);
        if still_ours && let Err(e) = give_back(owner, &kept) { tracing::warn!("Clipboard not given back: {e:#}"); }
        LENT.lock().clear();
        unsafe { let _ = DestroyWindow(owner); }
    })?;
    ready.recv().map_err(|_| anyhow!("clipboard helper stopped"))??;
    let sent = paste();
    let _ = go_tx.send(sent.is_ok());
    sent?;
    Ok(read.recv_timeout(READ_LIMIT + Duration::from_secs(1)).unwrap_or(false))
}
