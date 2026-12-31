//! Per-user Windows setup. The release asset is the application itself.
use anyhow::{Context, Result};
use std::{
    fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use windows::{
    Win32::{
        System::Com::*,
        UI::Shell::{IShellLinkW, ShellLink},
    },
    core::{HSTRING, Interface},
};
use buadive_core::brand;
use crate::lang::tr;
pub const ASSET: &str = brand::SETUP;

pub fn installed_path() -> Result<PathBuf> {
    Ok(
        PathBuf::from(std::env::var_os("LOCALAPPDATA").context("Missing LocalAppData")?)
            .join("Programs")
            .join(brand::NAME)
            .join(brand::EXE),
    )
}

pub fn updates_dir() -> Result<PathBuf> {
    Ok(installed_path()?.parent().context("Missing installation folder")?.join("Updates"))
}

/// Retries brief Windows Defender / sharing locks when moving freshly written executables.
pub fn rename_with_retry(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut last_err = None;
    for attempt in 0..15 {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(err) => {
                let retryable = err.kind() == std::io::ErrorKind::PermissionDenied
                    || matches!(err.raw_os_error(), Some(5 | 32));
                if !retryable || attempt == 14 {
                    return Err(err);
                }
                last_err = Some(err);
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
    }
    Err(last_err.unwrap_or_else(|| std::io::Error::other("rename failed")))
}

/// Un raccourci vers `target`. Un raccourci existant garde sa place et change de cible.
fn link(target: &Path, shortcut: &Path) -> Result<()> {
    let folder = target.parent().context("Missing installation folder")?;
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let result = (|| -> Result<()> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(target))?;
            link.SetWorkingDirectory(&HSTRING::from(folder))?;
            link.SetDescription(&HSTRING::from(brand::NAME))?;
            link.cast::<IPersistFile>()?.Save(&HSTRING::from(shortcut), true)?;
            Ok(())
        })();
        CoUninitialize();
        result.context("Could not save the Start menu shortcut")
    }
}

fn copy_app(source: &Path, target: &Path, shortcut: &Path) -> Result<()> {
    let folder = target.parent().context("Missing installation folder")?;
    fs::create_dir_all(folder).context("Could not create the installation directory")?;
    fs::create_dir_all(shortcut.parent().context("Missing Start menu")?).context("Could not create the Start menu directory")?;
    // Les licences des projets d'origine accompagnent toujours l'application.
    let _ = fs::write(folder.join("THIRD_PARTY_LICENSES.txt"), include_str!("../../../../THIRD_PARTY_LICENSES.md"));
    let _ = fs::write(folder.join("LICENSE.txt"), include_str!("../../../../LICENSE"));
    let temp = target.with_extension(format!("{}.tmp", std::process::id()));
    fs::copy(source, &temp).context("Could not copy the application into the installation directory")?;
    // Windows allows renaming a running program, so an older copy never blocks the update.
    let old = target.with_extension("old");
    let _ = fs::remove_file(&old);
    let _ = fs::rename(target, &old);
    if let Err(err) = rename_with_retry(&temp, target) {
        let _ = fs::remove_file(&temp);
        return Err(err).context("Close the application and try setup again");
    }
    let _ = fs::remove_file(&old);
    link(target, shortcut)
}

/// Explorer may give setup a private console that has already been detached.
/// Do not duplicate invalid console handles into the installed GUI process.
pub fn launch_app(target: &Path) -> Result<()> {
    Command::new(target)
        .current_dir(target.parent().context("Missing application directory")?)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(0x08000000) // CREATE_NO_WINDOW
        .spawn()
        .with_context(|| format!("Could not launch {}", target.display()))?;
    Ok(())
}

fn known_folder(id: &windows::core::GUID) -> Option<PathBuf> {
    use windows::Win32::UI::Shell::{KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    unsafe {
        let raw = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let path = raw.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(raw.0 as *const _));
        path.filter(|p| p.is_dir())
    }
}
/// Le vrai Bureau, même déplacé dans OneDrive.
fn desktop() -> Option<PathBuf> {
    known_folder(&windows::Win32::UI::Shell::FOLDERID_Desktop).or_else(|| std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("Desktop")).filter(|d| d.is_dir()))
}

/// Le programme visé par un raccourci.
fn link_target(link: &Path) -> Option<PathBuf> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let found = (|| {
            let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
            shell.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(link), STGM_READ).ok()?;
            let mut path = [0u16; 1024];
            shell.GetPath(&mut path, std::ptr::null_mut(), 0).ok()?;
            let len = path.iter().position(|c| *c == 0)?;
            (len > 0).then(|| PathBuf::from(String::from_utf16_lossy(&path[..len])))
        })();
        CoUninitialize();
        found
    }
}

/// Retire les raccourcis d'un ancien nom, seulement s'ils ouvrent bien notre programme. Rend vrai s'il y en avait.
fn remove_old_links(folder: &Path) -> bool {
    let mut found = false;
    for name in brand::OLD_SHORTCUTS {
        let link = folder.join(name);
        if link.is_file() && link_target(&link).is_some_and(|t| opens_us(&t)) {
            found |= fs::remove_file(&link).is_ok();
        }
    }
    found
}

fn hidden(program: &str, args: &[&str]) {
    let _ = Command::new(program).args(args).creation_flags(0x08000000).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
}

/// Ferme les copies qui tournent, sous l'ancien et le nouveau nom, sauf ce programme-ci.
fn close_running() {
    let me = format!("PID ne {}", std::process::id());
    for exe in std::iter::once(&brand::EXE).chain(brand::OLD_EXES) { hidden("taskkill", &["/F", "/IM", exe, "/FI", &me]); }
    std::thread::sleep(std::time::Duration::from_millis(400));
}

fn digest(path: &Path) -> Result<Vec<u8>> {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    std::io::copy(&mut fs::File::open(path)?, &mut hash)?;
    Ok(hash.finalize().to_vec())
}

/// Un fichier que nos anciens installateurs, ou le programme lui-même, ont posé à côté de lui.
fn own_file(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    if matches!(n.as_str(), "license.txt" | "third_party_licenses.txt") { return true; }
    brand::OLD_EXES.iter().chain([&brand::EXE]).any(|e| {
        let stem = e.to_ascii_lowercase();
        let stem = stem.trim_end_matches(".exe");
        n.strip_prefix(stem).is_some_and(|rest| matches!(rest, ".exe" | ".old" | ".sauvegarde") || (rest.starts_with(".previous.") || rest.starts_with(".failed.")) && rest.ends_with(".exe") || rest.ends_with(".tmp"))
    })
}

/// Vide un dossier de programme de ce que nous y avons mis. Un fichier inconnu reste, et le dossier avec lui.
fn clear_folder(folder: &Path) {
    let files = |dir: &Path| fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file()).collect::<Vec<_>>();
    for f in files(folder) {
        if f.file_name().is_some_and(|n| own_file(&n.to_string_lossy())) {
            // Windows laisse déplacer un programme qui finit de se fermer, pas l'effacer.
            if fs::remove_file(&f).is_err() { let _ = fs::rename(&f, std::env::temp_dir().join(format!("{}-{}.old", f.file_stem().unwrap_or_default().to_string_lossy(), std::process::id()))); }
        }
    }
    let updates = folder.join("Updates");
    for f in files(&updates) { if f.extension().is_some_and(|e| e == "download") { let _ = fs::remove_file(f); } }
    // `remove_dir` refuse un dossier qui n'est pas vide.
    let _ = fs::remove_dir(updates);
    let _ = fs::remove_dir(folder);
}

/// Les programmes d'avant. Réglages, leçons, clés et modèles de voix sont dans un autre dossier, jamais touché.
fn remove_old_programs(target: &Path) {
    let Some(programs) = target.parent().and_then(Path::parent) else { return };
    for name in brand::OLD_FOLDERS { let folder = programs.join(name); if folder.is_dir() { clear_folder(&folder); } }
}

/// Icônes épinglées à la barre des tâches : elles ouvrent maintenant ce programme.
fn retarget_pinned(target: &Path) {
    let Some(pinned) = std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar")) else { return };
    for p in fs::read_dir(pinned).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "lnk")) {
        if link_target(&p).is_some_and(|t| t != target && opens_us(&t)) { let _ = link(target, &p); }
    }
}
fn opens_us(program: &Path) -> bool { program.file_name().is_some_and(|n| brand::is_own_process(&n.to_string_lossy())) }

pub fn setup(source: &Path, launch: bool) -> Result<()> {
    let target = installed_path()?;
    let menu = PathBuf::from(std::env::var_os("APPDATA").context("Missing AppData")?).join(r"Microsoft\Windows\Start Menu\Programs");
    let shortcut = menu.join(format!("{}.lnk", brand::NAME));
    let first = !target.is_file();
    close_running();
    copy_app(source, &target, &shortcut)?;
    anyhow::ensure!(digest(source)? == digest(&target)?, "The copied program differs from the installer. Try setup again.");
    // À partir d'ici la nouvelle version est en place : on remplace les traces de l'ancienne.
    remove_old_links(&menu);
    if let Some(desktop) = desktop() {
        let had = remove_old_links(&desktop);
        // Un raccourci retiré du Bureau par l'utilisateur ne revient pas à chaque mise à jour.
        if first || had { let _ = fs::copy(&shortcut, desktop.join(format!("{}.lnk", brand::NAME))); }
    }
    retarget_pinned(&target);
    if let Err(e) = crate::startup::replace_old() { tracing::warn!("Startup entry: {e:#}"); }
    remove_old_programs(&target);
    if let Err(e) = register(&target) { tracing::warn!("Add/Remove Programs entry: {e:#}"); }
    if launch { launch_app(&target)?; }
    Ok(())
}

const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

/// La ligne dans « Applications installées ».
fn register(target: &Path) -> Result<()> {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_DWORD, REG_SZ, RegDeleteTreeW, RegSetKeyValueW};
    for old in brand::OLD_ENTRIES { unsafe { let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(format!(r"{UNINSTALL}\{old}"))); } }
    let key = HSTRING::from(format!(r"{UNINSTALL}\{}", brand::NAME));
    let exe = target.display().to_string();
    let folder = target.parent().map(|p| p.display().to_string()).unwrap_or_default();
    for (name, value) in [("DisplayName", brand::NAME.to_owned()), ("DisplayVersion", brand::VERSION.into()), ("DisplayIcon", exe.clone()), ("InstallLocation", folder), ("UninstallString", format!("\"{exe}\" uninstall")), ("Publisher", brand::NAME.into())] {
        let wide: Vec<u16> = value.encode_utf16().chain([0]).collect();
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &key, &HSTRING::from(name), REG_SZ.0, Some(wide.as_ptr() as *const _), wide.len() as u32 * 2) }.ok()?;
    }
    for name in ["NoModify", "NoRepair"] { unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &key, &HSTRING::from(name), REG_DWORD.0, Some(&1u32 as *const _ as *const _), 4) }.ok()?; }
    Ok(())
}

/// Enlève le programme et ses raccourcis. Les réglages et les modèles restent, et on le dit.
pub fn uninstall(ask: bool) -> Result<()> {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RegDeleteTreeW};
    use windows::Win32::UI::WindowsAndMessaging::{IDYES, MB_ICONQUESTION, MB_YESNO, MessageBoxW};
    let data = buadive_core::AppConfig::config_path().parent().map(|p| p.display().to_string()).unwrap_or_default();
    let text = tr(&format!("Uninstall {}?\n\nYour settings and what it learned stay in:\n{data}", brand::NAME)).into_owned();
    if ask && unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(brand::NAME), MB_YESNO | MB_ICONQUESTION) } != IDYES { return Ok(()); }
    close_running();
    crate::startup::set_launch_at_startup(false)?;
    let menu = PathBuf::from(std::env::var_os("APPDATA").context("Missing AppData")?).join(r"Microsoft\Windows\Start Menu\Programs");
    for folder in std::iter::once(menu).chain(desktop()) {
        let _ = fs::remove_file(folder.join(format!("{}.lnk", brand::NAME)));
        remove_old_links(&folder);
    }
    unsafe { let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(format!(r"{UNINSTALL}\{}", brand::NAME))); }
    // Ce programme tourne encore : `clear_folder` le déplace.
    let target = installed_path()?;
    remove_old_programs(&target);
    if let Some(folder) = target.parent() { clear_folder(folder); }
    Ok(())
}

/// L'installateur, sous son nom actuel, un ancien nom, ou un nom changé par le navigateur
/// (« ... (1).exe », « ...-v16.exe »). Sinon il ouvrirait une deuxième copie depuis Téléchargements.
pub fn is_setup(path: &Path) -> bool {
    path.file_stem().and_then(|f| f.to_str()).is_some_and(|s| {
        let s = s.to_ascii_lowercase();
        brand::SETUP_NAMES.iter().any(|n| s.starts_with(n))
    })
}

#[test]
fn setup_is_known_under_every_name() {
    for name in [brand::SETUP, "BUA-Dive-Setup.exe", "bua-dive-setup (1).exe", "Eric-Setup.exe", "MaxDive-Setup-v15.exe"] { assert!(is_setup(Path::new(name)), "{name}"); }
    for name in [brand::EXE, "buadive.exe", "Setup.exe", "Discord-Setup.exe"] { assert!(!is_setup(Path::new(name)), "{name}"); }
}

pub fn report_error(error: &anyhow::Error) {
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
    unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(crate::lang::error(error)),
            &HSTRING::from(brand::NAME),
            MB_ICONERROR,
        );
    }
}

#[test]
fn install_and_replace_in_isolated_profile() -> Result<()> {
    let folder = std::env::temp_dir().join(format!("custom-dive-package-{}", std::process::id()));
    fs::create_dir(&folder)?;
    let source = folder.join(ASSET);
    let target = folder.join("app").join(brand::EXE);
    let link = folder.join("Start Menu").join("Sky.lnk");
    for data in [b"old", b"new"] {
        fs::write(&source, data)?;
        copy_app(&source, &target, &link)?;
        assert_eq!(fs::read(&target)?, data);
        assert!(link.metadata()?.len() > 0);
    }
    // Un raccourci « Sky » qui ouvre notre programme est à nous ; un autre « Sky » ne se touche pas.
    let menu = link.parent().unwrap();
    fs::copy(&link, menu.join("garde.lnk"))?;
    assert!(remove_old_links(menu) && !link.exists());
    fs::write(&link, b"autre chose")?;
    assert!(!remove_old_links(menu) && link.exists());
    // Un ancien dossier s'en va, sauf s'il contient autre chose que nos fichiers.
    let app = folder.join("Programs").join(brand::NAME).join(brand::EXE);
    for (name, exe) in [("BUA Dive", "buadive.exe"), ("Eric", "EricAssistant.exe")] {
        let old = folder.join("Programs").join(name);
        fs::create_dir_all(old.join("Updates"))?;
        for f in [exe, "THIRD_PARTY_LICENSES.txt", "buadive.sauvegarde", "Updates/12.download"] { fs::write(old.join(f), b"x")?; }
    }
    fs::write(folder.join(r"Programs\Eric\mes notes.txt"), b"a moi")?;
    remove_old_programs(&app);
    assert!(!folder.join(r"Programs\BUA Dive").exists());
    assert_eq!(fs::read_dir(folder.join(r"Programs\Eric"))?.count(), 1);
    fs::remove_dir_all(folder)?;
    Ok(())
}
