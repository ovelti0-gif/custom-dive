//! Capture rapide par la carte graphique (Desktop Duplication) : chaque image du jeu, avec
//! l'heure exacte de son affichage, sans ralentir le jeu comme le fait GDI.
use anyhow::{Result, anyhow, bail};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::core::Interface;

pub struct FastCamera {
    dup: IDXGIOutputDuplication,
    ctx: ID3D11DeviceContext,
    staging: ID3D11Texture2D,
    size: (usize, usize),
    /// Coin de la zone copiée, dans l'écran.
    from: (u32, u32),
    out: (usize, usize),
}

// Utilisée par un seul fil à la fois ; déplacée une fois vers le fil de surveillance.
unsafe impl Send for FastCamera {}

impl FastCamera {
    /// `at` : coin de la fenêtre du jeu, pour choisir le bon écran. `out` : taille de l'image rendue.
    pub fn new(at: (i32, i32), out: (usize, usize)) -> Result<Self> { Self::open(at, None, out) }

    /// Seulement un petit rectangle (x, y, largeur, hauteur) : bien plus rapide que tout l'écran.
    pub fn patch(rect: (i32, i32, i32, i32), out: (usize, usize)) -> Result<Self> {
        Self::open((rect.0, rect.1), Some((rect.2, rect.3)), out)
    }

    fn open(at: (i32, i32), patch: Option<(i32, i32)>, out: (usize, usize)) -> Result<Self> {
        unsafe {
            let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
            for a in 0.. {
                let Ok(adapter) = factory.EnumAdapters1(a) else { break };
                for o in 0.. {
                    let Ok(output) = adapter.EnumOutputs(o) else { break };
                    let r = output.GetDesc()?.DesktopCoordinates;
                    if !(r.left..r.right).contains(&(at.0 + 1)) || !(r.top..r.bottom).contains(&(at.1 + 1)) { continue; }
                    let (mut device, mut ctx) = (None, None);
                    D3D11CreateDevice(&adapter, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                        None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut ctx))?;
                    let device: ID3D11Device = device.ok_or_else(|| anyhow!("no graphics device"))?;
                    let ctx: ID3D11DeviceContext = ctx.ok_or_else(|| anyhow!("no graphics context"))?;
                    let dup = output.cast::<IDXGIOutput1>()?.DuplicateOutput(&device)?;
                    let mode = dup.GetDesc().ModeDesc;
                    let from = if patch.is_some() { ((at.0 - r.left) as u32, (at.1 - r.top) as u32) } else { (0, 0) };
                    let (w, h) = patch.map_or((mode.Width, mode.Height), |p| (p.0.max(1) as u32, p.1.max(1) as u32));
                    if from.0 + w > mode.Width || from.1 + h > mode.Height { bail!("the watched area leaves the display"); }
                    let desc = D3D11_TEXTURE2D_DESC {
                        Width: w, Height: h, MipLevels: 1, ArraySize: 1,
                        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        SampleDesc: Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                        Usage: D3D11_USAGE_STAGING, BindFlags: 0,
                        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0,
                    };
                    let mut staging = None;
                    device.CreateTexture2D(&desc, None, Some(&mut staging))?;
                    let staging = staging.ok_or_else(|| anyhow!("no staging texture"))?;
                    return Ok(Self { dup, ctx, staging, size: (w as usize, h as usize), from, out });
                }
            }
        }
        bail!("no display at {at:?}")
    }

    /// Prochaine image et son âge en ms. `None` : l'écran n'a pas changé dans le délai.
    pub fn next(&mut self, timeout_ms: u32) -> Result<Option<(Vec<u8>, f64)>> {
        unsafe {
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut resource = None;
            match self.dup.AcquireNextFrame(timeout_ms, &mut info, &mut resource) {
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(None),
                other => other?,
            }
            let copied = (|| -> Result<bool> {
                // Seule la souris a bougé.
                if info.LastPresentTime == 0 { return Ok(false); }
                let texture: ID3D11Texture2D = resource.as_ref().ok_or_else(|| anyhow!("empty frame"))?.cast()?;
                let ((x, y), (w, h)) = (self.from, self.size);
                let part = D3D11_BOX { left: x, top: y, front: 0, right: x + w as u32, bottom: y + h as u32, back: 1 };
                self.ctx.CopySubresourceRegion(&self.staging, 0, 0, 0, 0, &texture, 0, Some(&part));
                Ok(true)
            })();
            let _ = self.dup.ReleaseFrame();
            if !copied? { return Ok(None); }
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx.Map(&self.staging, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
            let ((w, h), (ow, oh), pitch) = (self.size, self.out, map.RowPitch as usize);
            let src = std::slice::from_raw_parts(map.pData as *const u8, pitch * h);
            let mut bgra = vec![255u8; ow * oh * 4];
            for y in 0..oh {
                let row = &src[(y * 2 + 1) * h / (oh * 2) * pitch..];
                for x in 0..ow {
                    let i = (x * 2 + 1) * w / (ow * 2) * 4;
                    bgra[(y * ow + x) * 4..][..3].copy_from_slice(&row[i..i + 3]);
                }
            }
            self.ctx.Unmap(&self.staging, 0);
            let (mut now, mut freq) = (0i64, 1i64);
            QueryPerformanceCounter(&mut now)?;
            QueryPerformanceFrequency(&mut freq)?;
            let age = (now - info.LastPresentTime) as f64 * 1_000. / freq.max(1) as f64;
            Ok(Some((bgra, age.clamp(0., 250.))))
        }
    }
}

/// Ce fil passe avant tout le reste tant que la valeur existe.
pub struct Urgent;

impl Urgent {
    pub fn enter() -> Self {
        use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL};
        let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL) };
        Self
    }
}

impl Drop for Urgent {
    fn drop(&mut self) {
        use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_NORMAL};
        let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_NORMAL) };
    }
}
