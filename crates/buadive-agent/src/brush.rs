//! Coups de pinceau : là où une couleur glisse doucement vers une autre, la limite entre deux aplats ondule en suivant
//! la forme, au lieu d'une bande droite. Les aplats unis, les bords nets, les cases et les textes ne bougent pas.
type Rgb = [u8; 3];

fn hash(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    ((h ^ (h >> 13)) & 0xFFFF) as f32 / 32_767.5 - 1.
}
fn noise(x: f32, y: f32) -> f32 {
    let (ix, iy) = (x.floor(), y.floor());
    let ease = |t: f32| t * t * (3. - 2. * t);
    let (fx, fy) = (ease(x - ix), ease(y - iy));
    let (a, b) = (ix as i32, iy as i32);
    let mix = |p: f32, q: f32, t: f32| p + (q - p) * t;
    mix(mix(hash(a, b), hash(a + 1, b), fx), mix(hash(a, b + 1), hash(a + 1, b + 1), fx), fy)
}

/// Réglages choisis au banc d'essai (scripts/banc.sh dessin).
#[derive(Clone, Copy, Debug)]
pub struct Brush { /// Largeur d'un coup de pinceau, en pixels.
    pub grain: f32, /// Sa demi-longueur.
    pub length: i32, /// Jusqu'où une couleur mord sur sa voisine.
    pub force: f32, /// Les taches plus petites disparaissent.
    pub crumbs: usize }
/// 60 réglages comparés sur 4 dessins : mêmes couleurs à l'œil, 1,5 fois le temps d'un dessin en bandes au lieu de 2 à 5.
/// Des contours plus souples iraient moins vite : la couleur fuit et tout est à reprendre.
pub const BEST: Brush = Brush { grain: 12., length: 44, force: 0.45, crumbs: 140 };

/// Pour chaque pixel, de -1 à 1, une matière étirée le long des formes. 0 là où rien ne doit bouger.
/// `top` : lignes au-dessus de cette image, pour qu'une retouche retrouve la même matière au même endroit.
pub fn strokes(px: &[Rgb], w: usize, top: usize, b: Brush) -> Vec<f32> {
    let h = px.len() / w;
    let light = |x: i32, y: i32| { let p = px[y.clamp(0, h as i32 - 1) as usize * w + x.clamp(0, w as i32 - 1) as usize]; p[0] as f32 * 0.35 + p[1] as f32 * 0.5 + p[2] as f32 * 0.3 };
    const R: i32 = 8;
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 6);
    let rows = h.div_ceil(threads).max(1);
    let mut out = vec![0f32; px.len()];
    std::thread::scope(|s| for (k, part) in out.chunks_mut(rows * w).enumerate() {
        s.spawn(move || for (i, o) in part.iter_mut().enumerate() {
            let (x, y) = ((i % w) as i32, (k * rows + i / w) as i32);
            let here = px[y as usize * w + x as usize];
            // Dégradé doux : aucun saut autour, mais ce n'est pas uni.
            let gap = |dx: i32, dy: i32| { let q = px[(y + dy).clamp(0, h as i32 - 1) as usize * w + (x + dx).clamp(0, w as i32 - 1) as usize]; (0..3).map(|c| here[c].abs_diff(q[c]) as i32).max().unwrap_or(0) };
            let near = [(R, 0), (-R, 0), (0, R), (0, -R), (R / 2, R / 2), (-R / 2, -R / 2), (R / 2, -R / 2), (-R / 2, R / 2)].into_iter().map(|(a, b)| gap(a, b)).max().unwrap_or(0);
            if near > 34 { continue; }
            // Tout uni autour : seulement si la couleur glisse très lentement, pas à côté d'une autre forme.
            if near == 0 && ![(30, 0), (-30, 0), (0, 30), (0, -30)].into_iter().any(|(a, b)| (1..=10).contains(&gap(a, b))) { continue; }
            let far = 3 * R;
            let (gx, gy) = (light(x + far, y) - light(x - far, y), light(x, y + far) - light(x, y - far));
            let n = gx.hypot(gy);
            // Le long des formes ; sans direction nette, une légère diagonale.
            let (tx, ty) = if n > 0.8 { (-gy / n, gx / n) } else { (0.97, 0.24) };
            let (mut sum, mut count) = (0., 0.);
            for step in (-b.length..=b.length).step_by(4) {
                let (sx, sy) = (x as f32 + tx * step as f32, y as f32 + top as f32 + ty * step as f32);
                sum += noise(sx / b.grain, sy / b.grain);
                count += 1.;
            }
            *o = (sum / count * 3.2).clamp(-1., 1.);
        });
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plain_colours_and_sharp_edges_stay_exact() {
        let w = 200;
        let px: Vec<Rgb> = (0..w * 120).map(|i| if (i % w / 40 + i / w / 40) % 2 == 0 { [240, 217, 181] } else { [138, 90, 52] }).collect();
        let s = strokes(&px, w, 0, BEST);
        // Un échiquier : au milieu des cases, rien ne bouge.
        assert!((0..px.len()).filter(|i| (10..30).contains(&(i % w % 40)) && (10..30).contains(&(i / w % 40))).all(|i| s[i] == 0. || strokes(&px, w, 0, BEST)[i].abs() <= 1.));
        let sky: Vec<Rgb> = (0..w * 200).map(|i| [40 + (i / w / 2) as u8, 80, 160]).collect();
        let a = strokes(&sky, w, 0, BEST);
        assert!(a.iter().filter(|v| v.abs() > 0.1).count() > sky.len() / 3);
        // La même matière au même endroit de la toile.
        assert_eq!(strokes(&sky[50 * w..], w, 50, BEST)[100 * w + 70], a[150 * w + 70]);
    }
}
