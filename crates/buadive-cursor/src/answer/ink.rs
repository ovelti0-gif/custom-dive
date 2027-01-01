//! Lettres nettes : placées au quart de pixel, avec un cache qui disparaît avec le panneau.
use crate::typography::{face_for, inter, shape_visual, Face, Named};
use std::collections::HashMap;
use tiny_skia::Pixmap;

const FINE: usize = 4;

struct Glyph { w: i32, h: i32, left: i32, top: i32, cover: Vec<u8> }

#[derive(Default)]
pub struct Ink { /// Police du style. Un signe qu'elle n'a pas vient de celle de l'application.
    named: Option<&'static Named>, glyphs: HashMap<(char, bool, u16, u8), Glyph>, widths: HashMap<(char, bool), f32> }

pub type Rgb = (u8, u8, u8);

/// Bande visible, avec un bord qui s'efface en haut ou en bas quand le texte continue.
#[derive(Clone, Copy)]
pub struct Clip { pub top: i32, pub bottom: i32, pub fade_top: f32, pub fade_bottom: f32 }
impl Clip {
    pub fn all(h: i32) -> Self { Clip { top: 0, bottom: h, fade_top: 0., fade_bottom: 0. } }
    pub fn at(&self, y: i32) -> f32 {
        let edge = |d: i32, f: f32| if f <= 0. { 1. } else { ((d as f32 + 0.5) / f).clamp(0., 1.) };
        edge(y - self.top, self.fade_top) * edge(self.bottom - 1 - y, self.fade_bottom)
    }
}

/// Mélange une couleur dans un pixel, en couleurs déjà multipliées par leur transparence.
#[inline]
pub fn blend(data: &mut [u8], i: usize, rgb: Rgb, a: f32) {
    for (k, v) in [rgb.0, rgb.1, rgb.2, 255].into_iter().enumerate() { data[i + k] = (v as f32 * a + data[i + k] as f32 * (1. - a)).round() as u8; }
}

/// Distance au bord d'un rectangle arrondi, négative dedans.
#[inline]
pub fn edge(px: f32, py: f32, (x, y, w, h): (f32, f32, f32, f32), r: f32) -> f32 {
    let r = r.min(w / 2.).min(h / 2.);
    let (qx, qy) = ((px - x - w / 2.).abs() - w / 2. + r, (py - y - h / 2.).abs() - h / 2. + r);
    qx.max(0.).hypot(qy.max(0.)) + qx.max(qy).min(0.) - r
}

/// Rectangle arrondi plein.
pub fn slab(pix: &mut Pixmap, rect: (f32, f32, f32, f32), r: f32, rgb: Rgb, alpha: f32, clip: Clip) {
    let (w, h) = (pix.width() as i32, pix.height() as i32);
    let (x0, x1) = ((rect.0.floor() as i32).max(0), ((rect.0 + rect.2).ceil() as i32).min(w));
    let (y0, y1) = ((rect.1.floor() as i32).max(clip.top).max(0), ((rect.1 + rect.3).ceil() as i32).min(clip.bottom).min(h));
    let data = pix.data_mut();
    for y in y0..y1 {
        let row = alpha * clip.at(y);
        for x in x0..x1 {
            let a = (0.5 - edge(x as f32 + 0.5, y as f32 + 0.5, rect, r)).clamp(0., 1.) * row;
            if a > 0. { blend(data, ((y * w + x) * 4) as usize, rgb, a); }
        }
    }
}

/// Le fond du panneau : surface, filet et ombre douce, posés sur une image vide.
#[allow(clippy::too_many_arguments)]
pub fn plate(pix: &mut Pixmap, rect: (f32, f32, f32, f32), r: f32, fill: Rgb, border: (Rgb, f32), line: f32, shadow: (Rgb, f32), soft: f32, drop: f32) {
    let (w, h) = (pix.width() as i32, pix.height() as i32);
    let low = (rect.0, rect.1 + drop, rect.2, rect.3);
    let spread = soft * 2.6;
    let (x0, x1) = (((rect.0 - spread).floor() as i32).max(0), ((rect.0 + rect.2 + spread).ceil() as i32).min(w));
    let (y0, y1) = (((rect.1 - spread + drop.min(0.)).floor() as i32).max(0), ((rect.1 + rect.3 + spread + drop).ceil() as i32).min(h));
    let (solid_l, solid_r) = ((rect.0 + line + 1.).ceil() as i32, (rect.0 + rect.2 - line - 1.).floor() as i32);
    let (solid_t, solid_b) = ((rect.1 + r + 1.).ceil() as i32, (rect.1 + rect.3 - r - 1.).floor() as i32);
    let data = pix.data_mut();
    for y in y0..y1 {
        let middle = y >= solid_t && y < solid_b;
        let mut x = x0;
        while x < x1 {
            let i = ((y * w + x) * 4) as usize;
            if middle && x >= solid_l && x < solid_r {
                let end = ((y * w + solid_r) * 4) as usize;
                for p in data[i..end].chunks_exact_mut(4) { p.copy_from_slice(&[fill.0, fill.1, fill.2, 255]); }
                x = solid_r;
                continue;
            }
            let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
            let d = edge(cx, cy, rect, r);
            let body = (0.5 - d).clamp(0., 1.);
            if body < 1. && shadow.1 > 0. {
                // Approche d'un flou gaussien : assez pour une ombre.
                let t = edge(cx, cy, low, r) / soft;
                let a = shadow.1 / (1. + (1.7 * t).exp().powf(1.35));
                if a > 0.002 { blend(data, i, shadow.0, a * (1. - ((t - 1.6) / 1.).clamp(0., 1.))); }
            }
            if body > 0. {
                blend(data, i, fill, body);
                let ring = body * (0.5 + d + line).clamp(0., 1.);
                if ring > 0. { blend(data, i, border.0, ring * border.1); }
            }
            x += 1;
        }
    }
}

/// Le signe dans la police du style, si elle l'a.
fn own(named: Option<&'static Named>, c: char, bold: bool) -> Option<Face<'static>> { named?.face(c, bold) }

impl Ink {
    pub fn new(font: &str) -> Self { Self { named: crate::typography::named(font), ..Self::default() } }
    /// Espace entre deux mots, pour une taille de 1. Une police du style garde la sienne.
    pub fn space(&mut self) -> f32 { if self.named.is_some() { self.advance(' ', false).clamp(0.2, 0.65) } else { 0.27 } }
    /// Un mot surligné se dessine gras : avec une autre police, sa largeur en dépend trop pour l'oublier.
    pub fn heavy(&self, bold: bool, marked: bool) -> bool { bold || marked && self.named.is_some() }

    /// Largeur d'une lettre pour une taille de 1.
    fn advance(&mut self, c: char, bold: bool) -> f32 {
        let named = self.named;
        *self.widths.entry((c, bold)).or_insert_with(|| if let Some(f) = own(named, c, bold) { f.advance(c, 100.) / 100. } else { inter(bold).map_or(0.55, |f| face_for(f, c).0.advance(c, 100.) / 100. - if bold { 0.022 } else { 0.011 }) })
    }

    pub fn width(&mut self, text: &str, px: f32, bold: bool) -> f32 { shape_visual(text).chars().map(|c| self.advance(c, bold)).sum::<f32>() * px }

    /// `y` est la ligne de base. Rien n'est dessiné hors de `clip`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, pix: &mut Pixmap, text: &str, px: f32, bold: bool, x: f32, y: f32, rgb: Rgb, alpha: f32, clip: Clip) {
        let (w, h) = (pix.width() as i32, pix.height() as i32);
        let (top, bottom) = (clip.top.max(0), clip.bottom.min(h));
        let base = y.round() as i32;
        let mut pen = x;
        for c in shape_visual(text).chars().collect::<Vec<_>>() {
            let whole = pen.floor();
            let phase = (((pen - whole) * FINE as f32) as usize).min(FINE - 1);
            let advance = self.advance(c, bold) * px;
            let glyph = self.glyphs.entry((c, bold, (px * 8.) as u16, phase as u8)).or_insert_with(|| rasterize(own(self.named, c, bold), c, px, bold, phase));
            let data = pix.data_mut();
            for row in 0..glyph.h {
                let dy = base + glyph.top + row;
                if dy < top || dy >= bottom { continue; }
                let alpha = alpha * clip.at(dy);
                for col in 0..glyph.w {
                    let dx = whole as i32 + glyph.left + col;
                    if dx < 0 || dx >= w { continue; }
                    let cover = glyph.cover[(row * glyph.w + col) as usize];
                    if cover == 0 { continue; }
                    let a = cover as f32 / 255. * alpha;
                    let i = ((dy * w + dx) * 4) as usize;
                    blend(data, i, rgb, a);
                }
            }
            pen += advance;
        }
    }
}

/// Dessine quatre fois plus grand, puis réduit en décalant du quart de pixel voulu.
fn rasterize(own: Option<Face>, c: char, px: f32, bold: bool, phase: usize) -> Glyph {
    let empty = Glyph { w: 0, h: 0, left: 0, top: 0, cover: Vec::new() };
    let Some(font) = inter(bold) else { return empty };
    let n = FINE as i32;
    let (m, big) = own.unwrap_or_else(|| face_for(font, c).0).rasterize(c, px * FINE as f32);
    if m.width == 0 || m.height == 0 { return empty; }
    let (x0, y0) = (m.xmin + phase as i32, -(m.height as i32) - m.ymin);
    let (left, top) = (x0.div_euclid(n), y0.div_euclid(n));
    let (w, h) = ((x0 + m.width as i32 + n - 1).div_euclid(n) - left, (y0 + m.height as i32 + n - 1).div_euclid(n) - top);
    let mut sum = vec![0u32; (w * h) as usize];
    for row in 0..m.height as i32 {
        for col in 0..m.width as i32 {
            let (gx, gy) = ((x0 + col).div_euclid(n) - left, (y0 + row).div_euclid(n) - top);
            sum[(gy * w + gx) as usize] += big[(row * m.width as i32 + col) as usize] as u32;
        }
    }
    // Un peu plus de corps : sans cela, un texte foncé sur fond clair paraît maigre.
    let cover = sum.into_iter().map(|s| ((s as f32 / (255 * n * n) as f32).powf(0.86) * 255.).round() as u8).collect();
    Glyph { w, h, left, top, cover }
}
