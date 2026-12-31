//! Où sont les lignes de texte dans une zone de l'écran : le surligneur passe sur les mots, pas à côté.
use super::Area;

const TOO_MANY: usize = 14;

/// Le fond est-il sombre ? L'encre doit alors être plus légère.
pub fn dark(bgra: &[u8]) -> bool {
    let n = (bgra.len() / 4).max(1) as u64;
    bgra.chunks_exact(4).map(|p| (p[2] as u64 * 77 + p[1] as u64 * 150 + p[0] as u64 * 29) >> 8).sum::<u64>() / n < 100
}

/// Où est l'encre du texte, de 0 à 255 : le jaune passe derrière les lettres, comme un vrai surligneur.
#[derive(Debug)]
pub struct Letters { pub x: i32, pub y: i32, pub w: i32, pub h: i32, cover: Vec<u8> }
impl Letters {
    pub fn read(bgra: &[u8], (x, y, w, h): Area) -> Option<Self> {
        if w < 8 || h < 6 || bgra.len() < (w * h * 4) as usize { return None; }
        let luma: Vec<i32> = bgra.chunks_exact(4).map(|p| (p[2] as i32 * 77 + p[1] as i32 * 150 + p[0] as i32 * 29) >> 8).collect();
        let mut seen = [0u32; 256];
        for l in &luma { seen[*l as usize] += 1; }
        let page = (0..256).max_by_key(|&i| seen[i]).unwrap_or(255) as i32;
        let mut far = [0u32; 256];
        for l in &luma { far[(l - page).unsigned_abs() as usize] += 1; }
        // L'encre la plus nette : au-delà des derniers pour cent.
        let (mut top, mut left) = (255usize, luma.len() as u32 / 100);
        while top > 0 && far[top] <= left { left -= far[top]; top -= 1; }
        if top < 40 { return None; }
        let cover = luma.iter().map(|l| (((l - page).abs() - 6).max(0) as f32 / (top as f32 * 0.62) * 255.).min(255.) as u8).collect();
        Some(Self { x, y, w, h, cover })
    }
    #[inline]
    pub fn at(&self, x: i32, y: i32) -> u8 {
        let (x, y) = (x - self.x, y - self.y);
        if x < 0 || y < 0 || x >= self.w || y >= self.h { 0 } else { self.cover[(y * self.w + x) as usize] }
    }
    pub fn moved(&self, dx: i32, dy: i32) -> Self { Self { x: self.x + dx, y: self.y + dy, w: self.w, h: self.h, cover: self.cover.clone() } }
}

/// `bgra` : les pixels de la zone. Rend une bande par ligne, dans le repère de la zone. Vide : rien de sûr.
pub fn find(bgra: &[u8], w: usize, h: usize, k: f32) -> Vec<Area> {
    if w < 8 || h < 6 || bgra.len() < w * h * 4 { return Vec::new(); }
    let luma: Vec<u8> = bgra.chunks_exact(4).take(w * h).map(|p| ((p[2] as u32 * 77 + p[1] as u32 * 150 + p[0] as u32 * 29) >> 8) as u8).collect();
    let mut seen = [0u32; 32];
    for l in &luma { seen[(l >> 3) as usize] += 1; }
    let page = seen.iter().enumerate().max_by_key(|(_, n)| **n).map_or(255, |(i, _)| i as i32 * 8 + 4);
    let ink = |x: usize, y: usize| (luma[y * w + x] as i32 - page).abs() > 44;
    let dense = luma.iter().filter(|l| (**l as i32 - page).abs() > 44).count();
    // Une photo ou un bouton plein : ce n'est pas du texte.
    if dense * 100 > w * h * 45 { return Vec::new(); }
    let (gap, least) = ((2. * k).round() as usize, (5. * k).round() as usize);
    let mut bands: Vec<(usize, usize)> = Vec::new();
    for y in 0..h {
        if !(0..w).any(|x| ink(x, y)) { continue; }
        match bands.last_mut() {
            Some(b) if y - b.1 <= gap => b.1 = y,
            _ => bands.push((y, y)),
        }
    }
    // Un accent ou un point isolé rejoint la ligne juste en dessous.
    let mut i = 0;
    while i + 1 < bands.len() {
        if bands[i].1 - bands[i].0 + 1 < least && bands[i + 1].0 - bands[i].1 <= least { bands[i + 1].0 = bands[i].0; bands.remove(i); } else { i += 1; }
    }
    bands.retain(|b| b.1 - b.0 + 1 >= least);
    if bands.is_empty() || bands.len() > TOO_MANY { return Vec::new(); }
    let (side, over) = ((3. * k).round() as i32, (3. * k).round() as i32);
    bands.iter().filter_map(|&(a, b)| {
        let used = |x: &usize| (a..=b).any(|y| ink(*x, y));
        let (l, r) = ((0..w).find(used)?, (0..w).rev().find(used)?);
        Some((l as i32 - side, a as i32 - over, (r - l) as i32 + 1 + side * 2, (b - a) as i32 + 1 + over * 2))
    }).collect()
}

/// Sans les pixels : une bande par hauteur de ligne habituelle.
pub fn guess(x: i32, y: i32, w: i32, h: i32, k: f32) -> Vec<Area> {
    let h = h.max(8);
    let n = if (h as f32) < 52. * k { 1 } else { (h as f32 / (28. * k)).round().clamp(1., TOO_MANY as f32) as i32 };
    (0..n).map(|i| (x, y + h * i / n + if n > 1 { 2 } else { 0 }, w.max(8), h / n - if n > 1 { 4 } else { 0 })).collect()
}

#[test]
fn each_line_of_text_gets_its_own_band() {
    let (w, h) = (200usize, 70usize);
    let mut page = vec![255u8; w * h * 4];
    let mut put = |x0: usize, x1: usize, y0: usize, y1: usize| for y in y0..y1 { for x in x0..x1 { if x % 5 != 0 { let i = (y * w + x) * 4; page[i..i + 3].fill(20); } } };
    // Deux lignes, dont une majuscule accentuée ; la seconde est plus courte.
    put(11, 14, 6, 8); put(11, 180, 11, 22); put(11, 90, 41, 52);
    let got = find(&page, w, h, 1.);
    assert_eq!(got, vec![(8, 3, 175, 22), (8, 38, 85, 17)]);
    // Fond sombre : même résultat.
    for v in page.iter_mut() { *v = 255 - *v; }
    assert_eq!(find(&page, w, h, 1.), got);
    assert!(dark(&page));
    // Une image pleine n'est pas du texte.
    let photo: Vec<u8> = (0..w * h * 4).map(|i| (i * 37 % 251) as u8).collect();
    assert!(find(&photo, w, h, 1.).is_empty());
    assert!(find(&vec![255; w * h * 4], w, h, 1.).is_empty());
}

#[test]
fn without_pixels_a_paragraph_is_still_cut_in_lines() {
    assert_eq!(guess(10, 20, 300, 30, 1.), vec![(10, 20, 300, 30)]);
    let many = guess(10, 20, 300, 112, 1.);
    assert_eq!(many.len(), 4);
    assert!(many.windows(2).all(|p| p[0].1 + p[0].3 < p[1].1));
}
