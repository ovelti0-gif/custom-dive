//! Peint une image dans Paint avec la souris : contours au crayon, puis pot de peinture.
//! L'image est ramenée à quelques dizaines d'aplats, chaque aplat devient un contour fermé.
use anyhow::{Result, bail, ensure};

use crate::brush::Brush;
#[cfg(test)]
use crate::brush::BEST;

type Rgb = [u8; 3];
type Pt = (i32, i32);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool { Pencil, Fill, Picker }

/// Paint, une page de jeu, ou leur copie de test. Coordonnées relatives au coin de la zone de dessin.
pub trait Easel {
    /// Vide la toile et rend sa taille visible.
    fn blank(&mut self) -> Result<(usize, usize)>;
    /// Prépare la toile sans rien effacer. Rend sa taille et ce qu'elle montre.
    fn open(&mut self) -> Result<(usize, usize, Vec<Rgb>)>;
    /// Pose la bande de couleurs en haut à gauche de la toile.
    fn palette(&mut self, colors: &[Rgb], cell: usize) -> Result<()>;
    fn tool(&mut self, tool: Tool) -> Result<()>;
    fn dot(&mut self, at: Pt) -> Result<()>;
    /// Prend une couleur de la palette, et vérifie que c'est la bonne.
    fn pick(&mut self, at: Pt, want: Rgb) -> Result<()> { let _ = want; self.tool(Tool::Picker)?; self.dot(at) }
    fn stroke(&mut self, path: &[Pt]) -> Result<()>;
    /// Beaucoup de points d'un coup, au crayon.
    fn dots(&mut self, at: &[Pt]) -> Result<()>;
    /// Un coup de pot de peinture. `wait` : laisser Paint montrer la couleur avant de continuer.
    fn pour(&mut self, at: Pt, want: Rgb, wait: bool) -> Result<()> { let _ = (want, wait); self.dot(at) }
    /// Attend qu'un de ces points ait sa couleur : tout ce qui a été envoyé avant est alors vraiment dessiné.
    /// Les boutons de Paint répondent plus vite que sa toile : changer d'outil trop tôt donne la mauvaise couleur aux gestes en retard.
    fn settle(&mut self, at: &[Pt], want: Rgb) -> Result<bool> { let _ = (at, want); Ok(true) }
    fn look(&mut self) -> Result<Vec<Rgb>>;
    fn cancelled(&self) -> bool;
    /// Horloge en millisecondes. Une copie de test a la sienne.
    fn now(&self) -> u64 { static T: std::sync::LazyLock<std::time::Instant> = std::sync::LazyLock::new(std::time::Instant::now); T.elapsed().as_millis() as u64 }
    /// La main est rendue un moment (question pendant le dessin), puis reprise. `true` : tout est à remettre en place.
    fn rest(&mut self) -> Result<bool> { Ok(false) }
    /// Part faite, temps restant en millisecondes, et si ce ne sont plus que des retouches.
    fn tell(&mut self, part: f32, left: u64, finishing: bool) { let _ = (part, left, finishing); }
    /// Millisecondes restantes, quand un jeu impose un délai.
    fn time_left(&self) -> Option<u64> { None }
    /// Couleurs toutes prêtes d'un jeu : `pick` reçoit alors (numéro, -1).
    fn fixed(&self) -> Option<Vec<Rgb>> { None }
}

/// Les couleurs apparaissent par blocs : une couleur versée à fond, une courte pause, la suivante.
/// La vitesse passe d'abord : les pauses ne dépassent jamais `BUDGET` sur tout le dessin.
#[derive(Default)]
pub struct Pace { spent: u64 }
impl Pace {
    const CAP: u64 = 400;
    const BUDGET: u64 = 2_500;
    const STEP: u64 = 12;

    /// `seen` : la couleur est-elle à l'écran ? `sleep` rend `false` pour arrêter.
    pub fn follow(&mut self, seen: &mut dyn FnMut() -> bool, sleep: &mut dyn FnMut(u64) -> bool) -> bool {
        let end = (self.spent + Self::CAP).min(Self::BUDGET);
        while self.spent < end {
            if seen() { return true; }
            if !sleep(Self::STEP) { return false; }
            self.spent += Self::STEP;
        }
        false
    }
}
/// Une couleur mérite une pause si elle couvre au moins cette part du dessin (1 sur 80).
const VISIBLE: usize = 80;

const ASIDE: [Pt; 4] = [(0, 0), (1, 0), (0, 1), (-1, 0)];

/// Hauteur réservée à la palette, en haut.
pub const CELL: usize = 10;

/// Dernière ligne de la bande : une couleur que rien d'autre n'utilise, pour qu'un remplissage ne remonte jamais dans les cases.
const GUARD: Rgb = [255, 0, 254];

/// La bande de couleurs à coller, ligne par ligne.
pub fn strip_image(colors: &[Rgb], cell: usize) -> Vec<Rgb> {
    let w = colors.len() * cell;
    (0..w * cell).map(|i| if i / w == cell - 1 { GUARD } else { colors[i % w / cell] }).collect()
}

fn far(a: Rgb, b: Rgb) -> i32 {
    let d = |i: usize| a[i] as i32 - b[i] as i32;
    let r = (a[0] as i32 + b[0] as i32) / 2;
    ((512 + r) * d(0) * d(0) >> 8) + 4 * d(1) * d(1) + ((767 - r) * d(2) * d(2) >> 8)
}

/// Couleurs représentatives (coupe médiane puis quelques passes de k-moyennes).
fn colors(px: &[Rgb], count: usize) -> Vec<Rgb> {
    let mut bins: std::collections::BTreeMap<u16, ([u64; 3], u64)> = Default::default();
    for p in px {
        let e = bins.entry((p[0] as u16 >> 3) << 10 | (p[1] as u16 >> 3) << 5 | p[2] as u16 >> 3).or_default();
        for i in 0..3 { e.0[i] += p[i] as u64; }
        e.1 += 1;
    }
    // La racine évite que le ciel prenne toutes les couleurs.
    let pts: Vec<([f32; 3], f32)> = bins.values().map(|(s, n)| (std::array::from_fn(|i| s[i] as f32 / *n as f32), (*n as f32).sqrt())).collect();
    let mut boxes = vec![pts.clone()];
    while boxes.len() < count {
        let spread = |b: &Vec<([f32; 3], f32)>| (0..3).map(|c| {
            let (lo, hi) = b.iter().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(p.0[c]), m.1.max(p.0[c])));
            (hi - lo) * [0.9, 1.2, 0.7][c]
        }).enumerate().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
        let Some((i, axis, _)) = boxes.iter().enumerate().filter(|(_, b)| b.len() > 1).map(|(i, b)| {
            let (axis, s) = spread(b);
            (i, axis, s * b.iter().map(|p| p.1).sum::<f32>().powf(0.35))
        }).max_by(|a, b| a.2.total_cmp(&b.2)) else { break };
        let mut b = boxes.swap_remove(i);
        b.sort_by(|p, q| p.0[axis].total_cmp(&q.0[axis]));
        let half = b.iter().map(|p| p.1).sum::<f32>() / 2.;
        let mut acc = 0.;
        let cut = b.iter().position(|p| { acc += p.1; acc >= half }).unwrap_or(0).clamp(1, b.len() - 1);
        let tail = b.split_off(cut);
        boxes.push(b);
        boxes.push(tail);
    }
    let mean = |b: &[([f32; 3], f32)]| -> [f32; 3] {
        let n: f32 = b.iter().map(|p| p.1).sum::<f32>().max(1e-6);
        std::array::from_fn(|i| b.iter().map(|p| p.0[i] * p.1).sum::<f32>() / n)
    };
    let mut centers: Vec<[f32; 3]> = boxes.iter().map(|b| mean(b)).collect();
    for _ in 0..6 {
        let mut groups = vec![Vec::new(); centers.len()];
        for p in &pts {
            let k = (0..centers.len()).min_by(|a, b| {
                let d = |c: &[f32; 3]| (0..3).map(|i| (c[i] - p.0[i]).powi(2) * [0.9, 1.2, 0.7][i]).sum::<f32>();
                d(&centers[*a]).total_cmp(&d(&centers[*b]))
            }).unwrap();
            groups[k].push(*p);
        }
        for (c, g) in centers.iter_mut().zip(&groups) { if !g.is_empty() { *c = mean(g); } }
    }
    let mut out: Vec<Rgb> = centers.iter().map(|c| c.map(|v| v.round().clamp(0., 252.) as u8)).collect();
    out.sort();
    apart(out)
}

/// Deux couleurs presque pareilles ne se distinguent pas dans la pastille de Paint : une seule suffit.
fn apart(list: Vec<Rgb>) -> Vec<Rgb> {
    let mut out: Vec<Rgb> = Vec::new();
    for c in list { if out.iter().all(|o| far(*o, c) >= 130) { out.push(c); } }
    out
}

fn components<T: PartialEq>(label: &[T], w: usize) -> (Vec<u32>, Vec<Vec<usize>>) {
    let mut id = vec![u32::MAX; label.len()];
    let mut all = Vec::new();
    for s in 0..label.len() {
        if id[s] != u32::MAX { continue; }
        let k = all.len() as u32;
        let mut list = vec![s];
        id[s] = k;
        let mut i = 0;
        while i < list.len() {
            let p = list[i];
            i += 1;
            let mut go = |q: usize| if id[q] == u32::MAX && label[q] == label[p] { id[q] = k; list.push(q); };
            if p % w > 0 { go(p - 1); }
            if p % w + 1 < w { go(p + 1); }
            if p >= w { go(p - w); }
            if p + w < label.len() { go(p + w); }
        }
        all.push(list);
    }
    (id, all)
}

/// En dessous, même un détail contrasté disparaît.
const FINE: usize = 40;

/// Image en aplats : un numéro de couleur par pixel, sans miettes.
fn flatten(px: &[Rgb], w: usize, palette: &[Rgb], crumbs: usize, brush: Option<(usize, Brush)>) -> Vec<u16> {
    let mut cache = std::collections::HashMap::new();
    let mut label: Vec<u16> = px.iter().map(|p| *cache.entry(*p).or_insert_with(|| (0..palette.len()).min_by_key(|i| far(*p, palette[*i])).unwrap_or(0) as u16)).collect();
    if let Some((top, b)) = brush {
        let grain = crate::brush::strokes(px, w, top, b);
        // Entre deux tons voisins, la limite suit la matière : la couleur juste d'à côté peut mordre un peu.
        let mut pairs = std::collections::HashMap::new();
        for (i, l) in label.iter_mut().enumerate().filter(|(i, _)| grain[*i] != 0.) {
            let (second, t) = *pairs.entry(px[i]).or_insert_with(|| {
                let a = palette[*l as usize].map(|v| v as f32);
                let p = px[i].map(|v| v as f32);
                let mut best: Option<(u16, f32, i32)> = None;
                for (k, c) in palette.iter().enumerate().filter(|(k, _)| *k != *l as usize) {
                    let d = far(px[i], *c);
                    let gap = far(palette[*l as usize], *c);
                    if gap > 5_200 || best.is_some_and(|b| b.2 <= d) { continue; }
                    let b = c.map(|v| v as f32);
                    let (mut dot, mut len) = (0., 0.);
                    for j in 0..3 { dot += (p[j] - a[j]) * (b[j] - a[j]); len += (b[j] - a[j]) * (b[j] - a[j]); }
                    let t = dot / f32::max(len, 1.);
                    // Le ton doit vraiment être entre les deux : sinon du vert apparaît dans un brun.
                    let off: f32 = (0..3).map(|j| (p[j] - a[j] - t * (b[j] - a[j])).powi(2)).sum();
                    if t > 0. && off < 0.12 * len + 9. { best = Some((k as u16, t.min(0.5), d)); }
                }
                best.map_or((*l, 0.), |b| (b.0, b.1))
            });
            // Le même sens des deux côtés : la limite se déplace, elle ne se dédouble pas.
            let push = if *l < second { grain[i] } else { -grain[i] };
            if second != *l && t + push * b.force > 0.5 { *l = second; }
        }
    }
    for limit in [crumbs / 4, crumbs / 2, crumbs, crumbs] {
        let (_, all) = components(&label, w);
        for list in all.iter().filter(|l| l.len() < limit) {
            let own = label[list[0]];
            let mut near = std::collections::BTreeMap::new();
            for &p in list {
                let mut see = |q: usize| if label[q] != own { *near.entry(label[q]).or_insert(0i64) += 1; };
                if p % w > 0 { see(p - 1); }
                if p % w + 1 < w { see(p + 1); }
                if p >= w { see(p - w); }
                if p + w < label.len() { see(p + w); }
            }
            // Long bord commun d'abord, puis couleur proche.
            if let Some((best, _)) = near.into_iter().max_by_key(|(c, n)| n * 4_000 / (900 + far(palette[*c as usize], palette[own as usize]) as i64)) {
                // Un reflet dans un œil est petit mais tranche sur le reste : il reste. Une touche du même ton s'efface.
                if list.len() >= FINE && far(palette[best as usize], palette[own as usize]) > 5_200 { continue; }
                for &p in list { label[p] = best; }
            }
        }
    }
    label
}

/// Contour extérieur d'une zone, pixel par pixel (suivi de Moore).
fn outline(inside: &dyn Fn(i32, i32) -> bool, start: Pt) -> Vec<Pt> {
    const AROUND: [Pt; 8] = [(-1, 0), (-1, -1), (0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1)];
    let mut path = vec![start];
    let (mut at, mut from) = (start, 0usize);
    let mut first = None;
    for _ in 0..2_000_000 {
        let Some((k, next)) = (1..=8).map(|i| (from + i) % 8).map(|k| (k, (at.0 + AROUND[k].0, at.1 + AROUND[k].1))).find(|(_, p)| inside(p.0, p.1)) else { return path };
        if at == start {
            if first == Some(next) { return path; }
            first.get_or_insert(next);
        }
        // Repartir du voisin vide vu juste avant celui-ci.
        let back = (k + 7) % 8;
        let empty = (at.0 + AROUND[back].0, at.1 + AROUND[back].1);
        at = next;
        from = AROUND.iter().position(|d| (at.0 + d.0, at.1 + d.1) == empty).unwrap_or((k + 4) % 8);
        path.push(at);
    }
    path
}

fn line(a: Pt, b: Pt, mut plot: impl FnMut(Pt)) {
    let (dx, dy) = ((b.0 - a.0).abs(), -(b.1 - a.1).abs());
    let (sx, sy) = ((b.0 - a.0).signum(), (b.1 - a.1).signum());
    let (mut e, mut p) = (dx + dy, a);
    loop {
        plot(p);
        if p == b { return; }
        let e2 = 2 * e;
        if e2 >= dy { e += dy; p.0 += sx; }
        if e2 <= dx { e += dx; p.1 += sy; }
    }
}

/// Garde les seuls sommets utiles : les droites qui redonnent le même contour, à un demi-pixel près.
fn vertices(path: &[Pt], slack: f32) -> Vec<Pt> {
    if path.len() < 3 { return path.to_vec(); }
    let mut out = vec![path[0]];
    let mut a = 0;
    while a + 1 < path.len() {
        let mut best = a + 1;
        let mut span = 2;
        while a + span < path.len() && span < 400 {
            let b = a + span;
            let (p, q) = (path[a], path[b]);
            let (dx, dy) = ((q.0 - p.0) as f32, (q.1 - p.1) as f32);
            let n = dx.hypot(dy);
            if n < 0.5 || path[a + 1..b].iter().any(|m| ((m.0 - p.0) as f32 * dy - (m.1 - p.1) as f32 * dx).abs() / n > slack) { break; }
            best = b;
            span += 1;
        }
        out.push(path[best]);
        a = best;
    }
    out
}

/// Ce pixel ne doit pas changer.
pub const KEEP: u16 = u16::MAX - 1;
fn near(a: Rgb, b: Rgb) -> bool { a == b || far(a, b) < 60 }

/// Une image voulue, pixel par pixel, sur toute la toile.
pub struct Goal { pub w: usize, pub h: usize, pub palette: Vec<Rgb>, pub want: Vec<u16> }

impl Goal {
    fn ok(&self, i: usize, seen: &[Rgb]) -> bool { let c = self.want[i]; c == KEEP || near(seen[i], self.palette[c as usize]) }

    /// Enlève les couleurs disparues au nettoyage.
    fn compact(&mut self) {
        let mut used = vec![0usize; self.palette.len()];
        for l in self.want.iter().filter(|l| **l != KEEP) { used[*l as usize] += 1; }
        let keep: Vec<usize> = (0..self.palette.len()).filter(|i| used[*i] > 0).collect();
        let mut to = vec![0u16; self.palette.len()];
        for (n, i) in keep.iter().enumerate() { to[*i] = n as u16; }
        for l in self.want.iter_mut().filter(|l| **l != KEEP) { *l = to[*l as usize]; }
        self.palette = keep.iter().map(|i| self.palette[*i]).collect();
    }
}

/// Une image neuve ramenée à quelques aplats.
fn goal_with(px: &[Rgb], w: usize, h: usize, count: usize, brush: Option<Brush>) -> Goal {
    let palette = colors(px, count);
    let want = flatten(px, w, &palette, brush.map_or((w * h / 26_000).clamp(12, 60), |b| (w * h * b.crumbs / 1_360_000).clamp(12, b.crumbs)), brush.map(|b| (CELL, b)));
    let mut g = Goal { w, h, palette, want };
    g.compact();
    g
}

/// Une retouche : seuls les pixels de `mask` changent. Les couleurs déjà sur la toile sont reprises telles quelles,
/// pour qu'un fond remis en place se confonde avec le reste.
pub fn retouch(target: &[Rgb], mask: &[bool], seen: &[Rgb], w: usize, h: usize, count: usize, brush: Option<Brush>) -> Goal {
    let mut tally = std::collections::HashMap::new();
    for p in seen { *tally.entry(*p).or_insert(0usize) += 1; }
    let mut old: Vec<(usize, Rgb)> = tally.into_iter().map(|(c, n)| (n, c)).filter(|(n, _)| *n >= 30).collect();
    old.sort_by(|a, b| b.cmp(a));
    let mut palette: Vec<Rgb> = apart(old.into_iter().take(80).map(|o| o.1).collect());
    // Couleurs vraiment nouvelles de la partie dessinée.
    let fresh: Vec<Rgb> = (0..w * h).filter(|i| mask[*i]).map(|i| target[i]).filter(|p| !palette.iter().any(|c| far(*p, *c) < 700)).collect();
    if !fresh.is_empty() { palette.extend(colors(&fresh, count)); }
    let mut want = flatten(target, w, &palette, (w * h / 26_000).clamp(12, 40), brush.map(|b| (0, b)));
    for (l, m) in want.iter_mut().zip(mask) { if !m { *l = KEEP; } }
    let mut g = Goal { w, h, palette, want };
    g.compact();
    g
}

/// Une image dans les seules couleurs d'un jeu. `crumbs` : taille des détails laissés de côté.
pub fn in_palette(px: &[Rgb], w: usize, h: usize, palette: &[Rgb], crumbs: usize) -> Goal {
    let mut g = Goal { w, h, palette: palette.to_vec(), want: flatten(px, w, palette, crumbs, None) };
    g.compact();
    g
}

/// Les gestes qui mènent de ce qu'on voit à ce qu'on veut.
#[derive(Default)]
struct Steps { lines: Vec<Vec<Vec<Pt>>>, dots: Vec<Vec<Pt>>, fills: Vec<Vec<(Pt, usize)>> }
impl Steps {
    fn empty(&self) -> bool { self.lines.iter().all(|l| l.is_empty()) && self.dots.iter().all(|l| l.is_empty()) && self.fills.iter().all(|l| l.is_empty()) }
}

/// `zone` : la bande de couleurs, à laisser tranquille.
fn steps(g: &Goal, seen: &[Rgb], zone: &dyn Fn(usize) -> bool, whole: bool, inner: bool) -> Steps {
    let (w, n) = (g.w, g.palette.len());
    let mut out = Steps { lines: vec![vec![]; n], dots: vec![vec![]; n], fills: vec![vec![]; n] };
    let wrong = |i: usize| !zone(i) && !g.ok(i, seen);
    let at = |p: usize| ((p % w) as i32, (p / w) as i32);
    let mut model = seen.to_vec();
    // Un contour simplifié déborde d'un pixel. Sur une toile neuve le voisin repasse dessus ; en reprise, deux voisins
    // s'effaceraient sans fin, et une retouche toucherait à ce qui doit rester : là, au pixel près.
    let slack = if whole && !g.want.contains(&KEEP) { 0.55 } else { 0.02 };
    let (id, all) = components(&g.want, w);
    let mut order: Vec<usize> = (0..all.len()).filter(|i| g.want[all[*i][0]] != KEEP).collect();
    order.sort_by_key(|i| std::cmp::Reverse(all[*i].len()));
    // Une zone retracée entoure déjà ses voisines : inutile de doubler le trait.
    let mut active = vec![false; all.len()];
    for i in &order { active[*i] = all[*i].iter().any(|p| wrong(*p)); }
    for i in order {
        if !active[i] { continue; }
        let c = g.want[all[i][0]];
        let color = g.palette[c as usize];
        let start = at(*all[i].iter().min().unwrap());
        let path = vertices(&outline(&|x, y| x >= 0 && y >= 0 && x < w as i32 && y < g.h as i32 && id[y as usize * w + x as usize] == i as u32, start), slack);
        let index = |p: Pt| p.1 as usize * w + p.0 as usize;
        if path.len() == 1 {
            if wrong(index(start)) { model[index(start)] = color; out.lines[c as usize].push(path); }
            continue;
        }
        // Une réparation ne retrace que les morceaux de contour abîmés.
        let mut run: Vec<Pt> = Vec::new();
        for s in path.windows(2) {
            let mut bad = whole;
            line(s[0], s[1], |p| { let i = index(p); bad |= !near(model[i], color) && g.want[i] == c && !zone(i); });
            let blocked = { let mut b = false; line(s[0], s[1], |p| b |= zone(index(p))); b };
            if bad && !blocked {
                if run.is_empty() { run.push(s[0]); }
                run.push(s[1]);
                line(s[0], s[1], |p| model[index(p)] = color);
            } else if !run.is_empty() { out.lines[c as usize].push(std::mem::take(&mut run)); }
        }
        if !run.is_empty() { out.lines[c as usize].push(run); }
        // Autour des trous : sur une toile neuve les voisins les entourent déjà, ailleurs rien ne retient la couleur.
        if inner {
            let label = i as u32;
            let open = |q: usize| id[q] != label && !active[id[q] as usize];
            let mut rim: Vec<usize> = all[i].iter().copied().filter(|&p| !zone(p) && !near(model[p], color)
                && ((p % w > 0 && open(p - 1)) || (p % w + 1 < w && open(p + 1)) || (p >= w && open(p - w)) || (p + w < id.len() && open(p + w)))).collect();
            for step in [1, w] {
                rim.sort_by_key(|p| if step == 1 { (p / w, p % w) } else { (p % w, p / w) });
                let mut rest = Vec::new();
                let mut k = 0;
                while k < rim.len() {
                    let mut e = k;
                    while e + 1 < rim.len() && rim[e + 1] == rim[e] + step && (step > 1 || rim[e + 1] % w > 0) { e += 1; }
                    if e - k >= 3 || (step > 1 && e > k) {
                        for p in &rim[k..=e] { model[*p] = color; }
                        out.lines[c as usize].push(vec![at(rim[k]), at(rim[e])]);
                    } else { rest.extend(&rim[k..=e]); }
                    k = e + 1;
                }
                rim = rest;
            }
            for p in rim { model[p] = color; out.dots[c as usize].push(at(p)); }
        }
    }
    let (_, all) = components_of(&model, w, zone);
    let mut todo: Vec<&Vec<usize>> = all.iter().filter(|l| l.iter().any(|p| !zone(*p) && !g.ok(*p, &model))).collect();
    todo.sort_by_key(|l| std::cmp::Reverse(l.len()));
    for list in todo {
        let mut votes = std::collections::BTreeMap::new();
        let mut stay = 0;
        for p in list { if zone(*p) || g.ok(*p, &model) { stay += 1; } else { *votes.entry(g.want[*p]).or_insert(0usize) += 1; } }
        let (c, _) = votes.iter().max_by_key(|v| *v.1).map(|(c, n)| (*c, *n)).unwrap();
        let need = list.len() - stay;
        // Quelques points, ou une zone qui déborde sur ce qu'il faut garder : au crayon, sans rien renverser.
        if list.len() <= 14 || stay * 50 > list.len() {
            if need <= 4_000 { for p in list.iter().filter(|p| !zone(**p) && !g.ok(**p, &model)) { out.dots[g.want[*p] as usize].push(at(*p)); } }
            continue;
        }
        let same = model[list[0]];
        let room = |p: usize| (0..12).take_while(|r| {
            let (x, y) = (p % w, p / w);
            x >= *r && y >= *r && x + r < w && y + r < g.h && [p - r, p + r, p - r * w, p + r * w].iter().all(|q| model[*q] == same)
        }).count();
        let step = (list.len() / 600).max(1);
        if let Some(p) = list.iter().step_by(step).filter(|p| !zone(**p)).max_by_key(|p| room(**p)) { out.fills[c as usize].push((at(*p), list.len())); }
    }
    out
}

/// Les défauts qu'on voit en regardant le dessin : une tache assez grande et assez différente, ou un trou resté blanc.
/// Un bord décalé d'un pixel n'en est pas un.
fn faults(g: &Goal, seen: &[Rgb], zone: &dyn Fn(usize) -> bool, blank: bool) -> Vec<Vec<usize>> {
    let w = g.w;
    let gap: Vec<i32> = (0..w * g.h).map(|i| if zone(i) || g.want[i] == KEEP { 0 } else { far(seen[i], g.palette[g.want[i] as usize]) }).collect();
    let bad: Vec<bool> = gap.iter().map(|d| *d >= 1_200).collect();
    let (_, all) = components(&bad, w);
    all.into_iter().filter(|l| bad[l[0]]).filter(|l| {
        let n = l.len();
        if n < 6 { return false; }
        let mean = l.iter().map(|p| gap[*p] as i64).sum::<i64>() / n as i64;
        if blank && l.iter().filter(|p| seen[**p] == [255; 3]).count() * 2 > n { return mean > 9_000 || n >= 40; }
        // Épaisseur : combien de carrés de trois pixels tiennent dedans.
        let thick = l.iter().filter(|p| { let p = **p; p % w + 2 < w && p / w + 2 < g.h && (0..9).all(|k| bad[p + k % 3 + k / 3 * w]) }).count();
        thick >= if mean > 9_000 { 3 } else if mean > 3_000 { 12 } else { 60 }
    }).collect()
}

/// Comme `components`, sur des couleurs.
fn components_of(px: &[Rgb], w: usize, zone: &dyn Fn(usize) -> bool) -> (Vec<u32>, Vec<Vec<usize>>) {
    let mut names = std::collections::HashMap::new();
    let label: Vec<u32> = px.iter().enumerate().map(|(i, p)| if zone(i) { u32::MAX } else { let n = names.len() as u32; *names.entry(*p).or_insert(n) }).collect();
    components(&label, w)
}

/// Zones d'une seule couleur.
pub fn areas(px: &[Rgb], w: usize) -> Vec<Vec<usize>> { components_of(px, w, &|_| false).1 }

#[derive(Debug, Default)]
pub struct Report {
    /// La toile au dernier regard.
    pub seen: Vec<Rgb>,
    pub colors: usize, pub strokes: usize, pub fills: usize, pub match_percent: f32,
    /// Pixels encore faux, pour dire quelle partie est ratée.
    pub wrong: Vec<bool>,
    pub passes: usize, pub late: usize,
}

/// Assez juste pour ne plus rien reprendre.
const GOOD: f32 = 99.6;
pub const TEMPO: u64 = 45;
const PASSES: usize = 9;
/// Les reprises tiennent dans ce temps, regards compris : vérifié à chaque geste, pas seulement entre deux passages.
const MENDING: u64 = 6_000;

/// Un dessin neuf : la toile est vidée. `image` rend l'image voulue à la taille demandée.
#[cfg(test)]
pub fn paint(easel: &mut dyn Easel, count: usize, image: impl FnOnce(usize, usize) -> Result<Vec<Rgb>>) -> Result<Report> { paint_with(easel, count, Some(BEST), image) }
/// `brush` : `None` pour des aplats nets (logo, schéma, pixel art).
pub fn paint_with(easel: &mut dyn Easel, count: usize, brush: Option<Brush>, image: impl FnOnce(usize, usize) -> Result<Vec<Rgb>>) -> Result<Report> {
    let (w, full) = easel.blank()?;
    let g = whole_goal(w, full, count, brush, image)?;
    work(easel, &g, vec![[255; 3]; w * full], true)
}
/// Un dessin interrompu, repris là où il en est : ce qui est déjà posé reste, rien n'est effacé.
pub fn resume(easel: &mut dyn Easel, (w, full, seen): (usize, usize, Vec<Rgb>), count: usize, brush: Option<Brush>, image: impl FnOnce(usize, usize) -> Result<Vec<Rgb>>) -> Result<Report> {
    let g = whole_goal(w, full, count, brush, image)?;
    work(easel, &g, seen, true)
}
fn whole_goal(w: usize, full: usize, count: usize, brush: Option<Brush>, image: impl FnOnce(usize, usize) -> Result<Vec<Rgb>>) -> Result<Goal> {
    ensure!(w > 200 && full > 160, "The Paint canvas is too small or hidden ({w}x{full})");
    let h = full - CELL;
    let below = goal_with(&image(w, h)?, w, h, count.min(w / CELL - 1), brush);
    // La bande du haut prend la couleur la plus présente juste en dessous.
    let mut top = vec![0usize; below.palette.len()];
    for x in 0..w { top[below.want[x] as usize] += 1; }
    let sky = (0..top.len()).max_by_key(|c| top[*c]).unwrap_or(0) as u16;
    let mut want = vec![sky; w * CELL];
    want.extend(&below.want);
    Ok(Goal { w, h: full, palette: below.palette, want })
}

/// Exécute les gestes, regarde, et reprend sur place ce qui manque ou a la mauvaise couleur. Ne vide jamais la toile.
pub fn work(easel: &mut dyn Easel, g: &Goal, before: Vec<Rgb>, fresh: bool) -> Result<Report> {
    let (w, n) = (g.w, g.palette.len());
    // Avant chaque geste : arrêt demandé, ou question pendant le dessin. `true` : couleur et outil sont à reprendre.
    let stop = |e: &mut dyn Easel| -> Result<bool> { if e.cancelled() { bail!("Cancelled by user") } e.rest() };
    let white = before.iter().all(|p| *p == [255; 3]);
    // Une couleur déjà sur la toile, loin de la retouche, se prend directement dessus.
    let mut source: Vec<Option<Pt>> = vec![None; n];
    if let Some(ready) = easel.fixed() {
        for (c, s) in source.iter_mut().enumerate() { *s = ready.iter().position(|k| *k == g.palette[c]).map(|k| (k as i32, -1)); }
        ensure!(source.iter().all(|s| s.is_some()), "a colour is not in the palette of the game");
    } else if !fresh {
        for y in CELL + 2..g.h.saturating_sub(2) { for x in 2..w - 2 {
            let i = y * w + x;
            if g.want[i] != KEEP || before[i - 1] != before[i] || before[i + 1] != before[i] || before[i - w] != before[i] || before[i + w] != before[i] { continue; }
            if let Some(c) = (0..n).find(|c| source[*c].is_none() && g.palette[*c] == before[i]) { source[c] = Some((x as i32, y as i32)); }
        } if source.iter().all(|s| s.is_some()) { break; } }
    }
    let strip: Vec<usize> = (0..n).filter(|c| source[*c].is_none()).collect();
    ensure!(strip.len() * CELL <= w, "Too many colours for this canvas");
    if !strip.is_empty() { easel.palette(&strip.iter().map(|c| g.palette[*c]).collect::<Vec<_>>(), CELL)?; }
    for (k, c) in strip.iter().enumerate() { source[*c] = Some(((k * CELL + CELL / 2) as i32, (CELL / 2) as i32)); }
    let source: Vec<Pt> = source.into_iter().map(|s| s.unwrap_or_default()).collect();
    // Un dessin neuf réserve toute la bande ; une retouche, seulement les cases posées.
    let ready_made = easel.fixed().is_some();
    let wide = if ready_made { 0 } else if fresh { w } else { strip.len() * CELL };
    // Le temps du jeu est écoulé : garder ce qui est fait.
    let hurry = |e: &dyn Easel| e.time_left().is_some_and(|t| t < 1_200);
    let zone = |i: usize| i / w < CELL && i % w < wide;

    let mut order: Vec<usize> = (0..n).collect();
    // Du plus clair au plus foncé : on voit le dessin monter.
    order.sort_by_key(|c| std::cmp::Reverse(g.palette[*c].iter().map(|v| *v as u32).sum::<u32>()));
    let mut r = Report { colors: n, ..Default::default() };
    let mut seen = before.clone();
    let mut end: Option<u64> = None;
    let began = easel.now();
    let (mut done, mut whole) = (0usize, 1usize);
    let mut held = None;
    let total = (0..w * g.h).filter(|i| !zone(*i) && g.want[*i] != KEEP).count().max(1);
    let judge = |seen: &[Rgb], r: &mut Report| {
        r.wrong = (0..w * g.h).map(|i| !zone(i) && g.want[i] != KEEP && far(seen[i], g.palette[g.want[i] as usize]) >= 1_200).collect();
        r.match_percent = 100. * (1. - r.wrong.iter().filter(|x| **x).count() as f32 / total as f32);
    };
    'passes: for pass in 0..PASSES {
        if hurry(easel) { break; }
        r.passes = pass + 1;
        if pass > 0 {
            seen = easel.look()?;
            ensure!(seen.len() == w * g.h, "Paint moved while drawing");
            judge(&seen, &mut r);
            let start = easel.now();
            // Un grand manque se voit : il mérite plus de temps. Des bords décalés d'un pixel n'en méritent aucun.
            let limit = *end.get_or_insert(start + if r.match_percent < 90. { MENDING * 10 } else if r.match_percent < 97. { MENDING * 5 / 2 } else { MENDING });
            if r.match_percent >= GOOD || start >= limit || pass + 1 == PASSES || easel.time_left().is_some_and(|t| t < 6_000) { break; }
        }
        // En reprise, seuls les défauts qu'une personne verrait comptent : le reste est tenu pour bon.
        let mut view = seen.clone();
        if pass > 0 {
            let mut seeing = vec![false; view.len()];
            let list = faults(g, &seen, &zone, white);
            if list.is_empty() { break; }
            for l in list { for p in l { seeing[p] = true; } }
            for i in 0..view.len() { if !seeing[i] && !zone(i) && g.want[i] != KEEP { view[i] = g.palette[g.want[i] as usize]; } }
        }
        let mut todo = steps(g, &view, &zone, pass == 0 && white, !fresh || !white || pass > 0);
        if todo.empty() { break; }
        #[cfg(test)]
        println!("passe {pass} : {:.1} %, {} traits, {} points, {} remplissages", r.match_percent, todo.lines.iter().map(|l| l.len()).sum::<usize>(), todo.dots.iter().map(|l| l.len()).sum::<usize>(), todo.fills.iter().map(|l| l.len()).sum::<usize>());
        // En reprise, on ne verse qu'une fois les contours vérifiés : une couleur qui fuit abîmerait ce qui est bon.
        let borders = todo.lines.iter().any(|l| !l.is_empty()) || todo.dots.iter().map(|l| l.len()).sum::<usize>() > 40;
        // Une zone déjà bien fermée à l'écran se verse sans attendre les derniers pixels de contour des autres.
        if pass > 0 && borders {
            let (id, all) = components_of(&seen, w, &zone);
            for (c, f) in todo.fills.iter_mut().enumerate() {
                f.retain(|(p, _)| { let list = &all[id[p.1 as usize * w + p.0 as usize] as usize]; list.iter().filter(|q| g.want[**q] != c as u16).count() * 400 < list.len() });
            }
        }
        if pass > 0 { let mut budget = 500usize; for l in &mut todo.fills { l.truncate(budget); budget -= l.len(); } }
        done = 0;
        whole = todo.lines.iter().map(|l| l.len()).sum::<usize>() + todo.fills.iter().map(|l| l.len()).sum::<usize>() + 1;
        // Avant chaque geste : arrêt, question pendant le dessin, temps des retouches écoulé.
        macro_rules! free { ($c:expr, $tool:expr) => {
            if stop(easel)? { easel.pick(source[$c], g.palette[$c])?; easel.tool($tool)?; }
            if hurry(easel) || end.is_some_and(|t| easel.now() >= t) { break 'passes; }
            done += 1;
            if done % 4 == 0 {
                let part = (done as f32 / whole as f32).min(1.);
                let took = easel.now().saturating_sub(began) as f32;
                let left = end.map_or(took * (1. - part) / part.max(0.02), |t| t.saturating_sub(easel.now()) as f32);
                easel.tell(if end.is_some() { 1. } else { part }, left as u64, end.is_some());
            }
        } }
        let drawn: Vec<usize> = order.iter().copied().filter(|c| !todo.lines[*c].is_empty() || !todo.dots[*c].is_empty()).collect();
        for c in drawn {
            if stop(easel)? { held = None; }
            if held != Some(c) { easel.pick(source[c], g.palette[c])?; held = Some(c); }
            easel.tool(Tool::Pencil)?;
            // Le dernier point que ce geste est seul à colorer : quand il se voit, tout ce qui précède est posé.
            let mut lay = |path: &[Pt]| {
                let mut mark = None;
                let mut put = |p: Pt| { let i = p.1 as usize * w + p.0 as usize; if !near(seen[i], g.palette[c]) { seen[i] = g.palette[c]; mark = Some(p); } };
                put(path[0]);
                for s in path.windows(2) { line(s[0], s[1], &mut put); }
                mark
            };
            let mut last: Vec<Pt> = Vec::new();
            for path in &todo.lines[c] {
                free!(c, Tool::Pencil);
                let Some(mark) = lay(path) else { continue };
                if path.len() == 1 { easel.dot(path[0])?; } else { easel.stroke(path)?; }
                last.push(mark);
                r.strokes += 1;
            }
            // Regroupe les pixels voisins d'une même ligne.
            let rest = &mut todo.dots[c];
            rest.sort_by_key(|p| (p.1, p.0));
            rest.dedup();
            let mut single = Vec::new();
            let mut k = 0;
            while k < rest.len() {
                let mut e = k;
                while e + 1 < rest.len() && rest[e + 1] == (rest[e].0 + 1, rest[e].1) { e += 1; }
                if e - k >= 3 { if let Some(m) = lay(&[rest[k], rest[e]]) { free!(c, Tool::Pencil); easel.stroke(&[rest[k], rest[e]])?; last.push(m); r.strokes += 1; } } else { single.extend(&rest[k..=e]); }
                k = e + 1;
            }
            single.retain(|p| lay(&[*p]).is_some());
            for group in single.chunks(24) { free!(c, Tool::Pencil); easel.dots(group)?; last.extend(group.last()); }
            if let Some(p) = last.last() && !easel.settle(&[*p], g.palette[c])? { r.late += 1; }
        }
        for c in order.iter().copied().filter(|c| !todo.fills[*c].is_empty()) {
            if stop(easel)? { held = None; }
            if held != Some(c) { easel.pick(source[c], g.palette[c])?; held = Some(c); }
            easel.tool(Tool::Fill)?;
            let shows = todo.fills[c].iter().map(|f| f.1).sum::<usize>() >= w * g.h / VISIBLE;
            let count = todo.fills[c].len();
            for (k, (p, _)) in todo.fills[c].iter().enumerate() {
                free!(c, Tool::Fill);
                easel.pour(*p, g.palette[c], shows && k + 1 == count)?;
                r.fills += 1;
            }
            if let Some((p, _)) = todo.fills[c].last() && !easel.settle(&[*p], g.palette[c])? { r.late += 1; }
        }
    }
    r.seen = seen;
    if ready_made { return Ok(r); }
    if fresh {
        // Recouvre la palette d'une seule couleur, celle du haut du dessin.
        let sky = g.want[0] as usize;
        if held != Some(sky) { easel.pick(source[sky], g.palette[sky])?; }
        easel.tool(Tool::Fill)?;
        for c in (0..n).filter(|c| *c != sky) { easel.dot(source[c])?; }
        if n * CELL < w { easel.dot(((n * CELL + 3) as i32, 4))?; }
        cover_guard(easel, n)?;
    } else if wide > 0 { put_back(easel, &before, w, wide, &strip.iter().map(|c| g.palette[*c]).collect::<Vec<_>>())?; }
    Ok(r)
}

fn cover_guard(easel: &mut dyn Easel, cells: usize) -> Result<()> {
    easel.tool(Tool::Pencil)?;
    easel.stroke(&[(0, CELL as i32 - 1), ((cells * CELL) as i32 - 1, CELL as i32 - 1)])
}

/// Remet ce que la bande de couleurs cachait. Une seule couleur dessous dans presque tous les cas.
fn put_back(easel: &mut dyn Easel, before: &[Rgb], w: usize, wide: usize, cells: &[Rgb]) -> Result<()> {
    let mut left: Vec<usize> = (0..CELL).flat_map(|y| (0..wide).map(move |x| y * w + x)).collect();
    // Chaque couleur cachée se prend ailleurs sur la toile, ou dans une case encore visible.
    let mut kinds: Vec<Rgb> = left.iter().map(|i| before[*i]).collect();
    kinds.sort();
    kinds.dedup();
    let plain = kinds.len() == 1;
    for c in kinds {
        let from = (0..before.len()).find(|i| before[*i] == c && !(i / w < CELL && i % w < wide)).map(|i| ((i % w) as i32, (i / w) as i32))
            .or_else(|| cells.iter().position(|k| *k == c).map(|k| ((k * CELL + CELL / 2) as i32, (CELL / 2) as i32)));
        let Some(from) = from else { continue };
        if easel.cancelled() { bail!("Cancelled by user") }
        easel.pick(from, c)?;
        if plain {
            easel.tool(Tool::Fill)?;
            for k in (0..cells.len()).filter(|k| cells[*k] != c) { easel.dot(((k * CELL + CELL / 2) as i32, (CELL / 2) as i32))?; }
            return cover_guard(easel, cells.len());
        }
        easel.tool(Tool::Pencil)?;
        let mut last = None;
        let mut k = 0;
        while k < left.len() {
            let mut e = k;
            while e < left.len() && before[left[e]] == c && (e == k || left[e] == left[e - 1] + 1) { e += 1; }
            if e > k {
                let at = |i: usize| ((i % w) as i32, (i / w) as i32);
                if e - k == 1 { easel.dot(at(left[k]))?; } else { easel.stroke(&[at(left[k]), at(left[e - 1])])?; }
                last = Some(at(left[e - 1]));
                k = e;
            } else { k += 1; }
        }
        if let Some(p) = last { easel.settle(&[p], c)?; }
        left.retain(|i| before[*i] != c);
    }
    Ok(())
}

/// Le vrai Paint, à la souris.
pub struct Paint<F: Fn() -> bool> {
    pub window: isize,
    /// Boutons Crayon, Remplissage et Pipette, en coordonnées d'écran.
    pub tools: [Pt; 3],
    /// Un point au milieu de la toile.
    pub middle: Pt,
    pub stop: F,
    pub origin: Pt,
    pub size: (usize, usize),
    /// Où la bande de couleurs s'est posée.
    pub strip: Pt,
    pub current: Option<Tool>,
    /// Pastille « Couleur 1 », pour vérifier la couleur prise.
    pub well: Option<Pt>,
    pub frame: Option<(isize, i32, i32, i32, i32)>,
    /// Appelé au premier trait : à partir de là, la toile porte un dessin.
    pub inked: Box<dyn Fn() + Send>,
    pub pace: Pace,
    /// Dernier remplissage envoyé : quand il est visible, Paint a tout rattrapé.
    pub last: Option<(Pt, Rgb)>,
    /// Pause et reprise, tenues par `jobs`.
    pub hand: Option<crate::jobs::Hand>,
    pub told: Box<dyn Fn(f32, u64, bool) + Send>,
}

/// Où se trouve la toile d'une fenêtre de Paint, une fois mesurée. Vaut tant que la fenêtre n'a pas bougé.
static PLACED: parking_lot::Mutex<Option<((isize, i32, i32, i32, i32), Pt, (usize, usize))>> = parking_lot::Mutex::new(None);

/// Le cadre de la toile dans une capture de la fenêtre : tout autour, le gris uni de Paint.
fn bounds(px: &[Rgb], w: usize, h: usize, (cx, cy): Pt) -> Option<[i32; 4]> {
    let (wi, hi) = (w as i32, h as i32);
    if cx < 20 || cy < 20 || cx > wi - 20 || cy > hi - 20 { return None; }
    let get = |x: i32, y: i32| px[y as usize * w + x as usize];
    let rows = (cy - 120).max(0)..(cy + 120).min(hi);
    let mut tally = std::collections::HashMap::new();
    for y in rows.clone() { for x in [2, 4, wi - 5, wi - 3] { *tally.entry(get(x, y)).or_insert(0) += 1; } }
    let around = *tally.iter().max_by_key(|t| *t.1)?.0;
    let column = |x: i32, a: i32, b: i32| { let n = (a..b).filter(|y| near(get(x, *y), around)).count() as i32; n * 100 >= (b - a) * 97 };
    let line = |y: i32, a: i32, b: i32| { let n = (a..b).filter(|x| near(get(*x, y), around)).count() as i32; n * 100 >= (b - a) * 97 };
    // Huit colonnes grises de suite : c'est le bord, pas un trait gris du dessin.
    let edge = |from: i32, step: i32, end: i32, grey: &dyn Fn(i32) -> bool| {
        let mut at = from;
        while at != end { if (0..8).all(|k| { let q = at + k * step; q < 0 || (step > 0 && q > end) || q == end || grey(q) }) { return at - step; } at += step; }
        end
    };
    let (r0, r1) = (rows.start, rows.end);
    let left = edge(cx, -1, 0, &|x| column(x, r0, r1));
    let right = edge(cx, 1, wi - 1, &|x| column(x, r0, r1));
    let (a, b) = ((left + 4).max(cx - 200), (right - 4).min(cx + 200));
    if b - a < 60 { return None; }
    let top = edge(cy, -1, 0, &|y| line(y, a, b));
    let bottom = edge(cy, 1, hi - 1, &|y| line(y, a, b));
    (right - left > 200 && bottom - top > 160).then_some([left, top, right, bottom])
}

impl<F: Fn() -> bool> Paint<F> {
    fn wait(&self, ms: u64) { std::thread::sleep(std::time::Duration::from_millis(ms)); }

    fn front(&mut self) -> Result<()> {
        buadive_cursor::focus_window_by_hwnd(self.window)?;
        buadive_cursor::manage_window_hwnd(self.window, buadive_cursor::WindowAction::Maximize)?;
        self.wait(350);
        self.frame = buadive_cursor::foreground_window_rect();
        Ok(())
    }

    /// Une toile blanche autour du milieu : rien à perdre en la vidant.
    pub fn is_blank(&mut self) -> Result<bool> {
        self.front()?;
        let (w, h) = (700, 360);
        let px = self.grab((self.middle.0 - w / 2, self.middle.1 - h / 2), (w as usize, h as usize))?;
        // Quelques points gris : un curseur ou une bulle d'aide, pas un dessin.
        Ok(px.iter().filter(|p| p.iter().any(|v| *v < 250)).count() * 400 < px.len())
    }

    /// Pose trois petites cases, lit où elles tombent, puis annule : le vrai coin de la toile, au pixel près.
    fn corner(&mut self) -> Result<()> {
        const MARK: [Rgb; 3] = [[250, 0, 251], [1, 250, 249], [249, 251, 2]];
        let rgba: Vec<u8> = (0..30 * 10).flat_map(|i| { let c = MARK[i % 30 / 10]; [c[0], c[1], c[2], 255] }).collect();
        buadive_cursor::clipboard_write_image_rgba(30, 10, rgba)?;
        buadive_cursor::send_hotkey("ctrl+v")?;
        self.wait(500);
        self.current = None;
        self.tool(Tool::Pencil)?;
        self.wait(300);
        let from = (self.origin.0 - 14, self.origin.1 - 14);
        let (gw, gh) = (90, 60);
        let px = self.grab(from, (gw, gh))?;
        let hit = (0..gh - 10).flat_map(|y| (0..gw - 30).map(move |x| (x, y))).find(|(x, y)| (0..3).all(|k| far(px[(y + 5) * gw + x + k * 10 + 5], MARK[k]) < 400 && far(px[y * gw + x + k * 10], MARK[k]) < 400));
        buadive_cursor::send_hotkey("ctrl+z")?;
        self.wait(350);
        self.tool(Tool::Pencil)?;
        let (x, y) = hit.ok_or_else(|| anyhow::anyhow!("Paint is zoomed or scrolled. Set the zoom to 100 % and scroll to the top left, then retry."))?;
        let at = (from.0 + x as i32, from.1 + y as i32);
        let (dx, dy) = (at.0 - self.origin.0, at.1 - self.origin.1);
        self.size = ((self.size.0 as i32 - dx).max(1) as usize, (self.size.1 as i32 - dy).max(1) as usize);
        self.origin = at;
        Ok(())
    }

    fn shows(&self, p: Pt, want: Rgb) -> bool {
        self.grab((self.origin.0 + p.0, self.origin.1 + p.1), (1, 1)).is_ok_and(|px| far(px[0], want) < 400)
    }
    fn grab(&self, (x, y): Pt, (w, h): (usize, usize)) -> Result<Vec<Rgb>> {
        let bgra = buadive_cursor::capture_exact(x, y, w as i32, h as i32)?;
        Ok(bgra.chunks_exact(4).map(|p| [p[2], p[1], p[0]]).collect())
    }
    /// La fenêtre a bougé ou changé de taille : la remettre comme au début, sinon tout tombe à côté.
    fn steady(&mut self) -> Result<()> {
        for _ in 0..3 {
            if (self.stop)() { bail!("Cancelled by user"); }
            let now = buadive_cursor::foreground_window_rect();
            if self.frame.is_none() || now == self.frame { return Ok(()); }
            buadive_cursor::manage_window_hwnd(self.window, buadive_cursor::WindowAction::Maximize)?;
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        bail!("The Paint window keeps moving or changing size. Leave it maximised while it draws.")
    }

    fn screen(&self, p: Pt) -> Pt {
        // La bande peut se poser un peu à côté du coin.
        if self.current == Some(Tool::Picker) && p.1 < CELL as i32 { return (self.strip.0 + p.0, self.strip.1 + p.1); }
        (self.origin.0 + p.0, self.origin.1 + p.1)
    }
}

impl<F: Fn() -> bool> Easel for Paint<F> {
    fn blank(&mut self) -> Result<(usize, usize)> {
        let wait = |ms| std::thread::sleep(std::time::Duration::from_millis(ms));
        self.front()?;
        buadive_cursor::send_hotkey("ctrl+a")?;
        wait(120);
        buadive_cursor::send_hotkey("delete")?;
        wait(250);
        self.tool(Tool::Pencil)?;
        wait(150);
        // La toile est le rectangle blanc autour du milieu.
        let (left, top, right, bottom) = buadive_cursor::foreground_window_rect().map(|r| (r.1.max(0), r.2.max(0), r.3, r.4)).unwrap_or((0, 0, 1920, 1080));
        let (w, h) = ((right - left) as usize, (bottom - top) as usize);
        let px = self.grab((left, top), (w, h))?;
        let white = |x: i32, y: i32| px[y as usize * w + x as usize].iter().all(|v| *v >= 254);
        let (cx, cy) = (self.middle.0 - left, self.middle.1 - top);
        ensure!(cx > 0 && cy > 0 && cx < w as i32 && cy < h as i32 && white(cx, cy), "The Paint canvas is not empty or not visible");
        let mut b = [cx, cy, cx, cy];
        while b[0] > 0 && white(b[0] - 1, cy) { b[0] -= 1; }
        while b[2] + 1 < w as i32 && white(b[2] + 1, cy) { b[2] += 1; }
        while b[1] > 0 && white(cx, b[1] - 1) { b[1] -= 1; }
        while b[3] + 1 < h as i32 && white(cx, b[3] + 1) { b[3] += 1; }
        self.origin = (left + b[0], top + b[1]);
        self.strip = self.origin;
        self.size = ((b[2] - b[0] + 1) as usize, (b[3] - b[1] + 1) as usize);
        *PLACED.lock() = self.frame.map(|f| (f, self.origin, self.size));
        Ok(self.size)
    }

    fn open(&mut self) -> Result<(usize, usize, Vec<Rgb>)> {
        self.front()?;
        // Une sélection en cours se pose, et l'outil Texte se ferme.
        self.current = None;
        self.tool(Tool::Pencil)?;
        self.wait(200);
        let known = (*PLACED.lock()).filter(|p| Some(p.0) == self.frame);
        if let Some((_, origin, size)) = known { (self.origin, self.size) = (origin, size); } else {
            let (left, top, right, bottom) = self.frame.map(|r| (r.1.max(0), r.2.max(0), r.3, r.4)).unwrap_or((0, 0, 1920, 1080));
            let (w, h) = ((right - left) as usize, (bottom - top) as usize);
            let px = self.grab((left, top), (w, h))?;
            let b = bounds(&px, w, h, (self.middle.0 - left, self.middle.1 - top)).ok_or_else(|| anyhow::anyhow!("The Paint canvas is not fully visible"))?;
            self.origin = (left + b[0], top + b[1]);
            self.size = ((b[2] - b[0] + 1) as usize, (b[3] - b[1] + 1) as usize);
            self.corner()?;
            *PLACED.lock() = self.frame.map(|f| (f, self.origin, self.size));
        }
        self.strip = self.origin;
        let seen = self.grab(self.origin, self.size)?;
        Ok((self.size.0, self.size.1, seen))
    }

    fn settle(&mut self, at: &[Pt], want: Rgb) -> Result<bool> {
        for _ in 0..200 {
            if (self.stop)() { bail!("Cancelled by user"); }
            if at.iter().any(|p| self.shows(*p, want)) { return Ok(true); }
            self.wait(12);
        }
        Ok(false)
    }

    fn rest(&mut self) -> Result<bool> {
        if !self.hand.as_ref().is_some_and(|h| h.paused()) { return Ok(false); }
        // Entre deux traits, aucun bouton n'est enfoncé : la souris est déjà libre.
        if (self.stop)() || !self.hand.as_ref().is_none_or(|h| h.go_on(|| ())) { bail!("Cancelled by user"); }
        self.front()?;
        self.steady()?;
        self.current = None;
        Ok(true)
    }
    fn tell(&mut self, part: f32, left: u64, finishing: bool) { (self.told)(part, left, finishing); }

    fn palette(&mut self, colors: &[Rgb], cell: usize) -> Result<()> {
        let w = colors.len() * cell;
        let rgba: Vec<u8> = strip_image(colors, cell).iter().flat_map(|c| [c[0], c[1], c[2], 255]).collect();
        buadive_cursor::clipboard_write_image_rgba(w, cell, rgba)?;
        buadive_cursor::send_hotkey("ctrl+v")?;
        std::thread::sleep(std::time::Duration::from_millis(600));
        // Changer d'outil pose la bande sur la toile.
        self.current = None;
        self.tool(Tool::Pencil)?;
        std::thread::sleep(std::time::Duration::from_millis(350));
        let area = (self.size.0, self.size.1);
        let px = self.grab(self.origin, area)?;
        let fits = |x: usize, y: usize| colors.iter().enumerate().all(|(i, c)| far(px[(y + cell / 2) * area.0 + x + i * cell + cell / 2], *c) < 400);
        for y in 0..area.1.saturating_sub(cell).min(200) { for x in 0..=area.0.saturating_sub(w).min(200) {
            if fits(x, y) {
                // Première position qui convient : reculer au centre des cases.
                let mut right = x;
                while right < x + cell && fits(right, y) { right += 1; }
                let mut low = y;
                while low < y + cell && fits(x, low) { low += 1; }
                self.strip = (self.origin.0 + ((x + right - 1) / 2) as i32, self.origin.1 + ((y + low - 1) / 2) as i32);
                ensure!((self.strip.1 - self.origin.1) <= 3 && (self.strip.0 - self.origin.0).abs() <= 3, "The palette landed inside the canvas. Set the Paint zoom to 100% and scroll to the top left.");
                return Ok(());
            }
        }}
        bail!("The palette is not visible in Paint. Set the zoom to 100 %, then retry.")
    }

    fn tool(&mut self, tool: Tool) -> Result<()> {
        if self.current == Some(tool) { return Ok(()); }
        let at = self.tools[match tool { Tool::Pencil => 0, Tool::Fill => 1, Tool::Picker => 2 }];
        buadive_cursor::tap(at.0, at.1)?;
        std::thread::sleep(std::time::Duration::from_millis(45));
        self.current = Some(tool);
        Ok(())
    }

    fn pick(&mut self, p: Pt, want: Rgb) -> Result<()> {
        let mut seen = want;
        for turn in 0..4u64 {
            self.steady()?;
            self.current = None;
            self.tool(Tool::Picker)?;
            std::thread::sleep(std::time::Duration::from_millis(turn * 60));
            // Un geste en retard a pu tacher la case : viser juste à côté au coup suivant.
            let (dx, dy) = ASIDE[turn as usize];
            self.dot((p.0 + dx, p.1 + dy))?;
            let Some(w) = self.well else { return Ok(()) };
            // Attend que les gestes précédents soient finis et que la pastille change.
            // Paint peut avoir plusieurs secondes de retard sur la souris.
            for _ in 0..100 {
                if (self.stop)() { bail!("Cancelled by user"); }
                std::thread::sleep(std::time::Duration::from_millis(25));
                seen = self.grab((w.0 - 1, w.1 - 1), (3, 3))?[4];
                if far(seen, want) < 60 { return Ok(()); }
            }
        }
        bail!("Paint did not take the right colour (wanted {want:?}, got {seen:?})")
    }

    fn dot(&mut self, p: Pt) -> Result<()> {
        let at = self.screen(p);
        buadive_cursor::tap(at.0, at.1)?;
        std::thread::sleep(std::time::Duration::from_millis(match self.current { Some(Tool::Picker) => 45, Some(Tool::Fill) => 14, _ => 4 }));
        // La pipette rend la main à l'outil d'avant.
        if self.current == Some(Tool::Picker) { self.current = None; }
        Ok(())
    }

    fn pour(&mut self, at: Pt, want: Rgb, wait: bool) -> Result<()> {
        self.dot(at)?;
        self.last = Some((at, want));
        if wait {
            let mut pace = std::mem::take(&mut self.pace);
            pace.follow(&mut || self.shows(at, want), &mut |ms| { std::thread::sleep(std::time::Duration::from_millis(ms)); !(self.stop)() });
            self.pace = pace;
        }
        Ok(())
    }

    fn stroke(&mut self, path: &[Pt]) -> Result<()> {
        (self.inked)();
        let path: Vec<Pt> = path.iter().map(|p| self.screen(*p)).collect();
        buadive_cursor::trace(&path)
    }

    fn dots(&mut self, at: &[Pt]) -> Result<()> {
        (self.inked)();
        for p in at { let q = self.screen(*p); buadive_cursor::tap(q.0, q.1)?; }
        std::thread::sleep(std::time::Duration::from_millis(12));
        Ok(())
    }

    fn look(&mut self) -> Result<Vec<Rgb>> {
        // Attend que Paint ait rattrapé son retard : le dernier remplissage est visible...
        let mut caught_up = false;
        if let Some((at, want)) = self.last.take() {
            for _ in 0..150 {
                if (self.stop)() { bail!("Cancelled by user"); }
                if self.shows(at, want) { caught_up = true; break; }
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(if caught_up { 250 } else { 700 }));
        self.steady()?;
        // ... et l'image ne bouge plus. Deux fois de suite dans le doute.
        let mut last = self.grab(self.origin, self.size)?;
        let mut same = 0;
        for _ in 0..30 {
            if (self.stop)() { bail!("Cancelled by user"); }
            std::thread::sleep(std::time::Duration::from_millis(500));
            let next = self.grab(self.origin, self.size)?;
            same = if next == last { same + 1 } else { 0 };
            last = next;
            if same >= if caught_up { 1 } else { 2 } { break; }
        }
        Ok(last)
    }

    fn cancelled(&self) -> bool { (self.stop)() }
}

/// Fausses toiles notées, réutilisables pour mesurer un progrès.
#[cfg(test)]
pub mod bench {
    use super::*;

    /// Faux Paint : crayon d'un pixel, pot de peinture à tolérance nulle, pipette.
    pub struct Fake { pub w: usize, pub h: usize, pub px: Vec<Rgb>, pub tool: Tool, pub color: Rgb, pub points: usize, pub blanks: usize }
    impl Fake { pub fn new(w: usize, h: usize) -> Self { Self { w, h, px: vec![[255; 3]; w * h], tool: Tool::Pencil, color: [0; 3], points: 0, blanks: 0 } } }
    impl Easel for Fake {
        fn blank(&mut self) -> Result<(usize, usize)> { self.blanks += 1; self.px.fill([255; 3]); Ok((self.w, self.h)) }
        fn palette(&mut self, colors: &[Rgb], cell: usize) -> Result<()> {
            let wide = colors.len() * cell;
            for (i, c) in strip_image(colors, cell).into_iter().enumerate() { self.px[i / wide * self.w + i % wide] = c; }
            Ok(())
        }
        fn tool(&mut self, t: Tool) -> Result<()> { self.tool = t; Ok(()) }
        fn dot(&mut self, p: Pt) -> Result<()> {
            let i = p.1 as usize * self.w + p.0 as usize;
            match self.tool {
                Tool::Picker => self.color = self.px[i],
                Tool::Pencil => self.px[i] = self.color,
                Tool::Fill => {
                    let old = self.px[i];
                    if old == self.color { return Ok(()); }
                    let mut stack = vec![i];
                    while let Some(q) = stack.pop() {
                        if self.px[q] != old { continue; }
                        self.px[q] = self.color;
                        if q % self.w > 0 { stack.push(q - 1); }
                        if q % self.w + 1 < self.w { stack.push(q + 1); }
                        if q >= self.w { stack.push(q - self.w); }
                        if q + self.w < self.px.len() { stack.push(q + self.w); }
                    }
                }
            }
            Ok(())
        }
        fn stroke(&mut self, path: &[Pt]) -> Result<()> {
            self.points += path.len();
            for s in path.windows(2) { let c = self.color; let (w, px) = (self.w, &mut self.px); line(s[0], s[1], |p| px[p.1 as usize * w + p.0 as usize] = c); }
            Ok(())
        }
        fn dots(&mut self, at: &[Pt]) -> Result<()> { for p in at { self.dot(*p)?; } Ok(()) }
        fn open(&mut self) -> Result<(usize, usize, Vec<Rgb>)> { Ok((self.w, self.h, self.px.clone())) }
        fn look(&mut self) -> Result<Vec<Rgb>> { Ok(self.px.clone()) }
        fn cancelled(&self) -> bool { false }
    }

    /// Un Paint comme celui de l'utilisateur : il saute des sommets quand la souris va vite, il a du retard, et le temps compte pour de vrai.
    /// Réglé sur sa trace : 180 traits prévus, 3 216 faits, 3 regards, 171 s, 95 % (smiley) ; 4 123 traits, 163 s, 98 % (renard).
    pub struct Rough { pub paint: Fake, pub ms: f64, busy: f64, seed: u64, pub lose: f64, vertex: f64, fill: f64,
        pub looks: Vec<(f64, usize, usize, usize)>, pub moves: usize, pub hidden: usize, pub taps: usize, pub shots: Vec<Vec<Rgb>>, pub stop_at: f64, pub rests: Vec<f64>, pub told: Vec<(f64, f32, u64, bool)> }
    impl Rough {
        pub fn new(w: usize, h: usize, lose: f64) -> Self { Self { paint: Fake::new(w, h), ms: 0., busy: 0., seed: 7, lose, vertex: ROUGH.0, fill: ROUGH.1, looks: vec![], moves: 0, hidden: 0, taps: 0, shots: vec![], stop_at: f64::MAX, rests: vec![], told: vec![] } }
        fn chance(&mut self) -> f64 { self.seed ^= self.seed << 13; self.seed ^= self.seed >> 7; self.seed ^= self.seed << 17; (self.seed >> 11) as f64 / (1u64 << 53) as f64 }
        /// Le travail de Paint se met à la suite de ce qu'il a déjà en retard.
        fn owe(&mut self, cost: f64) { self.busy = self.busy.max(self.ms) + cost; }
        fn wait_for_it(&mut self, step: f64) { while self.busy > self.ms { self.ms += step; } }
    }
    /// Coût d'un sommet, d'un remplissage et d'un trait dans Paint, en ms. Avec eux, l'ancien moteur fait ici 3 382 traits, 167 remplissages,
    /// 3 regards et environ 150 s pour le smiley ; chez l'utilisateur : 3 216, 172, 3 et 170 s.
    const ROUGH: (f64, f64, f64) = (1.2, 8., 12.);
    impl Easel for Rough {
        fn blank(&mut self) -> Result<(usize, usize)> { self.ms += 380.; self.paint.blank() }
        fn open(&mut self) -> Result<(usize, usize, Vec<Rgb>)> { self.ms += 250.; self.paint.open() }
        fn palette(&mut self, c: &[Rgb], cell: usize) -> Result<()> { self.ms += 450.; self.paint.palette(c, cell) }
        fn tool(&mut self, t: Tool) -> Result<()> { if self.paint.tool != t { self.ms += TEMPO as f64; } self.paint.tool(t) }
        fn pick(&mut self, at: Pt, want: Rgb) -> Result<()> { self.wait_for_it(12.); self.ms += TEMPO as f64 + 5. + 36.; self.paint.tool(Tool::Picker)?; self.paint.dot(at)?; if self.paint.color != want { self.ms += 2_500.; self.paint.color = want; } Ok(()) }
        fn dot(&mut self, p: Pt) -> Result<()> { let fill = self.paint.tool == Tool::Fill; self.taps += 1; self.ms += if fill { 14. } else { 4. }; if !fill { self.owe(self.vertex); return self.paint.dot(p); } let before = self.paint.px.clone(); self.paint.dot(p)?; let n = before.iter().zip(&self.paint.px).filter(|(a, b)| a != b).count(); self.owe(self.fill + n as f64 / 25_000.); Ok(()) }
        fn stroke(&mut self, l: &[Pt]) -> Result<()> {
            self.ms += 6.5 + (l.len().saturating_sub(1)).div_ceil(12) as f64 * 6.3;
            self.owe(ROUGH.2 + l.len() as f64 * self.vertex);
            let kept: Vec<Pt> = l.iter().enumerate().filter(|(i, _)| *i == 0 || *i + 1 == l.len() || self.chance() >= self.lose).map(|(_, p)| *p).collect();
            let (w, c) = (self.paint.w, self.paint.color);
            let mut shows = false;
            for s in kept.windows(2) { line(s[0], s[1], |p| shows |= far(self.paint.px[p.1 as usize * w + p.0 as usize], c) >= 1_200); }
            self.moves += 1; self.hidden += !shows as usize;
            self.paint.stroke(&kept)
        }
        fn dots(&mut self, at: &[Pt]) -> Result<()> { self.taps += at.len(); self.ms += 12. + at.len() as f64 * 0.3; self.owe(at.len() as f64 * self.vertex); for p in at { self.paint.dot(*p)?; } Ok(()) }
        fn now(&self) -> u64 { self.ms as u64 }
        fn settle(&mut self, at: &[Pt], want: Rgb) -> Result<bool> {
            self.wait_for_it(12.);
            let ok = at.iter().any(|p| near(self.paint.px[p.1 as usize * self.paint.w + p.0 as usize], want));
            if !ok { self.ms += 2_400.; }
            Ok(ok)
        }
        fn look(&mut self) -> Result<Vec<Rgb>> { self.wait_for_it(40.); self.looks.push((self.ms, self.moves, self.hidden, self.taps)); self.shots.push(self.paint.px.clone()); self.ms += 230.; Ok(self.paint.px.clone()) }
        fn cancelled(&self) -> bool { self.ms >= self.stop_at }
        fn rest(&mut self) -> Result<bool> {
            if self.rests.first().is_none_or(|t| self.ms < *t) { return Ok(false); }
            self.rests.remove(0);
            // Pendant la question, l'utilisateur ou l'assistant a pu prendre une autre couleur et un autre outil.
            (self.paint.color, self.paint.tool) = ([1, 2, 3], Tool::Picker);
            self.ms += 6_000.;
            Ok(true)
        }
        fn tell(&mut self, part: f32, left: u64, finishing: bool) { self.told.push((self.ms, part, left, finishing)); }
    }
    pub fn model(name: &str) -> String { std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../training/dessins").join(format!("{name}.svg"))).unwrap() }
    #[cfg(test)]
    pub fn save(path: &str, w: usize, px: &[Rgb]) {
        let mut p = resvg::tiny_skia::Pixmap::new(w as u32, (px.len() / w) as u32).unwrap();
        for (d, s) in p.data_mut().chunks_exact_mut(4).zip(px) { d[..3].copy_from_slice(s); d[3] = 255; }
        p.save_png(path).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::bench::{Rough, model, save};

    use super::bench::Fake;

    /// Paint comme sur un vrai PC chargé : les boutons répondent tout de suite, la toile a du retard.
    /// Un geste en attente s'exécute avec l'outil et la couleur du moment où il est traité.
    struct Lagging { paint: Fake, queue: std::collections::VecDeque<(u64, Move)>, now: u64, busy: u64, cost: u64, barrier: bool, lose: usize, sent: usize, tool: Tool }
    enum Move { Dot(Pt), Line(Vec<Pt>) }
    impl Lagging {
        fn new(w: usize, h: usize, cost: u64, barrier: bool) -> Self {
            Self { paint: Fake::new(w, h), queue: Default::default(), now: 0, busy: 0, cost, barrier, lose: usize::MAX, sent: 0, tool: Tool::Pencil }
        }
        fn send(&mut self, m: Move, ms: u64) { self.sent += 1; if self.sent % self.lose != 0 { self.queue.push_back((self.now, m)); } self.pass(ms); }
        fn pass(&mut self, ms: u64) {
            self.now += ms;
            while self.queue.front().is_some_and(|(sent, _)| self.busy.max(*sent) + self.cost <= self.now) {
                self.busy = self.busy.max(self.queue[0].0) + self.cost;
                self.paint.tool = self.tool;
                match self.queue.pop_front().unwrap().1 { Move::Dot(p) => { self.paint.dot(p).unwrap(); if self.tool == Tool::Picker { self.tool = Tool::Pencil; } } Move::Line(l) => if self.tool == Tool::Pencil { self.paint.stroke(&l).unwrap() } }
            }
        }
    }
    impl Easel for Lagging {
        fn now(&self) -> u64 { self.now }
        fn blank(&mut self) -> Result<(usize, usize)> { self.paint.blank() }
        fn open(&mut self) -> Result<(usize, usize, Vec<Rgb>)> { self.paint.open() }
        fn palette(&mut self, c: &[Rgb], cell: usize) -> Result<()> { self.paint.palette(c, cell) }
        fn tool(&mut self, t: Tool) -> Result<()> { self.tool = t; self.pass(45); Ok(()) }
        fn dot(&mut self, p: Pt) -> Result<()> { self.send(Move::Dot(p), 14); Ok(()) }
        fn stroke(&mut self, l: &[Pt]) -> Result<()> { self.send(Move::Line(l.to_vec()), 6 + l.len() as u64 / 2); Ok(()) }
        fn dots(&mut self, at: &[Pt]) -> Result<()> { for p in at { self.send(Move::Dot(*p), 1); } Ok(()) }
        fn pick(&mut self, at: Pt, want: Rgb) -> Result<()> {
            for (dx, dy) in ASIDE {
                self.tool(Tool::Picker)?;
                self.dot((at.0 + dx, at.1 + dy))?;
                for _ in 0..100 { if near(self.paint.color, want) { return Ok(()); } self.pass(25); }
            }
            bail!("never picked {want:?} at {at:?}, got {:?}, there {:?}, queue {}, tool {:?}", self.paint.color, self.paint.px[at.1 as usize * self.paint.w + at.0 as usize], self.queue.len(), self.tool)
        }
        fn settle(&mut self, at: &[Pt], want: Rgb) -> Result<bool> {
            if !self.barrier { return Ok(true); }
            for _ in 0..200 { if at.iter().any(|at| near(self.paint.px[at.1 as usize * self.paint.w + at.0 as usize], want)) { return Ok(true); } self.pass(12); }
            Ok(false)
        }
        fn look(&mut self) -> Result<Vec<Rgb>> { while !self.queue.is_empty() { self.pass(20); } Ok(self.paint.px.clone()) }
        fn cancelled(&self) -> bool { false }
    }

    /// `PERTE=0.05 cargo test ou_passe_le_temps -- --ignored --nocapture`
    #[test]
    #[ignore = "mesure"]
    fn ou_passe_le_temps() {
        let lose = std::env::var("PERTE").ok().and_then(|v| v.parse().ok()).unwrap_or(0.04);
        for name in std::env::var("DESSINS").unwrap_or("smiley renard_lune renard_aurore".into()).split(' ') {
            let mut e = Rough::new(1600, 820, lose);
            let rich = std::env::var("RICHE").is_ok();
            let r = paint_with(&mut e, if rich { 56 } else { 48 }, rich.then_some(BEST), |w, h| crate::svg::pixels(&model(name), w, h)).unwrap();
            println!("{name} perte {lose} : {} couleurs, {} traits, {} remplissages, {} regards, {:.0} s, {:.1} %, {} sommets, {} touches, {} en retard", r.colors, r.strokes, r.fills, r.passes, e.ms / 1000., r.match_percent, e.paint.points, e.taps, r.late);
            for l in &e.looks { println!("   regard a {:.0} s : {} traits dont {} invisibles, {} touches", l.0 / 1000., l.1, l.2, l.3); }
            if let Ok(o) = std::env::var("BANC_OUT") { for (k, s) in e.shots.iter().enumerate() { save(&format!("{o}/{name}-{k}.png"), 1600, s); } save(&format!("{o}/{name}-fin.png"), 1600, &e.paint.px); }
        }
    }

    /// Un échiquier, un visage et un fond dégradé : ce que l'utilisateur a demandé pour de vrai.
    fn chess_and_smiley() -> String {
        let mut s = String::from("<svg viewBox='0 0 1600 900'><defs><linearGradient id='g' x1='0' y1='0' x2='1' y2='1'><stop offset='0' stop-color='#2b1055'/><stop offset='.5' stop-color='#7597de'/><stop offset='1' stop-color='#ffd6a5'/></linearGradient><radialGradient id='f'><stop offset='0' stop-color='#fff3a0'/><stop offset='1' stop-color='#f2a900'/></radialGradient></defs><rect width='1600' height='900' fill='url(#g)'/><g id='echiquier'><rect x='90' y='130' width='660' height='660' fill='#5a3418'/>");
        for r in 0..8 { for c in 0..8 { s += &format!("<rect x='{}' y='{}' width='76' height='76' fill='{}'/>", 116 + c * 76, 156 + r * 76, if (r + c) % 2 == 0 { "#f0d9b5" } else { "#8a5a34" }); } }
        for (c, r, f) in [(0, 0, "#1b1b1f"), (3, 1, "#1b1b1f"), (5, 2, "#c0392b"), (2, 6, "#fafafa"), (6, 7, "#fafafa")] { s += &format!("<circle cx='{}' cy='{}' r='24' fill='{f}'/>", 154 + c * 76, 194 + r * 76); }
        s += "</g><g id='smiley'><ellipse cx='1180' cy='800' rx='230' ry='26' fill='#3a2a55'/><circle cx='1180' cy='470' r='280' fill='url(#f)'/><ellipse cx='1080' cy='340' rx='70' ry='34' fill='#fffbe0'/><circle cx='1080' cy='420' r='34' fill='#2a1a10'/><circle cx='1280' cy='420' r='34' fill='#2a1a10'/><path d='M1020 540Q1180 720 1340 540Q1180 640 1020 540Z' fill='#7a1f1f'/></g></svg>";
        s
    }

    /// Le banc d'essai du dessin : un score par nombre de couleurs, avec et sans attente entre deux couleurs.
    #[test]
    fn a_busy_paint_keeps_every_colour_right() {
        let svg = chess_and_smiley();
        for count in [28, 41, 56] {
            let mut scores = Vec::new();
            for barrier in [false, true] {
                let mut e = Lagging::new(1600, 860, 24, barrier);
                let r = paint(&mut e, count, |w, h| crate::svg::pixels(&svg, w, h)).unwrap_or_else(|e| { println!("{e}"); Report::default() });
                println!("{count} couleurs demandées, attente {barrier} : fidèle à {:.1} %, {} passes, {} remplissages, {} s simulées", r.match_percent, r.passes, r.fills, e.now / 1000);
                scores.push(r.match_percent);
            }
            assert!(scores[1] > 98.5, "{count}: {scores:?}");
        }
    }

    #[test]
    fn lost_clicks_and_wrong_colours_are_repaired_on_the_spot() {
        let mut e = Lagging::new(1600, 860, 10, true);
        e.lose = 9;
        let r = paint(&mut e, 40, |w, h| crate::svg::pixels(&chess_and_smiley(), w, h)).unwrap();
        if let Ok(o) = std::env::var("PAINT_OUT") {
            let mut p = resvg::tiny_skia::Pixmap::new(1600, 860).unwrap();
            for (i, d) in p.data_mut().chunks_exact_mut(4).enumerate() { let c = if !r.wrong.is_empty() && r.wrong[i] && i % 3 == 0 { [255, 0, 0] } else { e.paint.px[i] }; d[..3].copy_from_slice(&c); d[3] = 255; }
            p.save_png(o).unwrap();
        }
        println!("un geste sur neuf perdu : {:.1} %, {} passes", r.match_percent, r.passes);
        assert!(r.match_percent > 97., "{}", r.match_percent);
    }

    #[test]
    fn the_canvas_is_found_without_being_empty() {
        let (w, h) = (900, 700);
        let mut px = vec![[240, 240, 240]; w * h];
        for y in 90..650 { for x in 60..860 { px[y * w + x] = if (x / 40 + y / 40) % 2 == 0 { [20, 60, 120] } else { [255; 3] }; } }
        assert_eq!(bounds(&px, w, h, (450, 350)), Some([60, 90, 859, 649]));
        assert_eq!(bounds(&vec![[1; 3]; w * h], w, h, (450, 350)), None);
    }

    /// Paint lent : les clics attendent leur tour, et l'écran n'est redessiné que quand la file est vide.
    struct Slow {
        paint: Fake, queue: std::collections::VecDeque<(u64, Pt, Rgb)>, shown: Vec<Rgb>, now: u64, busy: u64, cost: u64, pace: Pace,
        blanks: usize, palettes: usize, asked: usize, seen: usize, poured: usize, lose: usize,
    }
    impl Slow {
        fn new(cost: u64) -> Self {
            let (w, h) = (400, 310);
            Self { paint: Fake::new(w, h), queue: Default::default(), shown: vec![[0; 3]; w * h], now: 0, busy: 0, cost,
                pace: Default::default(), blanks: 0, palettes: 0, asked: 0, seen: 0, poured: 0, lose: usize::MAX }
        }
        fn sleep(&mut self, ms: u64) {
            self.now += ms;
            while let Some((sent, p, c)) = self.queue.front().copied() {
                let end = self.busy.max(sent) + self.cost;
                if end > self.now { return; }
                self.busy = end;
                self.queue.pop_front();
                (self.paint.tool, self.paint.color) = (Tool::Fill, c);
                self.paint.dot(p).unwrap();
            }
            self.shown.clone_from(&self.paint.px);
        }
        fn drain(&mut self) { while !self.queue.is_empty() { self.sleep(20); } self.sleep(0); }
        fn draw(&mut self) -> Report { paint(self, 24, |w, h| crate::svg::pixels(SCENE, w, h)).unwrap() }
    }
    impl Easel for Slow {
        fn blank(&mut self) -> Result<(usize, usize)> { self.blanks += 1; self.paint.blank() }
        fn palette(&mut self, c: &[Rgb], cell: usize) -> Result<()> { self.palettes += 1; self.paint.palette(c, cell) }
        fn tool(&mut self, t: Tool) -> Result<()> { self.drain(); self.paint.tool(t) }
        fn dot(&mut self, p: Pt) -> Result<()> { self.drain(); self.paint.dot(p) }
        fn stroke(&mut self, path: &[Pt]) -> Result<()> { self.paint.stroke(path) }
        fn dots(&mut self, at: &[Pt]) -> Result<()> { self.paint.dots(at) }
        fn pour(&mut self, at: Pt, want: Rgb, wait: bool) -> Result<()> {
            self.poured += 1;
            // Un clic de temps en temps se perd.
            if self.poured % self.lose != 0 { self.queue.push_back((self.now, at, want)); }
            self.sleep(14);
            if wait {
                self.asked += 1;
                let mut pace = std::mem::take(&mut self.pace);
                let i = at.1 as usize * self.paint.w + at.0 as usize;
                let me = std::cell::RefCell::new(&mut *self);
                let seen = pace.follow(&mut || me.borrow().shown[i] == want, &mut |ms| { me.borrow_mut().sleep(ms); true });
                self.pace = pace;
                self.seen += seen as usize;
            }
            Ok(())
        }
        fn open(&mut self) -> Result<(usize, usize, Vec<Rgb>)> { self.paint.open() }
        fn settle(&mut self, at: &[Pt], want: Rgb) -> Result<bool> { self.drain(); let at = at[0]; Ok(self.paint.px[at.1 as usize * self.paint.w + at.0 as usize] == want) }
        fn look(&mut self) -> Result<Vec<Rgb>> { self.drain(); Ok(self.shown.clone()) }
        fn cancelled(&self) -> bool { false }
    }
    const SCENE: &str = "<svg viewBox='0 0 400 300'><defs><linearGradient id='g' x1='0' y1='0' x2='0' y2='1'><stop offset='0' stop-color='#2060c0'/><stop offset='1' stop-color='#f0c090'/></linearGradient></defs><rect width='400' height='300' fill='url(#g)'/><circle cx='200' cy='150' r='70' fill='#fff'/><g fill='#c0392b'><circle cx='60' cy='60' r='12'/><circle cx='100' cy='60' r='12'/><circle cx='140' cy='60' r='12'/><circle cx='300' cy='60' r='12'/><circle cx='340' cy='60' r='12'/><circle cx='340' cy='120' r='12'/></g><path d='M20 280L120 90L160 290Z' fill='#333'/></svg>";

    #[test]
    fn colours_appear_block_by_block_within_a_small_budget() {
        for cost in [5, 40, 120] {
            let mut slow = Slow::new(cost);
            let r = slow.draw();
            println!("{cost} ms par remplissage : {} pauses, {} couleurs vues, {} ms", slow.asked, slow.seen, slow.pace.spent);
            assert!(slow.asked >= 5 && slow.asked <= r.colors, "one pause per large colour at most: {}", slow.asked);
            assert!(slow.pace.spent <= Pace::BUDGET + Pace::STEP, "{} ms", slow.pace.spent);
            if cost < 100 { assert_eq!(slow.seen, slow.asked, "{cost} ms: a colour did not show before the next one"); }
            assert!(r.match_percent > 99., "{}", r.match_percent);
        }
    }

    #[test]
    fn repairs_fill_missed_spots_without_erasing_or_replaying() {
        let mut slow = Slow::new(20);
        slow.lose = 5;
        let r = slow.draw();
        assert!(r.match_percent > 97., "{}", r.match_percent);
        assert_eq!((slow.blanks, slow.palettes), (1, 1));
    }

    #[test]
    fn a_colour_that_never_shows_cannot_slow_the_drawing_much() {
        let (mut pace, mut spent) = (Pace::default(), 0);
        for _ in 0..500 { assert!(!pace.follow(&mut || false, &mut |ms| { spent += ms; true })); }
        assert!(spent <= Pace::BUDGET + Pace::STEP, "{spent}");
        assert!(!Pace::default().follow(&mut || false, &mut |_| false), "stop is obeyed");
    }

    fn try_svg(svg: &str, w: usize, h: usize, count: usize) -> (Report, Fake) {
        let mut f = Fake::new(w, h);
        let r = paint(&mut f, count, |w, h| crate::svg::pixels(svg, w, h)).unwrap();
        (r, f)
    }

    #[test]
    fn paints_shapes_exactly_with_pencil_and_bucket() {
        let svg = "<svg viewBox='0 0 400 300'><rect width='400' height='300' fill='#7ec0ee'/><rect y='200' width='400' height='100' fill='#4a8f3c'/><circle cx='200' cy='150' r='70' fill='#fff'/><circle cx='200' cy='150' r='30' fill='#c0392b'/><path d='M20 280L120 90L160 290Z' fill='#333'/></svg>";
        let (r, f) = try_svg(svg, 400, 310, 12);
        assert!(r.match_percent > 99., "{}", r.match_percent);
        assert!(f.px.iter().all(|p| *p != [255; 3]), "nothing left blank");
    }

    /// Le banc du dessin : chaque modèle de training/dessins, avec et sans pinceau, et plusieurs nombres de couleurs.
    /// `scripts/banc.sh dessin` ; BANC_OUT=dossier garde les images pour les regarder.
    #[test]
    #[ignore = "banc d'essai, long"]
    fn banc_dessin() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../training/dessins");
        let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "svg")).collect();
        files.sort();
        let out = std::env::var("BANC_OUT").ok();
        println!("{:<10} {:>8} {:>8} {:>7} {:>7} {:>8} {:>9} {:>9} {:>8}", "modèle", "pinceau", "couleurs", "traits", "points", "versées", "fidèle", "écart", "simulé");
        for f in files {
            let svg = std::fs::read_to_string(&f).unwrap();
            let name = f.file_stem().unwrap().to_string_lossy().to_string();
            let mut tries = vec![("net", None, 48), ("choisi", Some(BEST), 48), ("choisi", Some(BEST), 56), ("choisi", Some(BEST), 72)];
            if std::env::var("BANC_REGLAGES").is_ok() {
                for grain in [10., 12., 16.] { for (length, force) in [(30, 0.45), (44, 0.45), (44, 0.6)] { tries.push(("essai", Some(Brush { grain, length, force, crumbs: 140 }), 48)); } }
            }
            for (label, brush, count) in tries {
                let (w, h) = (1600, 860);
                let px = crate::svg::pixels(&svg, w, h - CELL).unwrap();
                let g = goal_with(&px, w, h - CELL, count, brush);
                let mut want = vec![g.want[0]; w * CELL];
                want.extend(&g.want);
                let mut e = Lagging::new(w, h, 6, true);
                let r = work(&mut e, &Goal { w, h, palette: g.palette, want }, vec![[255; 3]; w * h], true).unwrap();
                // L'écart entre le modèle et la toile, à hauteur d'œil : moyennes sur des carrés de 12 pixels.
                let (mut gap, mut n) = (0f64, 0f64);
                for by in (CELL..h - 12).step_by(12) { for bx in (0..w - 12).step_by(12) {
                    let mean = |at: &dyn Fn(usize, usize) -> Rgb| { let mut s = [0f64; 3]; for y in by..by + 12 { for x in bx..bx + 12 { let p = at(x, y); for c in 0..3 { s[c] += p[c] as f64 / 144.; } } } s };
                    let (a, b) = (mean(&|x, y| px[(y - CELL) * w + x]), mean(&|x, y| e.paint.px[y * w + x]));
                    gap += (0..3).map(|c| (a[c] - b[c]).abs()).sum::<f64>() / 3.; n += 1.;
                } }
                println!("{name:<10} {:>8} {:>8} {:>7} {:>7} {:>8} {:>8.1}% {:>9.2} {:>6.1} s  {}", label, r.colors, r.strokes, e.paint.points, r.fills, r.match_percent, gap / n, e.now as f64 / 1000., brush.map(|b| format!("{} {} {} {}", b.grain, b.length, b.force, b.crumbs)).unwrap_or_default());
                if let Some(o) = &out {
                    let mut p = resvg::tiny_skia::Pixmap::new(w as u32, h as u32).unwrap();
                    for (d, s) in p.data_mut().chunks_exact_mut(4).zip(&e.paint.px) { d[..3].copy_from_slice(s); d[3] = 255; }
                    p.save_png(format!("{o}/{name}-{label}-{}-{count}.png", brush.map(|b| format!("{}_{}_{}_{}", b.grain, b.length, b.force, b.crumbs)).unwrap_or_default())).unwrap();
                }
            }
        }
    }

    /// Contrôle visuel : SVG_IN et PAINT_OUT.
    #[test]
    fn preview() {
        let (Ok(i), Ok(o)) = (std::env::var("SVG_IN"), std::env::var("PAINT_OUT")) else { return };
        for count in [32, 56] {
            let t = std::time::Instant::now();
            let (r, f) = try_svg(&std::fs::read_to_string(&i).unwrap(), 1600, 860, count);
            println!("{} couleurs, {} traits ({} points), {} remplissages, fidele a {:.1} %, calcul {} ms", r.colors, r.strokes, f.points, r.fills, r.match_percent, t.elapsed().as_millis());
            let mut p = resvg::tiny_skia::Pixmap::new(1600, 860).unwrap();
            for (d, s) in p.data_mut().chunks_exact_mut(4).zip(&f.px) { d[..3].copy_from_slice(s); d[3] = 255; }
            p.save_png(format!("{o}{count}.png")).unwrap();
        }
    }
}
