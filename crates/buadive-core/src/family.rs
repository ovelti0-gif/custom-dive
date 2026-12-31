//! Un programme lancé par Sky et tous ses enfants, fermés ensemble.
//! Sous Windows, fermer le groupe (ou perdre Sky, même sur un plantage) ferme tout le monde :
//! sans cela, tuer `claude.cmd` laisse son `node.exe` derrière lui.

/// Vide ailleurs que sous Windows, où `kill_on_drop` suffit.
pub struct Family {
    #[cfg(windows)]
    job: isize,
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateJobObjectW(attributes: *const core::ffi::c_void, name: *const u16) -> isize;
    fn SetInformationJobObject(job: isize, class: u32, info: *const core::ffi::c_void, size: u32) -> i32;
    fn AssignProcessToJobObject(job: isize, process: isize) -> i32;
    fn CloseHandle(handle: isize) -> i32;
}

/// JOBOBJECT_EXTENDED_LIMIT_INFORMATION : seul `limit_flags` sert.
#[cfg(windows)]
#[repr(C)]
#[derive(Default)]
struct Limits {
    process_time: i64,
    job_time: i64,
    limit_flags: u32,
    min_set: usize,
    max_set: usize,
    active: u32,
    affinity: usize,
    priority: u32,
    scheduling: u32,
    io: [u64; 6],
    memory: [usize; 4],
}

impl Family {
    #[cfg(windows)]
    pub fn new() -> Option<Self> {
        const EXTENDED: u32 = 9;
        const KILL_ON_CLOSE: u32 = 0x2000;
        let job = unsafe { CreateJobObjectW(core::ptr::null(), core::ptr::null()) };
        if job == 0 { return None; }
        let family = Self { job };
        let limits = Limits { limit_flags: KILL_ON_CLOSE, ..Default::default() };
        let ok = unsafe { SetInformationJobObject(job, EXTENDED, (&raw const limits).cast(), size_of::<Limits>() as u32) };
        (ok != 0).then_some(family)
    }
    #[cfg(not(windows))]
    pub fn new() -> Option<Self> { Some(Self {}) }

    /// À appeler juste après le lancement. `None` : Windows a refusé, il reste `kill_on_drop`.
    pub fn of(child: &tokio::process::Child) -> Option<Self> {
        let family = Self::new()?;
        #[cfg(windows)]
        {
            let process = child.raw_handle()? as isize;
            if unsafe { AssignProcessToJobObject(family.job, process) } == 0 {
                tracing::warn!("Child process could not join its job object");
                return None;
            }
        }
        #[cfg(not(windows))]
        let _ = child;
        Some(family)
    }
}

#[cfg(windows)]
impl Drop for Family {
    fn drop(&mut self) { unsafe { CloseHandle(self.job); } }
}

#[cfg(all(test, windows))]
#[test]
fn limits_match_the_windows_layout() { assert_eq!(size_of::<Limits>(), 144); }
#[cfg(windows)]
const _: () = assert!(size_of::<Limits>() == 144);
