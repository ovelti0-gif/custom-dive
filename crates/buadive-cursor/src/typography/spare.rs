//! Polices du système pour les signes qu'Inter n'a pas (coréen, arabe, symboles).
//! `fontdue` déplie tous les signes d'une police dès l'ouverture : un seul emoji coûtait des centaines de Mo et une seconde.
//! Ici le fichier reste sur le disque, et seul le signe demandé est dessiné.
use fontdue::{Font, Metrics};
use std::path::Path;
use tiny_skia::{FillRule, Mask, PathBuilder, Transform};
use ttf_parser::{Face as Table, OutlineBuilder};

pub struct Spare { table: Table<'static>, em: f32 }

impl Spare {
    /// `wanted` : signes que la police doit avoir.
    pub fn open(path: &Path, index: u32, wanted: &[char]) -> Option<Self> {
        let file = std::fs::File::open(path).ok()?;
        // SAFETY: police du système, en lecture seule, que personne ne tronque pendant qu'elle est ouverte.
        let map = unsafe { memmap2::Mmap::map(&file) }.ok()?;
        // Contrôlée avant d'être gardée : une police refusée ne reste pas ouverte.
        {
            let table = Table::parse(&map, index).ok()?;
            if wanted.iter().any(|&c| table.glyph_index(c).is_none()) { return None; }
        }
        // Une seule par écriture et pour toute la vie du programme.
        let bytes: &'static [u8] = Box::leak(Box::new(map));
        Self::of(bytes, index)
    }

    pub fn of(bytes: &'static [u8], index: u32) -> Option<Self> {
        let table = Table::parse(bytes, index).ok()?;
        let em = table.units_per_em() as f32;
        Some(Self { table, em })
    }

    pub fn has(&self, c: char) -> bool { self.table.glyph_index(c).is_some_and(|g| g.0 != 0) }

    fn advance(&self, c: char, px: f32) -> f32 {
        self.table.glyph_index(c).and_then(|g| self.table.glyph_hor_advance(g)).map_or(0., |a| a as f32 * px / self.em)
    }

    fn rasterize(&self, c: char, px: f32) -> (Metrics, Vec<u8>) {
        let mut metrics = Metrics { advance_width: self.advance(c, px), ..Metrics::default() };
        let mut pen = Pen(PathBuilder::new());
        let found = self.table.glyph_index(c).and_then(|g| self.table.outline_glyph(g, &mut pen));
        let Some(path) = found.and_then(|_| pen.0.finish()) else { return (metrics, Vec::new()) };
        let scale = px / self.em;
        let b = path.bounds();
        let (left, right) = ((b.left() * scale).floor(), (b.right() * scale).ceil());
        // Le chemin garde l'axe vers le haut de la police : `top` est ici le bas du signe.
        let (low, high) = ((b.top() * scale).floor(), (b.bottom() * scale).ceil());
        let (w, h) = ((right - left) as u32, (high - low) as u32);
        let Some(mut mask) = Mask::new(w, h) else { return (metrics, Vec::new()) };
        mask.fill_path(&path, FillRule::Winding, true, Transform::from_row(scale, 0., 0., -scale, -left, high));
        (metrics.xmin, metrics.ymin, metrics.width, metrics.height) = (left as i32, low as i32, w as usize, h as usize);
        (metrics, mask.data().to_vec())
    }
}

/// Une police installée, choisie par un style : normale et grasse.
pub struct Named { faces: [Option<Spare>; 2] }
impl Named {
    pub fn face(&'static self, c: char, bold: bool) -> Option<Face<'static>> {
        let [plain, heavy] = &self.faces;
        let (first, second) = if bold { (heavy, plain) } else { (plain, heavy) };
        first.as_ref().or(second.as_ref()).filter(|s| s.has(c)).map(Face::Spare)
    }
}
fn font_dirs() -> Vec<std::path::PathBuf> {
    let var = |k: &str, tail: &str| std::env::var_os(k).map(|d| std::path::PathBuf::from(d).join(tail));
    #[cfg(windows)]
    let all = vec![var("WINDIR", "Fonts"), var("LOCALAPPDATA", r"Microsoft\Windows\Fonts")];
    #[cfg(target_os = "macos")]
    let all = vec![Some("/System/Library/Fonts".into()), Some("/Library/Fonts".into()), var("HOME", "Library/Fonts")];
    #[cfg(not(any(windows, target_os = "macos")))]
    let all = vec![Some("/usr/share/fonts".into()), Some("/usr/local/share/fonts".into()), var("HOME", ".fonts")];
    all.into_iter().flatten().collect()
}
/// Cherche une fois par nom : lire toutes les polices prend quelques dizaines de millisecondes.
pub fn named(family: &str) -> Option<&'static Named> {
    static SEEN: parking_lot::Mutex<Vec<(String, Option<&'static Named>)>> = parking_lot::Mutex::new(Vec::new());
    let want = family.trim().to_lowercase();
    if want.is_empty() { return None; }
    let mut seen = SEEN.lock();
    if let Some((_, f)) = seen.iter().find(|(n, _)| *n == want) { return *f; }
    let mut faces = [None, None];
    let mut dirs = font_dirs();
    let mut left = 4_000;
    while let Some(dir) = dirs.pop() {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = e.path();
            if path.is_dir() { dirs.push(path); continue; }
            left -= 1;
            if left == 0 || faces.iter().all(Option::is_some) { break; }
            if !path.extension().and_then(|x| x.to_str()).is_some_and(|x| matches!(x.to_lowercase().as_str(), "ttf" | "otf" | "ttc")) { continue; }
            let Ok(file) = std::fs::File::open(&path) else { continue };
            // SAFETY: lue et refermée aussitôt.
            let Ok(map) = (unsafe { memmap2::Mmap::map(&file) }) else { continue };
            for index in 0..ttf_parser::fonts_in_collection(&map).unwrap_or(1).min(16) {
                let Ok(t) = Table::parse(&map, index) else { continue };
                if t.is_italic() || !t.names().into_iter().any(|n| matches!(n.name_id, 1 | 16) && n.to_string().is_some_and(|n| n.to_lowercase() == want)) { continue; }
                let slot = &mut faces[usize::from(t.is_bold())];
                if slot.is_none() { *slot = Spare::open(&path, index, &['a', 'é', '0', '.']); }
            }
        }
    }
    // Une police de symboles ou introuvable : celle de l'application reste.
    let found = faces.iter().any(Option::is_some).then(|| &*Box::leak(Box::new(Named { faces })));
    seen.push((want, found));
    found
}

/// Les lettres de tous les jours : européennes, ponctuation, flèches et coches de l'interface.
fn everyday(c: u32) -> bool { matches!(c, 0x20..=0x17F | 0x2010..=0x2044 | 0x20AC | 0x2122 | 0x2190..=0x2193 | 0x2212 | 0x2713) }

/// La même police, avec un index réduit aux lettres courantes : `fontdue` ne déplie que celles-là.
/// Les dessins ne changent pas ; les autres signes passent par `Spare`.
pub fn everyday_only(bytes: &[u8]) -> Option<Vec<u8>> {
    let table = Table::parse(bytes, 0).ok()?;
    let glyphs: Vec<(u32, u32)> = (0x20..0x2800).filter(|&c| everyday(c))
        .filter_map(|c| Some((c, table.glyph_index(char::from_u32(c)?)?.0 as u32))).collect();
    let count = u16::from_be_bytes(bytes.get(4..6)?.try_into().ok()?) as usize;
    let record = (0..count).map(|i| 12 + i * 16).find(|&at| bytes.get(at..at + 4) == Some(b"cmap"))?;
    let mut out = bytes.to_vec();
    out.resize(out.len().next_multiple_of(4), 0);
    let start = out.len();
    // Un seul index, format 12 : une ligne par signe.
    for half in [0u16, 1, 3, 10] { out.extend(half.to_be_bytes()); }
    out.extend(12u32.to_be_bytes());
    for half in [12u16, 0] { out.extend(half.to_be_bytes()); }
    for word in [16 + 12 * glyphs.len() as u32, 0, glyphs.len() as u32] { out.extend(word.to_be_bytes()); }
    for (c, g) in glyphs { for word in [c, c, g] { out.extend(word.to_be_bytes()); } }
    let len = (out.len() - start) as u32;
    out[record + 8..record + 12].copy_from_slice(&(start as u32).to_be_bytes());
    out[record + 12..record + 16].copy_from_slice(&len.to_be_bytes());
    Some(out)
}

struct Pen(PathBuilder);
impl OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) { self.0.move_to(x, y) }
    fn line_to(&mut self, x: f32, y: f32) { self.0.line_to(x, y) }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) { self.0.quad_to(a, b, x, y) }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) { self.0.cubic_to(a, b, c, d, x, y) }
    fn close(&mut self) { self.0.close() }
}

/// La police qui dessine un signe : celle de l'interface, ou celle du système.
#[derive(Clone, Copy)]
pub enum Face<'a> { Own(&'a Font), Spare(&'static Spare) }

impl Face<'_> {
    pub fn advance(&self, c: char, px: f32) -> f32 {
        match self { Self::Own(f) => f.metrics(c, px).advance_width, Self::Spare(s) => s.advance(c, px) }
    }
    pub fn rasterize(&self, c: char, px: f32) -> (Metrics, Vec<u8>) {
        match self { Self::Own(f) => f.rasterize(c, px), Self::Spare(s) => s.rasterize(c, px) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_installed_font_is_found_by_its_name_and_a_wrong_one_is_not() {
        assert!(named("").is_none() && named("Police Qui N'existe Pas").is_none() && named("../../etc/passwd").is_none());
        #[cfg(target_os = "linux")]
        if Path::new("/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf").exists() {
            let f = named("DejaVu Sans Mono").unwrap();
            let (a, b) = (f.face('i', false).unwrap().advance('i', 20.), f.face('W', true).unwrap().advance('W', 20.));
            assert!((a - b).abs() < 0.01, "chasse fixe");
        }
    }

    /// Les lettres courantes sortent au pixel près comme avec la police entière, et les autres signes restent dessinés.
    #[test]
    fn everyday_letters_are_unchanged() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/Inter-SemiBold.ttf");
        let full = Font::from_bytes(std::fs::read(path).unwrap(), fontdue::FontSettings::default()).unwrap();
        let small = super::super::inter(true).unwrap();
        assert!(small.glyph_count() == full.glyph_count() && small.chars().len() * 4 < full.chars().len());
        for c in (0x20..0x2800).filter(|&c| everyday(c)).filter_map(char::from_u32) {
            if full.lookup_glyph_index(c) == 0 { continue; }
            assert!(small.rasterize(c, 15.) == full.rasterize(c, 15.), "{c}");
        }
        for c in ['Ж', 'ω', 'ế'] {
            let (face, foreign) = super::super::face_for(small, c);
            assert!(matches!(face, Face::Spare(_)) && !foreign, "{c}");
            assert!((face.advance(c, 20.) - full.metrics(c, 20.).advance_width).abs() < 0.01);
        }
    }

    /// Même place, même avance et presque les mêmes pixels que l'ancien dessin.
    #[test]
    fn draws_like_the_other_rasterizer() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts/Inter-Regular.ttf");
        let spare = Spare::open(&path, 0, &['é', 'g']).unwrap();
        let font = &Font::from_bytes(std::fs::read(&path).unwrap(), fontdue::FontSettings::default()).unwrap();
        for c in ['é', 'g', 'Q', '1', ',', '→'] {
            for px in [11., 14.5, 40.] {
                let ((a, x), (b, y)) = (spare.rasterize(c, px), font.rasterize(c, px));
                assert!((a.advance_width - b.advance_width).abs() < 0.01, "{c} {px}");
                assert!((a.xmin - b.xmin).abs() <= 1 && (a.ymin - b.ymin).abs() <= 1, "{c} {px}: {a:?} {b:?}");
                let ink = |v: &[u8]| v.iter().map(|&p| p as f32 / 255.).sum::<f32>();
                assert!((ink(&x) - ink(&y)).abs() <= 0.06 * ink(&y) + 0.5, "{c} {px}: {} {}", ink(&x), ink(&y));
            }
        }
        assert!(!spare.has('한') && Spare::open(&path, 0, &['한']).is_none());
    }
}
