//! Prévient quand un téléchargement est fini. Windows réveille ce fil quand le dossier change : rien ne tourne
//! entre-temps. Seul le nom du fichier est lu, il s'affiche et ne part nulle part.
use buadive_core::sayf;
use buadive_core::persona::say;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

static ON: AtomicBool = AtomicBool::new(false);

const PARTIAL: &[&str] = &["crdownload", "opdownload", "part", "partial", "tmp", "download", "!ut", "aria2"];
fn partial(name: &str) -> bool { name.rsplit_once('.').is_some_and(|(_, e)| PARTIAL.contains(&e.to_lowercase().as_str())) }

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change { From(String), To(String), Other }

/// Les fichiers finis : un nom provisoire qui devient un vrai nom.
#[derive(Default)]
struct Finished { from: Option<String> }
impl Finished {
    fn next(&mut self, c: Change) -> Option<String> {
        match c {
            Change::From(n) => { self.from = Some(n); None }
            Change::To(n) => self.from.take().filter(|f| partial(f) && !partial(&n) && !n.starts_with('.')).map(|_| n),
            Change::Other => None,
        }
    }
}

fn sentence(files: &[String]) -> String {
    let short = |n: &String| { let n = n.rsplit(['\\', '/']).next().unwrap_or(n); if n.chars().count() > 48 { let start: String = n.chars().take(30).collect(); let end: String = n.chars().skip(n.chars().count() - 14).collect(); format!("{start}…{end}") } else { n.to_string() } };
    match files {
        [one] => sayf!("Téléchargement fini : {}", "Download finished: {}", short(one)),
        many if many.len() <= 3 => sayf!("{} téléchargements finis : {}", "{} downloads finished: {}", many.len(), many.iter().map(short).collect::<Vec<_>>().join(", ")),
        many => sayf!("{} téléchargements finis.", "{} downloads finished.", many.len()),
    }
}

/// « Où en est mon téléchargement ? », d'après le dossier.
pub fn status(dir: &Path) -> String {
    let mut running = Vec::new();
    let mut last: Option<(std::time::SystemTime, String)> = None;
    let Ok(all) = std::fs::read_dir(dir) else { return say("Je n'arrive pas à lire ton dossier Téléchargements.", "I can't read your Downloads folder.").into() };
    for e in all.flatten() {
        let (name, Ok(meta)) = (e.file_name().to_string_lossy().to_string(), e.metadata()) else { continue };
        if !meta.is_file() || name.eq_ignore_ascii_case("desktop.ini") || name.starts_with('.') { continue; }
        let at = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
        let fresh = at.elapsed().map_or(true, |d| d.as_secs() < 120);
        if partial(&name) {
            if fresh { running.push(sayf!("{} ({} reçus)", "{} ({} received)", name.rsplit_once('.').map_or("", |n| n.0), crate::perf::size(meta.len()))); }
        } else if last.as_ref().is_none_or(|l| at > l.0) { last = Some((at, name)); }
    }
    let ago = |t: std::time::SystemTime| match t.elapsed().map_or(0, |d| d.as_secs() / 60) { 0 => say("à l'instant", "just now").to_string(), m if m < 60 => sayf!("il y a {m} min", "{m} min ago"), m if m < 2_880 => sayf!("il y a {} h", "{} h ago", m / 60), m => sayf!("il y a {} jours", "{} days ago", m / 1_440) };
    match (running.len(), last) {
        (0, Some((at, name))) => sayf!("Aucun téléchargement en cours. Dernier fichier reçu : {name}, {}.", "No download in progress. Last file received: {name}, {}.", ago(at)),
        (0, None) => say("Aucun téléchargement en cours.", "No download in progress.").into(),
        (1, _) => sayf!("Encore en cours : {}.", "Still in progress: {}.", running[0]),
        (n, _) => sayf!("{n} téléchargements en cours : {}.", "{n} downloads in progress: {}.", running.join(", ")),
    }
}

pub fn folder() -> Option<PathBuf> { place(buadive_core::daily::facts::Place::Downloads) }

/// Les vrais dossiers de l'utilisateur : Windows les déplace parfois dans OneDrive.
pub fn place(which: buadive_core::daily::facts::Place) -> Option<PathBuf> {
    use buadive_core::daily::facts::Place::*;
    #[cfg(windows)]
    unsafe {
        use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Pictures, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
        let id = match which { Desktop => &FOLDERID_Desktop, Documents => &FOLDERID_Documents, Downloads => &FOLDERID_Downloads, Pictures => &FOLDERID_Pictures };
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
    #[cfg(not(windows))]
    buadive_core::paths::home_dir().map(|h| h.join(match which { Desktop => "Desktop", Documents => "Documents", Downloads => "Downloads", Pictures => "Pictures" })).filter(|p| p.is_dir())
}

/// Allume ou éteint. Le fil qui surveille n'existe que si les alertes ont servi au moins une fois.
pub fn set(on: bool, show: impl Fn(String) + Send + 'static) {
    ON.store(on, Ordering::Release);
    if !on { return; }
    #[cfg(windows)]
    {
        static STARTED: AtomicBool = AtomicBool::new(false);
        let Some(dir) = folder().filter(|d| d.is_dir()) else { return };
        if STARTED.swap(true, Ordering::AcqRel) { return; }
        let _ = std::thread::Builder::new().name("telechargements".into()).stack_size(128 * 1024).spawn(move || {
            if let Err(e) = live::watch(&dir, show) { tracing::warn!("Downloads folder not watched: {e}"); }
            STARTED.store(false, Ordering::Release);
        });
    }
    #[cfg(not(windows))]
    { let _ = show; }
}

#[cfg(windows)]
mod live {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use std::time::{Duration, Instant};
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
    use windows::Win32::Storage::FileSystem::*;
    use windows::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};
    use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject, INFINITE};

    struct Close(HANDLE);
    impl Drop for Close { fn drop(&mut self) { unsafe { let _ = CloseHandle(self.0); } } }

    fn read(buf: &[u8]) -> Vec<Change> {
        let mut out = Vec::new();
        let mut at = 0;
        let int = |i: usize| buf.get(i..i + 4).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()));
        loop {
            let (next, action, len) = (int(at) as usize, int(at + 4), int(at + 8) as usize);
            let Some(name) = buf.get(at + 12..at + 12 + len) else { break };
            let name = String::from_utf16_lossy(&name.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>());
            out.push(match FILE_ACTION(action) { FILE_ACTION_RENAMED_OLD_NAME => Change::From(name), FILE_ACTION_RENAMED_NEW_NAME => Change::To(name), _ => Change::Other });
            if next == 0 { break; }
            at += next;
        }
        out
    }

    fn busy() -> bool { buadive_cursor::game_running() || buadive_cursor::desk::full_screen() }

    pub fn watch(dir: &Path, show: impl Fn(String)) -> windows::core::Result<()> {
        unsafe {
            let wide: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
            let folder = Close(CreateFileW(PCWSTR(wide.as_ptr()), FILE_LIST_DIRECTORY.0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED, None)?);
            let event = Close(CreateEventW(None, true, false, None)?);
            // Aligné sur quatre octets, comme Windows le demande.
            let mut buf = vec![0u32; 4096];
            let mut finished = Finished::default();
            let mut ready: Vec<String> = Vec::new();
            let mut since = Instant::now();
            loop {
                let mut o = OVERLAPPED { hEvent: event.0, ..Default::default() };
                // Seulement les noms : un gros téléchargement qui avance ne réveille pas ce fil.
                ReadDirectoryChangesW(folder.0, buf.as_mut_ptr() as *mut _, (buf.len() * 4) as u32, false, FILE_NOTIFY_CHANGE_FILE_NAME, None, Some(&mut o), None)?;
                // Toujours attendre la fin de cette lecture avant d'en lancer une autre : Windows écrit dans `buf`.
                loop {
                    let wait = if ready.is_empty() { INFINITE } else if busy() { 20_000 } else { 1_500 };
                    if WaitForSingleObject(event.0, wait) == WAIT_OBJECT_0 { break; }
                    if !ready.is_empty() && !busy() && since.elapsed() >= Duration::from_millis(1_400) {
                        if ON.load(Ordering::Acquire) { show(sentence(&ready)); }
                        ready.clear();
                    }
                }
                let mut n = 0;
                GetOverlappedResult(folder.0, &o, &mut n, false)?;
                if n == 0 { continue; }
                let bytes = std::slice::from_raw_parts(buf.as_ptr() as *const u8, (n as usize).min(buf.len() * 4));
                for c in read(bytes) {
                    if let Some(name) = finished.next(c) && ON.load(Ordering::Acquire) && std::fs::metadata(dir.join(&name)).is_ok_and(|m| m.is_file() && m.len() > 0) && !ready.contains(&name) {
                        ready.push(name);
                        since = Instant::now();
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_finished_download_counts() {
        let mut f = Finished::default();
        let mut run = |list: &[(&str, &str)]| list.iter().filter_map(|(a, b)| f.next(Change::From(a.to_string())).or(f.next(Change::To(b.to_string())))).collect::<Vec<_>>();
        // Chrome et Edge, Opera, Firefox.
        assert_eq!(run(&[("Non confirmé 812.crdownload", "photo.zip"), ("jeu.exe.opdownload", "jeu.exe"), ("aZ3.pdf.part", "cours.pdf")]), ["photo.zip", "jeu.exe", "cours.pdf"]);
        // Renommé à la main, ou un nom provisoire qui change.
        assert!(run(&[("a.txt", "b.txt"), ("x.tmp", "x.crdownload"), ("x.zip", "x.tmp")]).is_empty());
        assert_eq!(f.next(Change::Other), None);
    }

    #[test]
    fn says_it_in_one_line() {
        assert_eq!(sentence(&["photo.zip".into()]), "Téléchargement fini : photo.zip");
        assert_eq!(sentence(&["a.zip".into(), "b.zip".into()]), "2 téléchargements finis : a.zip, b.zip");
        assert!(sentence(&["x".repeat(200) + ".mp4"]).chars().count() < 75);
    }

    #[test]
    fn status_reads_the_folder() {
        let dir = std::env::temp_dir().join(format!("sky-dl-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(status(&dir), say("Aucun téléchargement en cours.", "No download in progress."));
        std::fs::write(dir.join("cours.pdf"), "x").unwrap();
        assert_eq!(status(&dir), "Aucun téléchargement en cours. Dernier fichier reçu : cours.pdf, à l'instant.");
        std::fs::write(dir.join("jeu.zip.opdownload"), vec![0; 3 * 1_048_576]).unwrap();
        assert_eq!(status(&dir), "Encore en cours : jeu.zip (3 Mo reçus).");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
