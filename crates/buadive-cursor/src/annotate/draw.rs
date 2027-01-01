//! Le dessin des marques : surligneur, cadre, flèche, étapes, projecteur, étiquettes.
use super::{ink::{arrow_curve, arrow_points, circle_curve, Ink}, labels::{place, Label}, parse_color, AnnotationItem as Item, Area};
use crate::answer::ink::{self as pen, Rgb};
use std::time::{Duration, Instant};
use tiny_skia::{Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, Transform};

/// Le bleu du logo, franc, pour ce qui est tracé.
pub const ACCENT: Rgb = (0x2F, 0x86, 0xFF);
/// Le bleu des pastilles : un chiffre blanc s'y lit bien.
const BADGE: Rgb = (0x1D, 0x5F, 0xF2);
pub const MARKER: Rgb = (0xFF, 0xD8, 0x4A);
/// L'étiquette arrive avec la fin du trait.
pub const LABEL_IN: Duration = Duration::from_millis(100);
const DIM: f32 = 0.46;

pub struct Scene { pub items: Vec<Item>, pub labels: Vec<Option<Label>>, bounds: Option<Area>, k: f32, pen: pen::Ink }

struct Sheet { pix: Pixmap, x: f32, y: f32, k: f32 }
impl Sheet {
    fn at(&self, p: (f32, f32)) -> (f32, f32) { (p.0 - self.x, p.1 - self.y) }
    fn fill(&mut self, path: &Path, rgb: Rgb, alpha: f32) {
        let mut paint = Paint { anti_alias: true, ..Default::default() };
        paint.set_color(Color::from_rgba8(rgb.0, rgb.1, rgb.2, (alpha.clamp(0., 1.) * 255.).round() as u8));
        self.pix.fill_path(path, &paint, FillRule::Winding, Transform::identity(), None);
    }
    /// Un trait de couleur dans un fin liseré, clair ou sombre selon la couleur : lisible sur n'importe quel fond.
    fn stroke(&mut self, path: &Path, rgb: Rgb, width: f32) {
        for (rgb, extra, alpha) in [(if rgb.0 as u32 + rgb.1 as u32 + rgb.2 as u32 > 640 { (20, 26, 46) } else { (255, 255, 255) }, 1.4 * self.k, 105), (rgb, 0., 255)] {
            let mut paint = Paint { anti_alias: true, ..Default::default() };
            paint.set_color(Color::from_rgba8(rgb.0, rgb.1, rgb.2, alpha));
            self.pix.stroke_path(path, &paint, &Stroke { width: width + extra, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() }, Transform::identity(), None);
        }
    }
    fn polyline(&self, points: &[(f32, f32)]) -> Option<Path> {
        let mut b = PathBuilder::new();
        for (i, p) in points.iter().enumerate() { let q = self.at(*p); if i == 0 { b.move_to(q.0, q.1) } else { b.line_to(q.0, q.1) } }
        b.finish()
    }
}

fn floats(points: &[(i32, i32)]) -> Vec<(f32, f32)> { points.iter().map(|p| (p.0 as f32, p.1 as f32)).collect() }

impl Scene {
    pub fn new(items: Vec<Item>, k: f32, paper: Option<&super::labels::Paper>) -> Self {
        let mut pen = pen::Ink::default();
        let labels = place(&items, k, &mut pen, paper);
        let mut b: Option<Area> = None;
        let mut take = |a: Area| b = Some(b.map_or(a, |b| (b.0.min(a.0), b.1.min(a.1), b.2.max(a.2), b.3.max(a.3))));
        for item in &items {
            match item {
                Item::Arrow { from_x, from_y, to_x, to_y, .. } => for p in arrow_points((*from_x, *from_y), (*to_x, *to_y)) { take((p.0, p.1, p.0, p.1)); },
                Item::Line { points, .. } => for p in points { take((p.0, p.1, p.0, p.1)); },
                Item::Marker { lines, .. } => { for l in lines { take((l.0, l.1, l.0 + l.2, l.1 + l.3)); } if let Some(a) = item.area() { take(a); } }
                _ => if let Some(a) = item.area() { take(a); },
            }
        }
        for l in labels.iter().flatten() { take(l.area()); }
        let edge = (22. * k).ceil() as i32;
        let bounds = b.map(|b| (b.0 - edge, b.1 - edge, (b.2 + edge).min(b.0 - edge + 7680), (b.3 + edge).min(b.1 - edge + 4320)));
        Self { items, labels, bounds, k, pen }
    }

    /// Surface à dessiner, en points.
    pub fn size(&self) -> i64 { self.bounds.map_or(0, |b| (b.2 - b.0) as i64 * (b.3 - b.1) as i64) }
    pub fn bounds(&self) -> Option<Area> { self.bounds }

    /// L'image à l'instant `now`. `strokes` anime les dernières marques ; les autres sont finies.
    pub fn frame(&mut self, strokes: &[Ink], now: Instant) -> Option<(i32, i32, Pixmap)> {
        let (l, t, r, b) = self.bounds?;
        let mut s = Sheet { pix: Pixmap::new((r - l).max(1) as u32, (b - t).max(1) as u32)?, x: l as f32, y: t as f32, k: self.k };
        let first = self.items.len().saturating_sub(strokes.len());
        let drawn = |i: usize| i.checked_sub(first).map_or((1., 1.), |j| {
            let k = &strokes[j];
            (k.progress(now), (now.saturating_duration_since(k.end()).as_secs_f32() / LABEL_IN.as_secs_f32()).clamp(0., 1.))
        });
        for (i, item) in self.items.iter().enumerate() {
            let (p, _) = drawn(i);
            if p > 0. { draw(&mut s, item, i.checked_sub(first).map(|j| &strokes[j]).filter(|_| p < 1.), p); }
        }
        for (i, label) in self.labels.iter().enumerate() {
            let (Some(label), (p, a)) = (label, drawn(i)) else { continue };
            // Le numéro d'une étape arrive avec son cadre.
            if a > 0. || (p > 0. && label.badge.is_some() && label.lines.is_empty()) { card(&mut s, label, a.max(if label.lines.is_empty() { p } else { 0. }), &mut self.pen); }
        }
        Some((l, t, s.pix))
    }

    pub fn has_spotlight(&self) -> bool { self.items.iter().any(|i| matches!(i, Item::Spotlight { .. })) }

    /// Le voile sombre sur `window`, percé autour de ce qui est montré.
    pub fn veil(&self, window: Area) -> Option<(i32, i32, Pixmap)> {
        let holes: Vec<Area> = self.items.iter().filter(|i| !matches!(i, Item::Label { .. } | Item::Arrow { .. })).filter_map(Item::area).collect();
        let (w, h) = (window.2 - window.0, window.3 - window.1);
        if w < 8 || h < 8 { return None; }
        let mut pix = Pixmap::new(w as u32, h as u32)?;
        let dark = [6, 4, 12];
        let full: [u8; 4] = [(dark[0] as f32 * DIM) as u8, (dark[1] as f32 * DIM) as u8, (dark[2] as f32 * DIM) as u8, (255. * DIM) as u8];
        for p in pix.data_mut().chunks_exact_mut(4) { p.copy_from_slice(&full); }
        let (pad, soft) = (7. * self.k, 5. * self.k);
        let data = pix.data_mut();
        for a in holes {
            let rect = ((a.0 - window.0) as f32 - pad, (a.1 - window.1) as f32 - pad, (a.2 - a.0) as f32 + pad * 2., (a.3 - a.1) as f32 + pad * 2.);
            for y in ((rect.1 - soft) as i32).max(0)..((rect.1 + rect.3 + soft).ceil() as i32).min(h) {
                for x in ((rect.0 - soft) as i32).max(0)..((rect.0 + rect.2 + soft).ceil() as i32).min(w) {
                    let d = (pen::edge(x as f32 + 0.5, y as f32 + 0.5, rect, 10. * self.k) / soft).clamp(0., 1.);
                    let t = d * d * (3. - 2. * d);
                    let i = ((y * w + x) * 4) as usize;
                    for c in &mut data[i..i + 4] { *c = (*c as f32).min(full[3] as f32 * t).round() as u8; }
                    for c in 0..3 { data[i + c] = data[i + c].min((full[c] as f32 * t).round() as u8); }
                }
            }
        }
        Some((window.0, window.1, pix))
    }
}

fn draw(s: &mut Sheet, item: &Item, stroke: Option<&Ink>, p: f32) {
    let k = s.k;
    let own = { let c = buadive_core::style::marks(); (c.0, c.1, c.2) };
    match item {
        Item::Marker { x, y, width, height, color, lines, dark, letters, .. } => {
            let rgb = parse_color(color.as_deref(), MARKER);
            let guess;
            let lines = if lines.is_empty() { guess = super::lines::guess(*x, *y, *width, *height, k); &guess } else { lines };
            let total: f32 = lines.iter().map(|l| l.2 as f32).sum();
            let mut left = total * p;
            for (n, l) in lines.iter().enumerate() {
                if left <= 0. { break; }
                felt(s, *l, (left / l.2.max(1) as f32).min(1.), rgb, n, match (letters.is_some(), *dark) { (true, false) => 0.8, (true, true) => 0.92, (false, false) => 0.34, (false, true) => 0.24 }, letters.as_deref(), *dark);
                left -= l.2 as f32;
            }
        }
        Item::Box { color, fill_alpha, .. } => outline(s, item, stroke, p, parse_color(color.as_deref(), own), fill_alpha.unwrap_or(14) as f32 / 255., 3.2 * k),
        Item::Circle { cx, cy, rx, ry, color, .. } => {
            let whole = circle_curve(*cx as f32, *cy as f32, rx.unsigned_abs().max(6) as f32, ry.unwrap_or(*rx).unsigned_abs().max(6) as f32);
            if let Some(path) = s.polyline(&part(&whole, p)) { s.stroke(&path, parse_color(color.as_deref(), own), 3.8 * k); }
        }
        Item::Step { .. } => outline(s, item, stroke, p, own, 0.05, 3. * k),
        Item::Arrow { from_x, from_y, to_x, to_y, color, .. } => {
            let rgb = parse_color(color.as_deref(), own);
            let points = part(&arrow_curve((*from_x, *from_y), (*to_x, *to_y)), p);
            arrow(s, &points, rgb, (p * 5.).min(1.));
        }
        Item::Line { points, color, width } => {
            let points = floats(&stroke.map_or_else(|| points.clone(), |i| i.trail(p)));
            let Some(path) = s.polyline(&points).filter(|_| points.len() > 1) else { return };
            s.stroke(&path, parse_color(color.as_deref(), own), width.unwrap_or(4.).clamp(1.5, 24.));
        }
        _ => {}
    }
}

/// Un coup de feutre : bord un peu ondulé, bout de biais, encre plus dense en bas. Le jaune passe derrière les lettres.
fn felt(s: &mut Sheet, l: Area, p: f32, rgb: Rgb, n: usize, ink: f32, letters: Option<&super::Letters>, dark: bool) {
    let k = s.k;
    let edge = (6. * k).ceil() as i32;
    let (ox, oy) = (l.0 - edge, l.1 - edge);
    let Some(pix) = Pixmap::new((l.2 + edge * 2).max(1) as u32, (l.3 + edge * 2).max(1) as u32) else { return };
    let mut own = Sheet { pix, x: ox as f32, y: oy as f32, k };
    let (x, y, w, h) = (l.0 as f32, l.1 as f32, l.2 as f32 * p, l.3 as f32);
    let wave = |t: f32, seed: f32| ((t / (47. * k) + seed + n as f32 * 1.7).sin() * 0.6 + (t / (19. * k) + seed * 2.3).sin() * 0.3) * k;
    let slant = (h * 0.16).min(5. * k);
    let steps = ((w / (6. * k)).ceil() as usize).max(2);
    let across = |i: usize| w * i as f32 / steps as f32;
    let mut band: Vec<(f32, f32)> = (0..=steps).map(|i| (x + across(i) + slant * 0.5, y + wave(across(i), 0.4))).collect();
    band.extend((0..=steps).rev().map(|i| (x + across(i) - slant * 0.5, y + h + wave(across(i), 2.1))));
    if let Some(path) = own.polyline(&band) { own.fill(&path, rgb, ink); }
    let mut foot: Vec<(f32, f32)> = (0..=steps).map(|i| (x + across(i) - slant * 0.4, y + h * 0.86 + wave(across(i), 1.2))).collect();
    foot.extend((0..=steps).rev().map(|i| (x + across(i) - slant * 0.5, y + h + wave(across(i), 2.1))));
    if let Some(path) = own.polyline(&foot) { own.fill(&path, (rgb.0, (rgb.1 as f32 * 0.86) as u8, (rgb.2 as f32 * 0.4) as u8), ink.min(0.45) * 0.8); }
    if let Some(letters) = letters {
        let wide = own.pix.width() as i32;
        for (i, px) in own.pix.data_mut().chunks_exact_mut(4).enumerate() {
            if px[3] == 0 { continue; }
            let cover = letters.at(ox + i as i32 % wide, oy + i as i32 / wide) as u32;
            if cover == 0 { continue; }
            // Page sombre : les lettres claires passent en noir sur le jaune, comme sur du papier.
            if dark { pen::blend(px, 0, (22, 18, 4), cover as f32 / 255.); } else { for c in px { *c = (*c as u32 * (255 - cover * 95 / 100) / 255) as u8; } }
        }
    }
    s.pix.draw_pixmap(ox - s.x as i32, oy - s.y as i32, own.pix.as_ref(), &Default::default(), Transform::identity(), None);
}

/// Les premiers `p` d'un chemin, mesurés en longueur.
fn part(points: &[(f32, f32)], p: f32) -> Vec<(f32, f32)> {
    let step = |a: (f32, f32), b: (f32, f32)| (b.0 - a.0).hypot(b.1 - a.1);
    let mut left = points.windows(2).map(|w| step(w[0], w[1])).sum::<f32>() * p;
    let mut out = vec![points[0]];
    for w in points.windows(2) {
        let d = step(w[0], w[1]);
        if left <= d { let t = left / d.max(0.001); out.push((w[0].0 + (w[1].0 - w[0].0) * t, w[0].1 + (w[1].1 - w[0].1) * t)); break; }
        out.push(w[1]);
        left -= d;
    }
    out
}

/// Un cadre juste autour de l'élément : le trait passe dehors et ne mange pas son bord.
fn outline(s: &mut Sheet, item: &Item, stroke: Option<&Ink>, p: f32, rgb: Rgb, fill: f32, width: f32) {
    let Some(a) = item.area() else { return };
    let (x, y) = s.at((a.0 as f32, a.1 as f32));
    let (w, h) = ((a.2 - a.0) as f32, (a.3 - a.1) as f32);
    let air = width / 2. + 1.5 * s.k;
    let Some(whole) = super::rounded_rect(x - air, y - air, w + air * 2., h + air * 2., super::ink::corner(w, h, s.k) + air) else { return };
    if fill > 0. { s.fill(&whole, rgb, fill * p); }
    let path = match stroke { Some(_) => tail(&whole, p), None => Some(whole) };
    if let Some(path) = path { s.stroke(&path, rgb, width); }
}

/// La première partie `p` du contour, points fins : le trait avance sans à-coup.
fn tail(path: &Path, p: f32) -> Option<Path> {
    use tiny_skia::PathSegment::{Close, CubicTo, LineTo, MoveTo, QuadTo};
    let mut points: Vec<(f32, f32)> = Vec::new();
    for seg in path.segments() {
        let from = points.last().copied().unwrap_or((0., 0.));
        match seg {
            MoveTo(q) | LineTo(q) => points.push((q.x, q.y)),
            QuadTo(c, q) => points.extend((1..=10).map(|i| { let t = i as f32 / 10.; let u = 1. - t; (u * u * from.0 + 2. * u * t * c.x + t * t * q.x, u * u * from.1 + 2. * u * t * c.y + t * t * q.y) })),
            CubicTo(_, _, q) => points.push((q.x, q.y)),
            Close => if let Some(first) = points.first().copied() { points.push(first); },
        }
    }
    let shown = part(&points, p);
    let mut b = PathBuilder::new();
    for (i, q) in shown.iter().enumerate() { if i == 0 { b.move_to(q.0, q.1) } else { b.line_to(q.0, q.1) } }
    b.finish()
}

fn arrow(s: &mut Sheet, points: &[(f32, f32)], rgb: Rgb, grown: f32) {
    let k = s.k;
    let [.., _, tip] = points else { return };
    let tip = *tip;
    let length: f32 = points.windows(2).map(|p| (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1)).sum();
    if length < 2. { return; }
    let head = (20. * k).min(length * 0.5) * grown;
    // La direction de la pointe se prend un peu en arrière : la tige est courbe.
    let mut shaft = points.to_vec();
    while shaft.len() > 1 && (shaft[shaft.len() - 1].0 - tip.0).hypot(shaft[shaft.len() - 1].1 - tip.1) < head * 0.72 { shaft.pop(); }
    let back = shaft[shaft.len() - 1];
    let d = (tip.0 - back.0).hypot(tip.1 - back.1).max(0.01);
    let (ux, uy) = ((tip.0 - back.0) / d, (tip.1 - back.1) / d);
    // Une pointe ouverte, de la même épaisseur que la tige.
    shaft.push(tip);
    let half = head * 0.62;
    let wing = (tip.0 - ux * head, tip.1 - uy * head);
    let head_points = [(wing.0 - uy * half, wing.1 + ux * half), tip, (wing.0 + uy * half, wing.1 - ux * half)];
    let (Some(shaft), Some(point)) = (s.polyline(&shaft), s.polyline(&head_points)) else { return };
    let mut both = PathBuilder::new();
    both.push_path(&shaft);
    both.push_path(&point);
    if let Some(both) = both.finish() { s.stroke(&both, rgb, 4. * k); }
}

fn card(s: &mut Sheet, l: &Label, alpha: f32, ink: &mut pen::Ink) {
    let k = s.k;
    let (x, y) = s.at((l.x as f32, l.y as f32));
    let (w, h) = (l.w as f32, l.h as f32);
    // Noire comme l'encoche, avec un filet clair : lisible sur une page blanche comme sur une appli sombre.
    let (page, text, rim) = ((12, 12, 14), (246, 246, 249), ((255, 255, 255), 0.2));
    // Une carte entière ou rien : l'opacité partielle ne dure que quelques images, dessinées à part.
    let mut layer = if alpha < 1. { match Pixmap::new(s.pix.width(), s.pix.height()) { Some(p) => Some(p), None => return } } else { None };
    let pix = layer.as_mut().unwrap_or(&mut s.pix);
    let all = pen::Clip::all(pix.height() as i32);
    let mut start = x + if l.lines.len() > 0 && l.px < 13. * k { 6. * k } else { 12. * k };
    if !l.lines.is_empty() {
        let small = l.px < 13. * k;
        pen::plate(pix, (x, y, w, h), if small { 6. * k } else { (h / 2.).min(12. * k) }, page, rim, k.max(1.), ((0, 0, 0), 0.42), if small { 3. * k } else { 6. * k }, 2. * k);
    }
    if let Some(n) = l.badge {
        let d = 24. * k;
        let (bx, by) = if l.lines.is_empty() { (x, y) } else { (x + 5. * k, y + (h - d) / 2.) };
        if l.lines.is_empty() { pen::slab(pix, (bx - 1.5 * k, by - 1.5 * k, d + 3. * k, d + 3. * k), d, (255, 255, 255), 0.9, all); }
        pen::slab(pix, (bx, by, d, d), d / 2., BADGE, 1., all);
        let (n, px) = (n.to_string(), if n > 9 { 12.5 } else { 14. } * k);
        let wide = ink.width(&n, px, true);
        ink.draw(pix, &n, px, true, bx + (d - wide) / 2., by + d / 2. + px * 0.36, (255, 255, 255), 1., all);
        start = bx + d + 8. * k;
    }
    let row = if l.px < 13. * k { 17. } else { 19. } * k;
    let top = y + (h - row * l.lines.len() as f32) / 2.;
    for (i, t) in l.lines.iter().enumerate() { ink.draw(pix, t, l.px, true, start, top + row * i as f32 + row / 2. + l.px * 0.36, text, 1., all); }
    if let Some(layer) = layer { s.pix.draw_pixmap(0, 0, layer.as_ref(), &tiny_skia::PixmapPaint { opacity: alpha, ..Default::default() }, Transform::identity(), None); }
}
