//! Les trois fonds : nuage doux autour des lettres, plaque de verre noir, bandes de sous-titre.
use super::ink::{blend, edge, Clip};
use tiny_skia::Pixmap;

/// Une bande noire par ligne, juste à la taille des mots. Deux lignes voisines se touchent et ne font qu'une forme.
/// `words` : haut, bas et droite de chaque mot, dans l'ordre.
pub(super) fn strips(pix: &mut Pixmap, left: f32, words: impl Iterator<Item = (f32, f32, f32)>, gap: f32, k: f32, clip: Clip) {
    let mut bands: Vec<(f32, f32, f32, f32)> = Vec::new();
    for (top, bottom, right) in words {
        match bands.last_mut() { Some(b) if (b.1 - top).abs() < 1. => b.2 = b.2.max(right), _ => bands.push((left, top, right, bottom)) }
    }
    for i in 1..bands.len() { let next = bands[i].1; if next - bands[i - 1].3 < gap { bands[i - 1].3 = bands[i - 1].3.max(next + 1.); } }
    let (w, h) = (pix.width() as i32, pix.height() as i32);
    let (r, soft) = (9. * k, 12. * k);
    let data = pix.data_mut();
    for y in clip.top.max(0)..clip.bottom.min(h) {
        let cy = y as f32 + 0.5;
        let near: Vec<_> = bands.iter().filter(|b| cy > b.1 - soft && cy < b.3 + soft).collect();
        if near.is_empty() { continue; }
        // Rien à droite de la bande la plus longue.
        let last = ((near.iter().map(|b| b.2).fold(0., f32::max) + soft).ceil() as i32).min(w);
        for x in 0..last {
            let d = near.iter().map(|b| edge(x as f32 + 0.5, cy, (b.0, b.1, b.2 - b.0, b.3 - b.1), r)).fold(f32::MAX, f32::min);
            let i = ((y * w + x) * 4) as usize;
            let inside = (0.5 - d).clamp(0., 1.);
            if inside < 1. && d < soft { blend(data, i, (0, 0, 0), 0.2 * (1. - d.max(0.) / soft).powi(2) * clip.at(y)); }
            if inside > 0. { blend(data, i, (9, 9, 11), inside * 0.95 * clip.at(y)); }
        }
    }
}

/// La plaque : noire comme l'encoche, presque opaque (aucune lettre ne se devine derrière), un filet de lumière en haut, une ombre large et légère.
pub(super) fn glass(pix: &mut Pixmap, rect: (f32, f32, f32, f32), k: f32) {
    let (w, h) = (pix.width() as i32, pix.height() as i32);
    let r = (20. * k).min(rect.3 / 2.);
    let low = (rect.0, rect.1 + 7. * k, rect.2, rect.3);
    let soft = 21. * k;
    let data = pix.data_mut();
    for y in 0..h {
        let down = ((y as f32 - rect.1) / rect.3).clamp(0., 1.);
        let v = (17. - 8. * down) as u8;
        for x in 0..w {
            let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
            let d = edge(cx, cy, rect, r);
            let i = ((y * w + x) * 4) as usize;
            let body = (0.5 - d).clamp(0., 1.);
            if body < 1. {
                let t = (edge(cx, cy, low, r) / soft).max(0.);
                if t < 1. { blend(data, i, (0, 0, 0), 0.34 * (1. - t) * (1. - t) * (1. - body)); }
            }
            if body > 0. {
                blend(data, i, (v, v, v + 2), body * 0.985);
                let ring = body * (0.5 + d + k).clamp(0., 1.);
                if ring > 0. { blend(data, i, (255, 255, 255), ring * (0.2 - 0.13 * down)); }
            }
        }
    }
}

/// Le texte seul, posé sur un nuage très doux de la couleur opposée : lisible partout, sans bord visible.
/// `lines` : sur un fond chargé, le nuage couvre toute la hauteur des mots (gauche, haut, droite, bas, présence) et efface ce qu'il y a dessous.
pub(super) fn halo(words: &Pixmap, k: f32, light: bool, busy: bool, lines: &[(f32, f32, f32, f32, f32)]) -> Option<Pixmap> {
    let (w, h) = (words.width() as usize, words.height() as usize);
    let mut mask: Vec<f32> = words.data().chunks_exact(4).map(|p| p[3] as f32 / 255.).collect();
    let tight = blur(&mask, w, h, (1.6 * k).round().max(1.) as usize);
    if busy {
        for l in lines {
            for y in (l.1.max(0.) as usize)..(l.3.max(0.) as usize).min(h) {
                for m in &mut mask[y * w + (l.0.max(0.) as usize).min(w)..y * w + (l.2.max(0.) as usize).min(w)] { *m = m.max(l.4); }
            }
        }
    }
    let wide = blur(&mask, w, h, (if busy { 4. } else { 6. } * k) as usize);
    let (far, near, most) = match (light, busy) { (false, false) => (1.5, 0.5, 0.5), (false, true) => (2., 0.6, 0.8), (true, false) => (1.6, 0.8, 0.7), (true, true) => (4.2, 0.6, 0.97) };
    let v = if light { 255. } else { 0. };
    let mut out = Pixmap::new(w as u32, h as u32)?;
    for (i, (o, s)) in out.data_mut().chunks_exact_mut(4).zip(words.data().chunks_exact(4)).enumerate() {
        // Le nuage s'arrête en douceur, jamais d'un coup.
        let a = most * (1. - (-(wide[i] * far + tight[i] * near) / most).exp());
        let rest = 1. - s[3] as f32 / 255.;
        for c in 0..3 { o[c] = (s[c] as f32 + v * a * rest).round().min(255.) as u8; }
        o[3] = (s[3] as f32 + 255. * a * rest).round().min(255.) as u8;
    }
    Some(out)
}

/// Trois moyennes glissantes de suite : presque un flou gaussien, au même prix quel que soit le rayon.
fn blur(src: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let mut a = src.to_vec();
    let mut b = vec![0f32; a.len()];
    let n = 1. / (2 * r + 1) as f32;
    for _ in 0..3 {
        for y in 0..h {
            let row = &a[y * w..(y + 1) * w];
            let mut sum: f32 = row.iter().take(r).sum();
            for x in 0..w { if x + r < w { sum += row[x + r]; } b[y * w + x] = sum * n; if x >= r { sum -= row[x - r]; } }
        }
        let mut sum = vec![0f32; w];
        for y in 0..r.min(h) { for x in 0..w { sum[x] += b[y * w + x]; } }
        for y in 0..h {
            if y + r < h { for x in 0..w { sum[x] += b[(y + r) * w + x]; } }
            for x in 0..w { a[y * w + x] = sum[x] * n; }
            if y >= r { for x in 0..w { sum[x] -= b[(y - r) * w + x]; } }
        }
    }
    a
}
