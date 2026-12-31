//! L'écran coupé en 2, 3 ou 4, comme le ferait Windows. Que du calcul, sans toucher aux fenêtres.

/// x, y, largeur, hauteur.
pub type Area = (i32, i32, i32, i32);
/// Écart accepté entre une fenêtre rangée et son carré exact.
const NEAR: i32 = 24;

/// Haut gauche, haut droite, bas gauche, bas droite.
pub fn quads((x, y, w, h): Area) -> [Area; 4] {
    let (a, b) = (w / 2, h / 2);
    [(x, y, a, b), (x + a, y, w - a, b), (x, y + b, a, h - b), (x + a, y + b, w - a, h - b)]
}

fn join(a: Area, b: Area) -> Area {
    let (x, y) = (a.0.min(b.0), a.1.min(b.1));
    (x, y, (a.0 + a.2).max(b.0 + b.2) - x, (a.1 + a.3).max(b.1 + b.3) - y)
}

pub fn spot(work: Area, name: &str) -> Option<Area> {
    let q = quads(work);
    Some(match name {
        "haut gauche" => q[0], "haut droite" => q[1], "bas gauche" => q[2], "bas droite" => q[3],
        "gauche" => join(q[0], q[2]), "droite" => join(q[1], q[3]), "haut" => join(q[0], q[1]), "bas" => join(q[2], q[3]),
        _ => return None,
    })
}

pub fn same(a: Area, b: Area) -> bool {
    [(a.0, b.0), (a.1, b.1), (a.0 + a.2, b.0 + b.2), (a.1 + a.3, b.1 + b.3)].iter().all(|(a, b)| (a - b).abs() <= NEAR)
}

/// Carrés déjà pris par des fenêtres rangées exactement dedans.
pub fn taken(work: Area, windows: &[Area]) -> [bool; 4] {
    const HOLDS: [(&str, &[usize]); 8] = [("haut gauche", &[0]), ("haut droite", &[1]), ("bas gauche", &[2]), ("bas droite", &[3]),
        ("gauche", &[0, 2]), ("droite", &[1, 3]), ("haut", &[0, 1]), ("bas", &[2, 3])];
    let mut out = [false; 4];
    for w in windows {
        if let Some((_, q)) = HOLDS.iter().find(|(n, _)| spot(work, n).is_some_and(|s| same(s, *w))) { for i in *q { out[*i] = true; } }
    }
    out
}

/// Où mettre `n` choses. Les carrés libres d'abord. S'il en manque, tout l'écran.
pub fn share(work: Area, n: usize, taken: [bool; 4]) -> Vec<Area> {
    let q = quads(work);
    let mut free: Vec<usize> = (0..4).filter(|i| !taken[*i]).collect();
    if free.len() < n || free.is_empty() { free = vec![0, 1, 2, 3]; }
    let half = |a: usize, b: usize| join(q[a], q[b]);
    match (n, free.as_slice()) {
        (0, _) => vec![],
        (1, [0, 1, 2, 3]) => vec![half(1, 3)],
        (2, [0, 1, 2, 3]) => vec![half(0, 2), half(1, 3)],
        (3, [0, 1, 2, 3]) => vec![half(0, 2), q[1], q[3]],
        (n, f) if n >= f.len() => f.iter().map(|i| q[*i]).collect(),
        // Il reste plus de place que de choses : une colonne entière si possible.
        (n, f) => {
            let mut left = f.to_vec();
            let mut out = Vec::new();
            if let Some((a, b)) = [(0, 2), (1, 3), (0, 1), (2, 3)].into_iter().find(|(a, b)| left.contains(a) && left.contains(b)) {
                left.retain(|i| *i != a && *i != b);
                out.push(half(a, b));
            }
            out.extend(left.iter().map(|i| q[*i]));
            out.truncate(n);
            // Dans l'ordre de lecture.
            out.sort_by_key(|r| (r.0, r.1));
            out
        }
    }
}

/// Certaines applis refusent d'être petites : les voisines leur laissent la place.
/// `locked` : d'autres fenêtres sont rangées à côté, on ne décale pas la séparation.
pub fn fit(work: Area, want: &[Area], min: &[(i32, i32)], locked: bool) -> Vec<Area> {
    let mut out = want.to_vec();
    let need = |i: usize| min.get(i).copied().unwrap_or((0, 0));
    let (right_edge, bottom) = (work.0 + work.2, work.1 + work.3);
    if !locked {
        let left: Vec<usize> = (0..want.len()).filter(|i| want[*i].0 == work.0 && want[*i].2 < work.2).collect();
        let right: Vec<usize> = (0..want.len()).filter(|i| want[*i].0 > work.0).collect();
        if !left.is_empty() && !right.is_empty() {
            let (l, r) = (left.iter().map(|i| need(*i).0).max().unwrap_or(0), right.iter().map(|i| need(*i).0).max().unwrap_or(0));
            let cut = split(work.2, l, r);
            for i in &left { out[*i].2 = cut; }
            for i in &right { (out[*i].0, out[*i].2) = (work.0 + cut, work.2 - cut); }
        }
        for column in [left, right] {
            let (Some(a), Some(b)) = (column.iter().copied().find(|i| want[*i].1 == work.1 && want[*i].3 < work.3), column.iter().copied().find(|i| want[*i].1 > work.1)) else { continue };
            let cut = split(work.3, need(a).1, need(b).1);
            out[a].3 = cut;
            (out[b].1, out[b].3) = (work.1 + cut, work.3 - cut);
        }
    }
    // Toujours trop grande : elle dépasse sur sa voisine, jamais hors de l'écran.
    for (i, r) in out.iter_mut().enumerate() {
        r.2 = r.2.max(need(i).0.min(work.2));
        r.3 = r.3.max(need(i).1.min(work.3));
        r.0 = r.0.min(right_edge - r.2).max(work.0);
        r.1 = r.1.min(bottom - r.3).max(work.1);
    }
    out
}

fn split(total: i32, first: i32, second: i32) -> i32 {
    let half = total / 2;
    if first > half { first.min(total - second.min(total - first).max(0)).min(total * 4 / 5) } else if second > total - half { (total - second).max(total / 5).max(first) } else { half }
}

/// Un carré agrandi : toute la hauteur, les deux tiers de la largeur, du même côté.
pub fn large(work: Area, r: Area) -> Area {
    let w = work.2 * 2 / 3;
    (if r.0 + r.2 / 2 <= work.0 + work.2 / 2 { work.0 } else { work.0 + work.2 - w }, work.1, w, work.3)
}

#[cfg(test)]
mod tests {
    use super::*;
    const W: Area = (0, 0, 1920, 1080);

    #[test]
    fn four_equal_squares_on_his_screen() {
        assert_eq!(share(W, 4, [false; 4]), vec![(0, 0, 960, 540), (960, 0, 960, 540), (0, 540, 960, 540), (960, 540, 960, 540)]);
        assert_eq!(share(W, 3, [false; 4]), vec![(0, 0, 960, 1080), (960, 0, 960, 540), (960, 540, 960, 540)]);
        assert_eq!(share(W, 2, [false; 4]), vec![(0, 0, 960, 1080), (960, 0, 960, 1080)]);
    }

    #[test]
    fn his_own_windows_keep_their_squares() {
        // Fenêtre rangée par Windows en haut à gauche, à quelques pixels près.
        let t = taken(W, &[(1, 0, 958, 541), (300, 200, 800, 600)]);
        assert_eq!(t, [true, false, false, false]);
        assert_eq!(share(W, 3, t), vec![(960, 0, 960, 540), (0, 540, 960, 540), (960, 540, 960, 540)]);
        assert_eq!(share(W, 2, t), vec![(0, 540, 960, 540), (960, 0, 960, 1080)]);
        assert_eq!(share(W, 1, t), vec![(960, 0, 960, 1080)]);
        assert_eq!(share(W, 4, t).len(), 4, "pas assez de place : tout l'écran");
        let t = taken(W, &[(0, 0, 960, 1080)]);
        assert_eq!(t, [true, false, true, false]);
        assert_eq!(share(W, 2, t), vec![(960, 0, 960, 540), (960, 540, 960, 540)]);
        assert_eq!(share(W, 1, [true, true, false, false]), vec![(0, 540, 1920, 540)]);
        assert_eq!(share(W, 2, [true; 4]).len(), 2);
    }

    #[test]
    fn neighbours_make_room_for_an_app_that_refuses_to_shrink() {
        let work = (0, 0, 1920, 1040);
        let q = quads(work).to_vec();
        let out = fit(work, &q, &[(0, 0), (800, 600), (0, 0), (0, 0)], false);
        assert_eq!((out[1], out[3]), ((960, 0, 960, 600), (960, 600, 960, 440)));
        assert_eq!(out[0], q[0], "l'autre colonne ne bouge pas");
        let out = fit(work, &share(work, 2, [false; 4]), &[(1200, 700), (0, 0)], false);
        assert_eq!(out, vec![(0, 0, 1200, 1040), (1200, 0, 720, 1040)]);
        let out = fit(work, &[q[3]], &[(1100, 600)], true);
        assert_eq!(out, vec![(820, 440, 1100, 600)], "reste dans l'écran");
        for r in fit(work, &q, &[(1500, 900); 4], false) { assert!(r.0 >= 0 && r.1 >= 0 && r.0 + r.2 <= 1920 && r.1 + r.3 <= 1040, "{r:?}"); }
    }

    #[test]
    fn a_square_grows_on_its_own_side() {
        assert_eq!(large(W, (960, 540, 960, 540)), (640, 0, 1280, 1080));
        assert_eq!(large(W, (0, 540, 960, 540)), (0, 0, 1280, 1080));
    }
}
