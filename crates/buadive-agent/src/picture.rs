//! Ce qu'il y a sur la toile : les parties du dessin, la place libre, et comment changer une partie sans toucher au reste.
use crate::paint::{CELL, KEEP, Report};
use crate::svg;
use anyhow::{Result, anyhow, bail, ensure};
use buadive_core::french::fold;

type Rgb = [u8; 3];
/// x, y, largeur, hauteur, en pixels de la toile.
pub type Area = (usize, usize, usize, usize);

#[derive(Clone)]
pub struct Layer { pub name: String, pub svg: String, pub area: Area, /// L'image entière, recadrée pour remplir la toile.
    pub main: bool }

/// Le dernier dessin de Sky, tel qu'il était à la fin.
#[derive(Clone)]
pub struct Picture { pub window: isize, pub w: usize, pub h: usize, /// Dessin d'origine que Sky n'a pas fait.
    pub base: Option<Vec<Rgb>>, pub layers: Vec<Layer>, pub last: Vec<Rgb>, /// Faux dès le premier trait, vrai quand tout est posé : un dessin interrompu se reprend, il ne se recommence pas.
    pub done: bool, /// Réglages du dessin, pour le finir avec les mêmes couleurs.
    pub made: (usize, bool), /// Retouche commencée : les pixels qu'elle devait changer.
    pub pending: Option<std::sync::Arc<Vec<bool>>> }

pub static NOW: parking_lot::Mutex<Option<Picture>> = parking_lot::Mutex::new(None);

/// Au repos : un dessin dont la fenêtre est fermée ne se retouchera plus (jusqu'à 5 Mo rendus).
pub fn forget_closed(open: impl Fn(isize) -> bool) {
    let mut now = NOW.lock();
    if now.as_ref().is_some_and(|p| !open(p.window)) { *now = None; }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode { New, Add, Replace, /// Le même dessin en mieux : seules les parties envoyées changent.
    Improve }

pub struct Edit { pub mode: Mode, pub name: String, pub svg: String, /// Partie à refaire, ou voisine de l'ajout.
    pub part: String, pub side: String, /// Pour mille de la toile : x0, y0, x1, y1.
    pub spot: Option<[f32; 4]> }

pub struct Part { pub name: String, pub mask: Vec<bool>, pub area: Area }

/// Une retouche prête : la toile voulue, les pixels qui ont le droit de changer, et l'image qui en résulte.
pub struct Planned { pub target: Vec<Rgb>, pub mask: Vec<bool>, pub after: Picture }

fn frame(mask: &[bool], w: usize) -> Option<Area> {
    let (mut a, mut b, mut c, mut d) = (usize::MAX, usize::MAX, 0, 0);
    for (i, _) in mask.iter().enumerate().filter(|(_, m)| **m) { let (x, y) = (i % w, i / w); a = a.min(x); b = b.min(y); c = c.max(x); d = d.max(y); }
    (a != usize::MAX).then(|| (a, b, c - a + 1, d - b + 1))
}

impl Picture {
    /// Le dessin neuf occupe toute la toile sous la bande du haut.
    pub fn fresh(window: isize, name: &str, svg: &str, w: usize, h: usize) -> Self {
        Self { window, w, h, base: None, layers: vec![Layer { name: name.into(), svg: svg.into(), area: (0, CELL, w, h - CELL), main: true }], last: vec![], done: true, made: (48, false), pending: None }
    }
    fn unknown(window: isize, seen: &[Rgb], w: usize, h: usize) -> Self { Self { window, w, h, base: Some(seen.to_vec()), layers: vec![], last: seen.to_vec(), done: true, made: (48, false), pending: None } }

    /// La toile montre-t-elle encore ce dessin ? Quelques traits ajoutés à la main suffisent à dire non.
    fn is_on(&self, seen: &[Rgb]) -> bool {
        // Interrompu : on ne connaît pas sa dernière image, mais on sait ce qu'il devait être.
        if !self.done { return seen[self.w * (CELL + 1)..].iter().any(|p| *p != [255; 3]); }
        self.last.len() == seen.len() && {
            let from = self.w * (CELL + 1);
            self.last[from..].iter().zip(&seen[from..]).filter(|(a, b)| a != b).count() * 200 < seen.len()
        }
    }

    pub fn compose(&self) -> Result<Vec<Rgb>> {
        let mut out = self.base.clone().unwrap_or_else(|| vec![[255; 3]; self.w * self.h]);
        for l in &self.layers {
            let (x, y, w, h) = l.area;
            if l.main { for (i, p) in svg::pixels(&l.svg, w, h)?.into_iter().enumerate() { out[(y + i / w) * self.w + x + i % w] = p; } } else {
                for (i, p) in svg::cut(&l.svg, w, h)?.into_iter().enumerate() {
                    let q = &mut out[(y + i / w) * self.w + x + i % w];
                    let a = p[3] as u32;
                    for k in 0..3 { q[k] = ((p[k] as u32 * a + q[k] as u32 * (255 - a) + 127) / 255) as u8; }
                }
            }
        }
        Ok(out)
    }

    /// Les parties nommées, de la dernière dessinée à la première. Un fond qui couvre presque tout n'en est pas une.
    pub fn parts(&self) -> Vec<Part> {
        let mut out = Vec::new();
        let total = self.w * self.h;
        let mut keep = |name: String, mask: Vec<bool>| if let Some(area) = frame(&mask, self.w) && mask.iter().filter(|m| **m).count() * 100 < total * 60 { out.push(Part { name, mask, area }); };
        for l in self.layers.iter().rev() {
            let (x, y, w, h) = l.area;
            let place = |hit: &dyn Fn(usize) -> bool| { let mut m = vec![false; total]; for i in 0..w * h { if hit(i) { m[(y + i / w) * self.w + x + i % w] = true; } } m };
            if l.main {
                let Ok(all) = svg::pixels(&l.svg, w, h) else { continue };
                for id in svg::groups(&l.svg).into_iter().rev().take(10) {
                    let Some(Ok(rest)) = svg::split_group(&l.svg, &id).map(|(rest, _)| svg::pixels(&rest, w, h)) else { continue };
                    keep(id, place(&|i| (0..3).any(|k| all[i][k].abs_diff(rest[i][k]) > 6)));
                }
            } else if let Ok(px) = svg::cut(&l.svg, w, h) { keep(l.name.clone(), place(&|i| px[i][3] > 20)); }
        }
        out
    }

    /// Pour Claude : ce qu'il y a sur la toile et où.
    pub fn describe(&self) -> String {
        let list: Vec<String> = self.parts().iter().map(|p| {
            let (x, y, w, h) = p.area;
            let at = |v: usize, n: usize| v * 1000 / n.max(1);
            format!("\"{}\" box [{},{},{},{}]", p.name, at(x, self.w), at(y, self.h), at(x + w, self.w), at(y + h, self.h))
        }).collect();
        if list.is_empty() { String::new() } else { list.join(", ") }
    }

    /// Le SVG du dessin entier, pour l'enrichir.
    pub fn whole(&self) -> Option<&str> { self.layers.iter().find(|l| l.main).map(|l| l.svg.as_str()) }
    /// Le même dessin avec les parties de `svg` changées ou ajoutées.
    pub fn better(&self, svg: &str, name: &str) -> Result<Picture> {
        let mut after = self.clone();
        if svg.trim().is_empty() { return Ok(after); }
        match after.layers.iter_mut().find(|l| l.main) {
            Some(l) => l.svg = svg::merge(&l.svg, svg, name)?,
            // Un dessin que Sky n'a pas fait : les améliorations se posent dessus, à la taille de la toile.
            None => after.layers.push(Layer { name: name.into(), svg: svg.into(), area: (0, CELL, self.w, self.h - CELL), main: false }),
        }
        Ok(after)
    }

    /// Le SVG d'une partie, pour la modifier au lieu de la réinventer.
    pub fn source(&self, said: &str) -> Option<String> {
        let l = self.layers.iter().rev().find(|l| !l.main && named(said, &l.name));
        if let Some(l) = l { return Some(l.svg.clone()); }
        self.layers.iter().filter(|l| l.main).find_map(|l| { let id = svg::groups(&l.svg).into_iter().find(|g| named(said, g))?; svg::split_group(&l.svg, &id).map(|s| s.1) })
    }
}

/// « l'échiquier » désigne la partie « echiquier_bois ».
fn named(said: &str, name: &str) -> bool {
    let words = |s: &str| fold(s).split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 2 && !matches!(*w, "les" | "des" | "une" | "the" | "sur" | "avec")).map(|w| w.trim_end_matches('s').to_string()).collect::<Vec<_>>();
    let (a, b) = (words(said), words(name));
    b.iter().any(|w| a.contains(w)) || (!b.is_empty() && fold(said).contains(&b.join("")))
}

fn grow(mask: &[bool], w: usize, by: usize) -> Vec<bool> {
    let mut out = mask.to_vec();
    for _ in 0..by {
        let old = out.clone();
        for i in (0..old.len()).filter(|i| old[*i]) {
            if i % w > 0 { out[i - 1] = true; }
            if i % w + 1 < w { out[i + 1] = true; }
            if i >= w { out[i - w] = true; }
            if i + w < out.len() { out[i + w] = true; }
        }
    }
    out
}

const STEP: usize = 8;

/// Les cases de 8 pixels où il n'y a que du fond.
fn room(pic: &Picture, seen: &[Rgb]) -> (Vec<bool>, usize, usize) {
    let (w, h) = (pic.w, pic.h);
    let parts = pic.parts();
    let mut busy = vec![false; w * h];
    if pic.base.is_none() && !parts.is_empty() {
        for p in &parts { for (b, m) in busy.iter_mut().zip(&p.mask) { *b |= m; } }
    } else {
        // Dessin inconnu : le fond, ce sont les grandes zones unies qui touchent le bord.
        busy.fill(true);
        for zone in crate::paint::areas(seen, w) {
            let edge = zone.iter().any(|i| i % w < 4 || i % w + 4 >= w || i / w < 4 || i / w + 4 >= h);
            if edge && zone.len() * 80 >= w * h { for i in zone { busy[i] = false; } }
        }
        for p in &parts { for (b, m) in busy.iter_mut().zip(&p.mask) { *b |= m; } }
    }
    let (cols, rows) = (w / STEP, h / STEP);
    let mut free = vec![true; cols * rows];
    for (i, _) in busy.iter().enumerate().filter(|(_, b)| **b) { let (x, y) = (i % w / STEP, i / w / STEP); if x < cols && y < rows { free[y * cols + x] = false; } }
    for x in 0..cols { for y in 0..=(CELL / STEP) { free[y * cols + x] = false; } }
    (free, cols, rows)
}

/// Le plus grand endroit libre pour un sujet de ce rapport, du côté voulu. Rend sa place, ou la meilleure taille trouvée.
fn find_room(free: &[bool], cols: usize, rows: usize, ratio: f32, near: Option<Area>, side: &str, cap: f32) -> Option<Area> {
    let allowed = |x: usize, y: usize| match near {
        Some((nx, ny, nw, nh)) => { let (px, py) = (x * STEP, y * STEP); match side {
            "droite" => px >= nx + nw, "gauche" => px + STEP <= nx, "haut" => py + STEP <= ny, "bas" => py >= ny + nh, _ => true } }
        None => match side { "droite" => x * 2 >= cols, "gauche" => x * 2 < cols, "haut" => y * 2 < rows, "bas" => y * 2 >= rows, _ => true },
    };
    let mut height = vec![0usize; cols];
    let mut best: Option<(f32, Area)> = None;
    for y in 0..rows {
        for x in 0..cols { height[x] = if free[y * cols + x] && allowed(x, y) { height[x] + 1 } else { 0 }; }
        for x in 0..cols {
            let mut low = height[x];
            let mut k = x;
            while low > 0 {
                let (rw, rh) = ((x - k + 1) * STEP, low * STEP);
                // Une marge de 5 % de chaque côté, pour ne coller à rien.
                let tall = (rh as f32 * 0.9).min(rw as f32 * 0.9 / ratio).min(cap);
                if best.is_none_or(|(b, _)| tall > b + 1.) {
                    best = Some((tall, (k * STEP, (y + 1 - low) * STEP, rw, rh)));
                }
                if k == 0 { break; }
                k -= 1;
                low = low.min(height[k]);
            }
        }
    }
    let (tall, (x, y, rw, rh)) = best?;
    let (h, w) = (tall as usize, (tall * ratio) as usize);
    if h == 0 || w == 0 { return None; }
    // À hauteur du voisin, et pas trop loin de lui.
    let middle = near.map_or(y + rh / 2, |n| n.1 + n.3 / 2);
    let top = middle.saturating_sub(h / 2).clamp(y + (rh - h) / 20, y + rh - h - (rh - h) / 20);
    let slack = rw - w;
    let gap = slack.min(w / 4);
    let left = match (near, side) { (Some(_), "droite") if slack > w / 2 => x + gap, (Some(_), "gauche") if slack > w / 2 => x + slack - gap, _ => x + slack / 2 };
    Some((left, top, w, h))
}

fn side(raw: &str) -> &'static str {
    let s = fold(raw);
    ["droite", "gauche", "haut", "bas"].into_iter().find(|k| s.contains(k)).unwrap_or(match s.trim() { "right" => "droite", "left" => "gauche", "above" | "top" | "dessus" | "au-dessus" => "haut", "below" | "under" | "dessous" | "bottom" => "bas", _ => "" })
}

/// Rappel pour Claude quand Paint est devant : ce qui est dessiné, et le SVG de ce dont parle l'utilisateur.
pub fn note(window: isize, goal: &str) -> Option<String> {
    let pic = NOW.lock().clone().filter(|p| p.window == window)?;
    let known = pic.describe();
    if known.is_empty() && pic.whole().is_none() { return None; }
    let mut out = format!("[PICTURE ON THE CANVAS, drawn by you] {known}. To add one subject: draw_svg mode \"add\". To change one part: mode \"replace\". To make the picture better or richer: mode \"improve\". Never start over for that.\n");
    if !pic.done { out += "It is UNFINISHED (it was interrupted). To finish it: draw_svg {\"mode\":\"improve\"} without svg. What is already painted stays.\n"; }
    match intent(goal) {
        Some(Mode::Replace) => if let Some(svg) = pic.source(goal).filter(|s| s.len() < 9_000) { out += &format!("[ITS CURRENT SVG, change only what is asked] {svg}\n"); },
        Some(Mode::Improve) => if let Some(svg) = pic.whole().filter(|s| s.len() < 14_000) { out += &format!("[ITS CURRENT SVG: keep the composition, send back only the groups you change (same id) or add (new id, optional data-under='id' to put it behind a group), same viewBox] {svg}\n"); },
        _ => {}
    }
    Some(out)
}

/// Ce qui change entre le dessin d'avant et le même en mieux. Le reste de la toile n'est pas touché, même retouché à la main.
pub fn improve(window: isize, seen: &[Rgb], w: usize, h: usize, svg: &str, name: &str) -> Result<Planned> {
    ensure!(seen.len() == w * h, "bad canvas");
    let pic = NOW.lock().clone().filter(|p| p.window == window && (p.w, p.h) == (w, h)).unwrap_or_else(|| Picture::unknown(window, seen, w, h));
    ensure!(!svg.trim().is_empty() || pic.pending.is_some(), "The picture is already finished. Send the groups to change or add.");
    let after = pic.better(svg, name)?;
    let (old, mut target) = (pic.compose()?, after.compose()?);
    let mut mask: Vec<bool> = old.iter().zip(&target).map(|(a, b)| (0..3).any(|k| a[k].abs_diff(b[k]) > 6)).collect();
    // Une retouche interrompue se termine en même temps.
    if let Some(p) = &pic.pending { for (m, q) in mask.iter_mut().zip(p.iter()) { *m |= q; } }
    // Le haut prolonge le dessin.
    for i in 0..w * CELL { (mask[i], target[i]) = (mask[w * CELL + i % w], target[w * CELL + i % w]); }
    ensure!(mask.iter().any(|m| *m), "NOTHING CHANGED: these groups give exactly the same picture. Send visibly richer groups.");
    Ok(Planned { target, mask, after })
}

/// Prépare un ajout ou une réparation. `seen` : la toile telle qu'elle est.
pub fn plan(window: isize, seen: &[Rgb], w: usize, h: usize, edit: &Edit) -> Result<Planned> {
    ensure!(seen.len() == w * h, "bad canvas");
    let known = NOW.lock().clone().filter(|p| p.window == window && (p.w, p.h) == (w, h) && p.is_on(seen));
    let mut pic = known.unwrap_or_else(|| Picture::unknown(window, seen, w, h));
    let ratio = svg::ratio(&edit.svg)?.clamp(0.1, 10.);
    let from_box = |b: [f32; 4]| {
        let at = |v: f32, n: usize| ((v.clamp(0., 1000.) / 1000.) * n as f32) as usize;
        let (x0, y0, x1, y1) = (at(b[0].min(b[2]), w), at(b[1].min(b[3]), h).max(CELL), at(b[0].max(b[2]), w), at(b[1].max(b[3]), h));
        (x1 > x0 + 20 && y1 > y0 + 20).then_some((x0, y0, x1 - x0, y1 - y0))
    };
    let inside = |(x, y, aw, ah): Area| {
        let nh = (ah as f32).min(aw as f32 / ratio) as usize;
        let nw = (nh as f32 * ratio) as usize;
        (x + (aw - nw.min(aw)) / 2, y + (ah - nh) / 2, nw.clamp(1, aw), nh.max(1))
    };
    let mut erase = vec![false; w * h];
    let mut target;
    let area = match edit.mode {
        Mode::New | Mode::Improve => bail!("not an edit"),
        Mode::Add => {
            let parts = pic.parts();
            let near = parts.iter().find(|p| !edit.part.is_empty() && named(&edit.part, &p.name)).map(|p| p.area);
            // Voisin inconnu : tout ce qui n'est pas du fond.
            let (free, cols, rows) = room(&pic, seen);
            let around = near.or_else(|| {
                let mut m = vec![false; w * h];
                for i in 0..w * h { let (x, y) = (i % w / STEP, i / w / STEP); m[i] = y > CELL / STEP && x < cols && y < rows && !free[y * cols + x]; }
                frame(&m, w)
            });
            let cap = near.map_or(h as f32 * 0.72, |n| (n.3 as f32 * 1.15).max(h as f32 * 0.3));
            let want = side(&edit.side);
            match edit.spot.and_then(from_box) {
                Some(b) => inside(b),
                None => {
                    let least = h as f32 * 0.17;
                    let look = |s: &str| find_room(&free, cols, rows, ratio, around, s, cap).filter(|a| (a.3 as f32).min(a.2 as f32) >= least);
                    look(want).ok_or_else(|| {
                        let other: Vec<&str> = ["droite", "gauche", "haut", "bas"].into_iter().filter(|s| *s != want && look(s).is_some()).collect();
                        anyhow!("NO ROOM, nothing was drawn or erased: not enough free space{}. {}. Tell the user in one short sentence and ask what they prefer.",
                            if want.is_empty() { String::new() } else { format!(" on that side ({want})") },
                            if other.is_empty() { "Offer to redo the whole picture with both, or to draw it smaller over the background with box".into() } else { format!("There is room: {}", other.join(", ")) })
                    })?
                }
            }
        }
        Mode::Replace => {
            let parts = pic.parts();
            match parts.iter().find(|p| named(&edit.part, &p.name) || named(&edit.name, &p.name)) {
                Some(old) => {
                    erase = grow(&old.mask, w, 2);
                    let name = old.name.clone();
                    let area = old.area;
                    if let Some(i) = pic.layers.iter().rposition(|l| !l.main && l.name == name) { pic.layers.remove(i); }
                    else if let Some(l) = pic.layers.iter_mut().find(|l| l.main) && let Some((rest, _)) = svg::split_group(&l.svg, &name) { l.svg = rest; }
                    edit.spot.and_then(from_box).map_or_else(|| inside(area), inside)
                }
                None => {
                    let b = edit.spot.and_then(from_box).ok_or_else(|| anyhow!("NOT DONE, nothing was erased: the part \"{}\" is unknown{}. Take a 480p screenshot and call again with box [x0,y0,x1,y1] in thousandths of the canvas.", edit.part,
                        { let d = pic.describe(); if d.is_empty() { String::new() } else { format!(" (known: {d})") } }))?;
                    // Dessin inconnu : on efface le cadre avec la couleur qui l'entoure.
                    let (x, y, bw, bh) = b;
                    let mut around = std::collections::HashMap::new();
                    for i in 0..w * h {
                        let (px, py) = (i % w, i / w);
                        let edge = px + 6 >= x && px < x + bw + 6 && py + 6 >= y && py < y + bh + 6 && !(px >= x && px < x + bw && py >= y && py < y + bh);
                        if edge { *around.entry(seen[i]).or_insert(0usize) += 1; }
                        if px >= x && px < x + bw && py >= y && py < y + bh { erase[i] = true; }
                    }
                    let back = around.into_iter().max_by_key(|a| a.1).map_or([255; 3], |a| a.0);
                    let mut base = seen.to_vec();
                    for i in (0..w * h).filter(|i| erase[*i]) { base[i] = back; }
                    pic = Picture::unknown(window, &base, w, h);
                    inside(b)
                }
            }
        }
    };
    let name = if edit.name.trim().is_empty() { edit.part.clone() } else { edit.name.clone() };
    pic.layers.push(Layer { name, svg: edit.svg.clone(), area, main: false });
    target = pic.compose()?;
    let mut mask = erase;
    let (x, y, aw, ah) = area;
    for (i, p) in svg::cut(&edit.svg, aw, ah)?.iter().enumerate() { if p[3] > 60 { mask[(y + i / aw) * w + x + i % aw] = true; } }
    for i in 0..w * CELL { mask[i] = false; target[i] = seen[i]; }
    Ok(Planned { target, mask, after: pic })
}

/// Les parties ratées, avec leur part d'erreur, pour que Claude sache quoi refaire.
pub fn wrong_parts(pic: &Picture, r: &Report) -> Vec<(String, usize)> {
    pic.parts().iter().filter_map(|p| {
        let size = p.mask.iter().filter(|m| **m).count().max(1);
        let bad = p.mask.iter().zip(&r.wrong).filter(|(m, b)| **m && **b).count() * 100 / size;
        (bad >= 4).then(|| (p.name.clone(), bad))
    }).collect()
}

/// Ce que la phrase de l'utilisateur demande vraiment, quand il y a déjà un dessin.
pub fn intent(text: &str) -> Option<Mode> {
    let t = format!(" {} ", fold(text).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "));
    let has = |l: &[&str]| l.iter().any(|w| t.contains(&format!(" {w} ")));
    // « Pas une page blanche », « ne refais pas tout » : c'est le contraire d'une nouvelle page.
    const BLANK: &[&str] = &["nouveau dessin", "nouvelle page", "page blanche", "page vierge", "autre dessin", "autre chose", "efface tout", "vide la page", "recommence tout", "refais tout", "a la place du dessin", "tout refaire", "repars de zero", "de zero", "un dessin different",
        "new drawing", "new picture", "another drawing", "another picture", "blank page", "new page", "start over", "from scratch", "clear the page", "erase everything", "something else"];
    let mut refused = false;
    for k in BLANK {
        for (i, _) in t.match_indices(&format!(" {k} ")) {
            let before: Vec<&str> = t[..i].split(' ').filter(|w| !w.is_empty()).rev().take(5).collect();
            let after = t[i + k.len() + 1..].split(' ').find(|w| !w.is_empty()).unwrap_or("");
            if before.iter().any(|w| matches!(*w, "pas" | "sans" | "jamais" | "ne" | "not" | "dont" | "don" | "without" | "never")) || after == "pas" { refused = true; } else { return Some(Mode::New); }
        }
    }
    if refused || betters(&t, &has) { return Some(Mode::Improve); }
    // « Une maison à gauche et un arbre à droite » décrit un dessin entier.
    let sides = ["droite", "gauche", "haut", "bas"].iter().map(|w| t.matches(&format!(" {w} ")).count()).sum::<usize>();
    if (sides < 2 || has(&["ajoute", "rajoute"])) && has(&["ajoute", "rajoute", "ajouter", "rajouter", "a cote", "a droite", "a gauche", "au dessus", "en dessous", "en plus", "dans le meme dessin", "sur le meme dessin", "au milieu", "dans le coin", "aussi"]) && !has(&["mais a gauche", "mais a droite", "refais", "refaire", "change", "deplace"]) { return Some(Mode::Add); }
    let redo = ["refais", "refaire", "change", "changer", "corrige", "corriger", "modifie", "modifier", "ameliore", "remplace", "redessine"].iter().any(|v| {
        // « refais-le » vise tout le dessin, « refais l'échiquier » une partie.
        t.split(&format!(" {v} ")).nth(1).is_some_and(|rest| { let mut w = rest.split(' '); let first = w.next().unwrap_or(""); matches!(first, "l" | "la" | "le" | "les" | "juste" | "seulement" | "que") && w.next().is_some_and(|n| !n.is_empty() && !matches!(n, "dessin" | "tout" | "en" | "mais" | "plus" | "avec" | "stp")) })
    });
    redo.then_some(Mode::Replace)
}

/// Le modèle veut vider la toile alors que la phrase parle du dessin présent : refusé, quoi qu'il dise.
pub fn would_erase(mode: Mode, wish: Option<Mode>, on_canvas: bool) -> bool { mode == Mode::New && on_canvas && matches!(wish, Some(Mode::Add | Mode::Replace | Mode::Improve)) }

/// « En partant de ce dessin », « encore plus beau », « continue-le », « rajoute des détails » : le dessin présent, en mieux.
fn betters(t: &str, has: &dyn Fn(&[&str]) -> bool) -> bool {
    // Partir de ce qui est là. « dessein », « se dessin » : ce que la voix entend parfois.
    let from = ["en partant", "a partir", "pars", "repars", "partant", "sur la base", "en te basant", "base toi", "inspire toi", "en gardant", "garde", "avec ce que tu as"].iter().any(|k| t.split(&format!(" {k} ")).nth(1).is_some_and(|rest| {
        let next: Vec<&str> = rest.split(' ').take(4).collect();
        next.iter().any(|w| matches!(*w, "dessin" | "dessein" | "dessins" | "desseins" | "celui" | "celle" | "ca" | "fait" | "la" | "image")) && !next.contains(&"zero")
    }));
    let from = from || has(&["from this drawing", "from this one", "from that", "from there", "starting from this", "based on this", "build on this", "build on it", "keep this drawing", "keep the drawing"]);
    // Ce qui rend plus riche, sans nommer un sujet de plus.
    const RICH: &[&str] = &["detail", "details", "ombre", "ombres", "lumiere", "lumieres", "relief", "reliefs", "contraste", "contrastes", "reflet", "reflets", "profondeur", "texture", "textures", "shadow", "shadows", "light", "depth", "highlights"];
    let words: Vec<&str> = t.split(' ').filter(|w| !w.is_empty()).collect();
    let richer = words.iter().enumerate().any(|(i, w)| RICH.contains(w) && words[i.saturating_sub(4)..i].iter().any(|v| matches!(*v, "ajoute" | "rajoute" | "ajouter" | "rajouter" | "mets" | "met" | "remets" | "plus" | "add" | "more")));
    // Un nouveau sujet demandé « plus beau » n'est pas ce dessin.
    let fresh = has(&["dessine un", "dessine une", "dessine moi un", "dessine moi une", "draw a", "draw me a"]);
    from || richer
        || has(&["ameliore le", "ameliore la", "ameliore ca", "ameliore ce dessin", "ameliore ton dessin", "ameliore le dessin", "ameliorer ce dessin", "l ameliorer", "ameliore", "peaufine", "fignole", "embellis", "enrichis", "perfectionne",
            "continue", "continue le", "poursuis", "finis le", "finis ca", "finis ton dessin", "finis le dessin", "termine le", "termine ca", "termine ton dessin", "termine le dessin", "finir le dessin", "plus detaille", "plus detaillee", "plus realiste",
            "improve it", "improve this", "improve", "polish it", "keep going", "finish it", "finish the drawing", "carry on", "more detailed", "more realistic"]) && !names_a_part(t)
        || !fresh && (has(&["plus beau", "plus belle", "plus joli", "plus jolie", "plus stylé", "plus style", "plus propre", "more beautiful", "prettier", "nicer", "look better", "make it better"]) || t.contains(" rends le ") && t.contains(" plus "))
}
/// « Améliore l'échiquier » vise une partie, pas tout le dessin.
fn names_a_part(t: &str) -> bool {
    [" ameliore ", " improve "].iter().any(|v| t.split(v).nth(1).is_some_and(|rest| {
        let mut w = rest.split(' ');
        matches!(w.next(), Some("l" | "la" | "le" | "les" | "the")) && w.next().is_some_and(|n| !n.is_empty() && !matches!(n, "dessin" | "dessein" | "image" | "tout" | "encore" | "un" | "en" | "avec" | "et" | "mais" | "stp" | "drawing" | "picture" | "plus" | "vite" | "beaucoup"))
    }))
}

/// Pixels qui ne doivent pas bouger, pour vérifier une retouche.
#[cfg(test)]
fn untouched(g: &crate::paint::Goal, before: &[Rgb], after: &[Rgb]) -> usize { (0..before.len()).filter(|i| g.want[*i] == KEEP && before[*i] != after[*i]).count() }
#[cfg(not(test))]
const _: u16 = KEEP;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paint::{Easel, bench, paint, retouch, work};

    const SMILEY: &str = "<svg viewBox='0 0 400 400'><defs><radialGradient id='f'><stop offset='0' stop-color='#fff3a0'/><stop offset='1' stop-color='#f2a900'/></radialGradient></defs><circle cx='200' cy='200' r='190' fill='url(#f)' stroke='#7a4a00' stroke-width='8'/><circle cx='135' cy='160' r='26' fill='#2a1a10'/><circle cx='265' cy='160' r='26' fill='#2a1a10'/><path d='M90 240Q200 360 310 240Q200 300 90 240Z' fill='#7a1f1f'/></svg>";
    const HEART: &str = "<svg viewBox='0 0 400 360'><path d='M200 340C60 240 20 160 60 90C100 30 170 40 200 100C230 40 300 30 340 90C380 160 340 240 200 340Z' fill='#d6283b'/></svg>";

    fn board() -> String {
        let mut s = String::from("<svg viewBox='0 0 1600 900'><defs><linearGradient id='g' x2='0' y2='1'><stop stop-color='#bfe3f5'/><stop offset='1' stop-color='#e9d7b8'/></linearGradient></defs><rect width='1600' height='900' fill='url(#g)'/><g id='echiquier'><rect x='90' y='150' width='620' height='620' fill='#4a2a14'/>");
        for r in 0..8 { for c in 0..8 { s += &format!("<rect x='{}' y='{}' width='72' height='72' fill='{}'/>", 112 + c * 72, 172 + r * 72, if (r + c) % 2 == 0 { "#f0d9b5" } else { "#8a5a34" }); } }
        s + "</g></svg>"
    }

    /// Dessine l'échiquier sur une fausse toile et le retient, comme après une vraie demande.
    fn drawn(window: isize) -> bench::Fake {
        let mut e = bench::Fake::new(1600, 860);
        paint(&mut e, 32, |w, h| svg::pixels(&board(), w, h)).unwrap();
        let mut p = Picture::fresh(window, "échiquier", &board(), 1600, 860);
        p.last = e.px.clone();
        *NOW.lock() = Some(p);
        e
    }
    fn run(e: &mut bench::Fake, window: isize, edit: Edit) -> (Report, usize, Area, Picture) {
        let (w, h, seen) = e.open().unwrap();
        let p = plan(window, &seen, w, h, &edit).unwrap();
        let g = retouch(&p.target, &p.mask, &seen, w, h, 24, Some(crate::brush::BEST));
        let r = work(e, &g, seen.clone(), false).unwrap();
        println!("retouche : {} traits, {} remplissages, {} couleurs, {:.1} %", r.strokes, r.fills, r.colors, r.match_percent);
        (r, untouched(&g, &seen, &e.px), p.after.layers.last().unwrap().area, p.after)
    }
    fn save(e: &bench::Fake, name: &str) {
        let Ok(dir) = std::env::var("PAINT_DIR") else { return };
        let mut p = resvg::tiny_skia::Pixmap::new(e.w as u32, e.h as u32).unwrap();
        for (d, s) in p.data_mut().chunks_exact_mut(4).zip(&e.px) { d[..3].copy_from_slice(s); d[3] = 255; }
        p.save_png(format!("{dir}/{name}.png")).unwrap();
    }
    fn edit(mode: Mode, name: &str, svg: &str, part: &str, side: &str) -> Edit { Edit { mode, name: name.into(), svg: svg.into(), part: part.into(), side: side.into(), spot: None } }
    static ONE: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

    #[test]
    fn a_smiley_goes_right_of_the_board_and_the_board_stays() {
        let _one = ONE.lock();
        let mut e = drawn(1);
        let before = e.px.clone();
        let (r, moved, area, mut pic) = run(&mut e, 1, edit(Mode::Add, "smiley", SMILEY, "l'échiquier", "à droite"));
        save(&e, "ajout");
        assert!(r.match_percent > 99., "{}", r.match_percent);
        assert!(area.0 > 710 && area.0 + area.2 <= 1600 && area.3 > 400, "{area:?}");
        // Un pixel de bord au plus, tout autour du nouveau sujet. L'échiquier, lui, est intact.
        assert!(moved < 60, "{moved} pixels");
        let inside = |i: usize| i % 1600 < 740;
        assert!((0..before.len()).filter(|i| inside(*i)).all(|i| before[i] == e.px[i]), "the board and the top strip are back exactly");
        assert_eq!(e.blanks, 1, "never cleared again");

        // Puis refaire seulement l'échiquier, puis le smiley en cœur.
        pic.last = e.px.clone();
        *NOW.lock() = Some(pic);
        let kept: Vec<(usize, Rgb)> = (0..e.px.len()).filter(|i| i % 1600 > 760).map(|i| (i, e.px[i])).collect();
        let small = board().replace("<rect width='1600' height='900' fill='url(#g)'/>", "").replace("viewBox='0 0 1600 900'", "viewBox='80 140 640 640'").replace("#8a5a34", "#1f6b4a");
        let (r, _, _, mut pic) = run(&mut e, 1, edit(Mode::Replace, "échiquier vert", &small, "échiquier", ""));
        save(&e, "refait");
        assert!(r.match_percent > 98.5, "{}", r.match_percent);
        assert!(kept.iter().all(|(i, c)| e.px[*i] == *c), "the smiley did not move");
        assert!(e.px.contains(&[31, 107, 74]));
        pic.last = e.px.clone();
        *NOW.lock() = Some(pic);
        let (r, _, area, _) = run(&mut e, 1, edit(Mode::Replace, "cœur", HEART, "le smiley", ""));
        save(&e, "coeur");
        assert!(r.match_percent > 98., "{}", r.match_percent);
        assert!(area.0 > 710, "same place: {area:?}");
        assert!(!e.px.iter().any(|p| *p == [42, 26, 16]), "no trace of the eyes");
        assert_eq!(e.blanks, 1);
    }

    /// « En partant de ce dessin, fais un truc encore plus beau » : le même dessin, plus riche, sans page blanche.
    #[test]
    fn better_keeps_the_composition_and_only_paints_what_changes() {
        let _one = ONE.lock();
        let (w, h) = (1600, 820);
        let svg = bench::model("renard_lune");
        let mut e = bench::Rough::new(w, h, 0.05);
        let r = crate::paint::paint_with(&mut e, 48, None, |w, h| svg::pixels(&svg, w, h)).unwrap();
        *NOW.lock() = Some(Picture { last: r.seen.clone(), ..Picture::fresh(9, "renard", &svg, w, h) });
        let first = e.ms;
        let before = e.paint.px.clone();
        // Une aurore derrière le renard, et une lune plus riche : deux groupes, le reste n'est pas renvoyé.
        let more = "<svg viewBox='0 0 1600 900'><defs><linearGradient id='poil' x1='0' y1='0' x2='0' y2='1'><stop offset='0' stop-color='#8a6fd0'/><stop offset='1' stop-color='#3fc7b4'/></linearGradient></defs>\
            <g id='aurore' data-under='renard'><path d='M0 250 C200 90 340 300 560 180 C660 120 760 140 860 200 L840 290 C700 230 590 300 420 340 C280 380 160 300 0 380Z' fill='url(#poil)'/></g>\
            <g id='etoiles'><circle cx='300' cy='70' r='9' fill='#fff6dc'/><circle cx='980' cy='60' r='9' fill='#fff6dc'/></g></svg>";
        let (cw, ch, seen) = e.open().unwrap();
        let p = improve(9, &seen, cw, ch, more, "aurore").unwrap();
        let g = retouch(&p.target, &p.mask, &seen, w, h, 32, None);
        let r = work(&mut e, &g, seen.clone(), false).unwrap();
        println!("mieux : {:.1} s après {:.1} s, {} traits, {} remplissages, {:.1} %", (e.ms - first) / 1000., first / 1000., r.strokes, r.fills, r.match_percent);
        if let Ok(o) = std::env::var("BANC_OUT") { bench::save(&format!("{o}/mieux-avant.png"), w, &before); bench::save(&format!("{o}/mieux-apres.png"), w, &e.paint.px); }
        assert_eq!(e.paint.blanks, 1, "never a blank page");
        assert!(r.match_percent > 98., "{}", r.match_percent);
        assert!(untouched(&g, &seen, &e.paint.px) < 300, "{}", untouched(&g, &seen, &e.paint.px));
        // Le renard garde sa couleur, même si le nouveau dégradé porte le nom du sien.
        let at = |px: &[Rgb], x: usize, y: usize| px[(y * h / 900) * w + x];
        assert_eq!(at(&before, 800, 700), at(&e.paint.px, 800, 700));
        assert_ne!(at(&before, 200, 260), at(&e.paint.px, 200, 260));
        let names = svg::groups(p.after.whole().unwrap());
        assert_eq!(names, ["fond", "aurore", "renard", "avant", "etoiles"]);
        assert!(improve(9, &seen, cw, ch, "", "x").is_err());
    }

    /// Interrompu au milieu, le dessin se finit sans rien effacer ni refaire.
    #[test]
    fn an_interrupted_drawing_is_finished_where_it_stopped() {
        let (w, h) = (1600, 820);
        let svg = bench::model("smiley");
        let mut whole = bench::Rough::new(w, h, 0.);
        crate::paint::paint_with(&mut whole, 48, None, |w, h| svg::pixels(&svg, w, h)).unwrap();
        for part in [0.35, 0.8] {
            let mut e = bench::Rough::new(w, h, 0.);
            e.stop_at = whole.ms * part;
            let err = crate::paint::paint_with(&mut e, 48, None, |w, h| svg::pixels(&svg, w, h)).err().unwrap();
            assert!(err.to_string().contains("Cancelled"));
            e.stop_at = f64::MAX;
            let (then, half) = (e.ms, e.paint.px.clone());
            let seen = e.open().unwrap();
            let r = crate::paint::resume(&mut e, seen, 48, None, |w, h| svg::pixels(&svg, w, h)).unwrap();
            println!("arrêté à {:.0} % : {:.1} s pour finir, {:.1} s en tout d'une traite, {:.1} %", part * 100., (e.ms - then) / 1000., whole.ms / 1000., r.match_percent);
            assert_eq!(e.paint.blanks, 1);
            assert!(r.match_percent > 99., "{}", r.match_percent);
            // Ce qui était déjà peint l'est resté.
            let from = w * (CELL + 1);
            let lost = (from..w * h).filter(|i| half[*i] != [255; 3] && half[*i] != e.paint.px[*i] && half[*i] == whole.paint.px[*i]).count();
            assert!(lost * 200 < w * h, "{lost}");
            assert!((e.ms - then) < whole.ms * 1.6, "{} {}", e.ms - then, whole.ms);
        }
    }

    #[test]
    fn a_picture_sky_did_not_draw_is_never_erased() {
        let _one = ONE.lock();
        *NOW.lock() = None;
        let (w, h) = (1600, 860);
        let mut e = bench::Fake::new(w, h);
        // Un gribouillis fait à la main, sur fond blanc, avec un trait dans le coin où se pose la palette.
        for y in 0..h { for x in 0..w { let d = ((x as f32 - 1100.).powi(2) + (y as f32 - 400.).powi(2)).sqrt(); e.px[y * w + x] = if d < 200. { [200, 60, 60] } else if y == 4 && x < 300 { [10, 10, 200] } else { [255; 3] }; } }
        let before = e.px.clone();
        let (r, moved, area, _) = run(&mut e, 2, edit(Mode::Add, "cœur", HEART, "", "gauche"));
        save(&e, "inconnu");
        assert!(r.match_percent > 98., "{}", r.match_percent);
        assert!(area.0 + area.2 < 900, "{area:?}");
        assert!(moved < 60, "{moved}");
        assert!((0..w * 12).all(|i| before[i] == e.px[i]), "what the palette covered is back");
        assert_eq!(e.blanks, 0);
    }

    #[test]
    fn no_room_is_said_instead_of_overpainting() {
        let _one = ONE.lock();
        let mut e = drawn(3);
        let (w, h, seen) = e.open().unwrap();
        let err = plan(3, &seen, w, h, &edit(Mode::Add, "x", HEART, "échiquier", "gauche")).err().unwrap().to_string();
        assert!(err.contains("NO ROOM") && err.contains("droite"), "{err}");
        assert_eq!(wrong_parts(NOW.lock().as_ref().unwrap(), &Report { wrong: vec![true; w * h], ..Default::default() })[0], ("echiquier".to_string(), 100));
    }

    #[test]
    fn his_sentences_say_whether_to_add_or_redo() {
        for (said, want) in [
            ("Fais-moi un smiley à droite de cet échiquier", Some(Mode::Add)), ("Ajoute un soleil", Some(Mode::Add)), ("Mets un arbre à côté", Some(Mode::Add)),
            ("Refais l'échiquier", Some(Mode::Replace)), ("Change la couleur du smiley", Some(Mode::Replace)), ("Refais juste le smiley", Some(Mode::Replace)),
            ("En partant de ce dessin. Tu vas faire un truc encore plus beau.", Some(Mode::Improve)), ("Refais-le à partir de ce dessin", Some(Mode::Improve)), ("À partir de celui-là, fais mieux", Some(Mode::Improve)),
            ("en partant de se dessein tu vas faire un truc encore plus beau", Some(Mode::Improve)), ("Pars de ce que t'as fait et rends-le plus beau", Some(Mode::Improve)), ("Améliore-le", Some(Mode::Improve)), ("Améliore ton dessin stp", Some(Mode::Improve)),
            ("Rends-le plus beau", Some(Mode::Improve)), ("rend le encore plus beau", Some(Mode::Improve)), ("Fais-le encore plus beau", Some(Mode::Improve)), ("Continue-le", Some(Mode::Improve)), ("Continue ton dessin", Some(Mode::Improve)), ("Finis-le", Some(Mode::Improve)),
            ("Rajoute des détails", Some(Mode::Improve)), ("Ajoute plus de détails au renard", Some(Mode::Improve)), ("Mets un peu plus d'ombres", Some(Mode::Improve)), ("Ouais mais plus détaillé", Some(Mode::Improve)),
            ("Ne repars pas d'une page blanche", Some(Mode::Improve)), ("Garde ce dessin et rajoute un truc stylé", Some(Mode::Improve)), ("Refais-le mais sans repartir de zéro", Some(Mode::Improve)), ("Ne fais pas un autre dessin, améliore celui-là", Some(Mode::Improve)),
            ("Make it better", Some(Mode::Improve)), ("Starting from this drawing, make something even nicer", Some(Mode::Improve)), ("Add more details", Some(Mode::Improve)), ("Keep going", Some(Mode::Improve)), ("Finish it", Some(Mode::Improve)),
            ("Améliore l'échiquier", Some(Mode::Replace)), ("Repars de zéro", Some(Mode::New)), ("Fais-moi un nouveau dessin encore plus beau", Some(Mode::New)), ("Prends une page blanche et dessine un lac", Some(Mode::New)), ("Dessine un chat plus beau", None),
            ("Start over with a new drawing", Some(Mode::New)), ("Draw a cat", None), ("Dessine autre chose, à partir de zéro", Some(Mode::New)),
            ("Refais-le", None), ("Refais le dessin", None), ("Dessine un pion", None), ("Dessine une maison à gauche et un arbre à droite", None), ("Fais un autre dessin", Some(Mode::New)), ("Efface tout et dessine un chat", Some(Mode::New)),
        ] { assert_eq!(intent(said), want, "{said}"); }
        assert!(would_erase(Mode::New, intent("en partant de ce dessin. Tu vas faire un truc encore plus beau."), true));
        assert!(!would_erase(Mode::New, intent("Fais un autre dessin"), true) && !would_erase(Mode::New, intent("améliore-le"), false) && !would_erase(Mode::Improve, intent("améliore-le"), true));
        assert!(named("le smiley", "smiley_jaune") && named("l'échiquier", "Échiquier") && !named("le chat", "château"));
    }
}
