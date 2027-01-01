//! Place des étiquettes : calculée une fois, à l'écran, avant de dessiner.
use super::{AnnotationItem as Item, Area};
use crate::answer::ink::Ink;
use crate::panel::monitor_at;

/// Au-delà, ce sont des repères numérotés posés partout : petits, au coin de chaque élément.
pub const CROWD: usize = 8;
const WIDEST: f32 = 300.;

#[derive(Debug, Clone, PartialEq)]
pub struct Label { pub x: i32, pub y: i32, pub w: i32, pub h: i32, pub lines: Vec<String>, pub px: f32, pub badge: Option<u32> }
impl Label {
    pub fn area(&self) -> Area { (self.x, self.y, self.x + self.w, self.y + self.h) }
}

/// Deux lignes au plus, coupées entre les mots.
fn wrap(text: &str, px: f32, limit: f32, pen: &mut Ink) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let last = lines.last_mut().unwrap();
        let longer = if last.is_empty() { word.to_string() } else { format!("{last} {word}") };
        if last.is_empty() || lines.len() == 2 || pen.width(&longer, px, true) <= limit { *lines.last_mut().unwrap() = longer; } else { lines.push(word.to_string()); }
    }
    for l in &mut lines {
        if pen.width(l, px, true) <= limit { continue; }
        while !l.is_empty() && pen.width(&format!("{l}…"), px, true) > limit { l.pop(); }
        *l = format!("{}…", l.trim_end());
    }
    lines
}

fn text_of(item: &Item) -> Option<&str> {
    match item {
        Item::Box { label, .. } | Item::Circle { label, .. } | Item::Arrow { label, .. } | Item::Marker { label, .. } | Item::Step { label, .. } | Item::Spotlight { label, .. } => label.as_deref(),
        Item::Label { text, .. } => Some(text.as_str()),
        Item::Line { .. } => None,
    }.map(str::trim).filter(|t| !t.is_empty())
}

fn overlap(a: Area, b: Area) -> i64 { ((a.2.min(b.2) - a.0.max(b.0)).max(0) as i64) * ((a.3.min(b.3) - a.1.max(b.1)).max(0) as i64) }

/// Où il y a déjà quelque chose à lire sur l'écran, par carrés de 8 points : une étiquette préfère le vide.
/// Lu une fois avant de dessiner, puis oublié.
pub struct Paper { at: (i32, i32), cols: i32, rows: i32, ink: Vec<bool> }
const CELL: i32 = 8;
impl Paper {
    pub fn read(bgra: &[u8], (x, y, w, h): Area) -> Self {
        let (cols, rows) = (w / CELL, h / CELL);
        let luma = |px: i32, py: i32| { let i = ((py * w + px) * 4) as usize; bgra.get(i..i + 3).map_or(0, |p| (p[2] as i32 * 77 + p[1] as i32 * 150 + p[0] as i32 * 29) >> 8) };
        let ink = (0..rows * cols).map(|n| {
            let (cx, cy) = (n % cols * CELL, n / cols * CELL);
            let (mut lo, mut hi) = (255, 0);
            for dy in (0..CELL).step_by(2) { for dx in 0..CELL { let v = luma(cx + dx, cy + dy); lo = lo.min(v); hi = hi.max(v); } }
            hi - lo > 40
        }).collect();
        Self { at: (x, y), cols, rows, ink }
    }
    /// Points déjà écrits sous cette zone.
    fn under(&self, a: Area) -> i64 {
        let cell = |v: i32, o: i32| (v - o).div_euclid(CELL);
        let mut n = 0;
        for y in cell(a.1, self.at.1).max(0)..=cell(a.3, self.at.1).min(self.rows - 1) {
            for x in cell(a.0, self.at.0).max(0)..=cell(a.2, self.at.0).min(self.cols - 1) { n += self.ink[(y * self.cols + x) as usize] as i64; }
        }
        n * (CELL * CELL) as i64
    }
}
/// La partie de l'écran où des étiquettes peuvent se poser : gauche, haut, largeur, hauteur.
pub fn around(items: &[Item], k: f32) -> Option<Area> {
    if items.len() > CROWD || !items.iter().any(|i| text_of(i).is_some()) { return None; }
    let i = |v: f32| (v * k) as i32;
    let all = items.iter().filter_map(|it| match it { Item::Arrow { from_x, from_y, .. } => Some((*from_x, *from_y, *from_x, *from_y)), _ => it.area() }).reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))?;
    let screen = monitor_at((all.0 + all.2) / 2, (all.1 + all.3) / 2)?;
    let cut = ((all.0 - i(340.)).max(screen.0), (all.1 - i(110.)).max(screen.1), (all.2 + i(340.)).min(screen.2), (all.3 + i(110.)).min(screen.3));
    (cut.2 - cut.0 > 32 && cut.3 - cut.1 > 32).then_some((cut.0, cut.1, cut.2 - cut.0, cut.3 - cut.1))
}

pub fn place(items: &[Item], k: f32, pen: &mut Ink, paper: Option<&Paper>) -> Vec<Option<Label>> {
    let crowd = items.len() > CROWD;
    let areas: Vec<Area> = items.iter().filter_map(Item::area).collect();
    let mut placed: Vec<Area> = Vec::new();
    let mut step = 0;
    items.iter().map(|item| {
        let badge = if let Item::Step { number, .. } = item { step = if *number > 0 { *number } else { step + 1 }; Some(step) } else { None };
        let text = text_of(item);
        if text.is_none() && badge.is_none() { return None; }
        let px = if crowd { 11.5 } else { 14. } * k;
        let i = |v: f32| (v * k).round() as i32;
        let lines = text.map_or_else(Vec::new, |t| wrap(t, px, WIDEST * k, pen));
        let words = lines.iter().map(|l| pen.width(l, px, true)).fold(0., f32::max).ceil() as i32;
        let (side, row) = if crowd { (i(6.), i(17.)) } else { (i(12.), i(19.)) };
        let dot = i(24.);
        let (w, h) = match (badge, lines.len()) {
            (Some(_), 0) => (dot, dot),
            (Some(_), n) => (i(5.) + dot + i(8.) + words + side, row * n as i32 + i(11.)),
            (None, n) => (words + side * 2, row * n as i32 + if crowd { i(3.) } else { i(11.) }),
        };
        let (l, t, r, b) = item.area().unwrap_or_else(|| if let Item::Label { x, y, .. } = item { (*x, *y, *x, *y) } else { (0, 0, 0, 0) });
        let (gap, middle) = (i(if matches!(item, Item::Spotlight { .. } | Item::Circle { .. }) { 15. } else { 10. }), (t + b) / 2 - h / 2);
        let (above, below, right, left) = ((l, t - h - gap), (l, b + gap), (r + gap, middle), (l - w - gap, middle));
        let spots: Vec<(i32, i32)> = match item {
            Item::Label { x, y, .. } => vec![(*x, *y)],
            _ if crowd => vec![(l - i(5.), t - h / 2), (r - w + i(5.), t - h / 2), (l - i(5.), b - h / 2)],
            Item::Step { .. } if lines.is_empty() => vec![(l - dot / 2, t - dot / 2), (r - dot / 2, t - dot / 2)],
            Item::Circle { .. } => vec![left, right, above, below],
            Item::Arrow { from_x, from_y, to_x, to_y, .. } => {
                // Derrière la queue de la flèche, jamais sur son trajet.
                let (before, after) = ((from_x - w - gap, from_y - h / 2), (from_x + gap, from_y - h / 2));
                let (over, under) = ((from_x - w / 2, from_y - h - gap), (from_x - w / 2, from_y + gap));
                let steep = (to_y - from_y).abs() > (to_x - from_x).abs() * 2;
                let ends = if to_y < from_y { [under, over] } else { [over, under] };
                let sides = if to_x >= from_x { [before, after] } else { [after, before] };
                if steep { vec![ends[0], sides[0], sides[1], ends[1]] } else { vec![sides[0], ends[0], ends[1], sides[1]] }
            }
            // Les deux dernières ne touchent plus l'élément : seulement si tout le reste couvre quelque chose d'important.
            _ => vec![above, below, right, left, (r - w, t - h - gap), (r - w, b + gap), (l, t - h * 2 - gap - 4), (l, b + gap + h + 4)],
        };
        // Un essai se juge sur la feuille qu'il donne, pas sur l'écran de la machine qui le lance.
        let screen = (!cfg!(test)).then(|| monitor_at((l + r) / 2, (t + b) / 2)).flatten().or_else(|| paper.map(|p| (p.at.0, p.at.1, p.at.0 + p.cols * CELL, p.at.1 + p.rows * CELL)));
        let kept = |(x, y): (i32, i32)| match screen {
            Some((sl, st, sr, sb)) => (x.clamp(sl + 6, (sr - w - 6).max(sl + 6)), y.clamp(st + 6, (sb - h - 6).max(st + 6))),
            None => (x, y),
        };
        let cost = |at: (i32, i32)| {
            let p = kept(at);
            let a = (p.0 - 3, p.1 - 3, p.0 + w + 3, p.1 + h + 3);
            let pushed = ((p.0 - at.0).abs() + (p.1 - at.1).abs()) as i64;
            let covered: i64 = if crowd || lines.is_empty() { 0 } else { areas.iter().map(|o| overlap(a, *o)).sum() };
            covered * 3 + placed.iter().map(|o| overlap(a, *o)).sum::<i64>() * 4 + pushed * 2 + if crowd { 0 } else { paper.map_or(0, |p| p.under(a)) }
        };
        let far = |n: usize| if n >= 6 { i(48.) as i64 * i(48.) as i64 } else { 0 };
        let (n, best) = spots.iter().copied().enumerate().min_by_key(|(n, s)| cost(*s) + far(*n))?;
        let (x, y) = kept(best);
        // Une étape dont le texte cacherait ses voisins garde son numéro seul, posé au coin.
        if badge.is_some() && !lines.is_empty() && paper.is_some() && cost(best) + far(n) > i(14.) as i64 * i(14.) as i64 {
            let (x, y) = kept((l - dot / 2, t - dot / 2));
            let label = Label { x, y, w: dot, h: dot, lines: Vec::new(), px, badge };
            placed.push(label.area());
            return Some(label);
        }
        let label = Label { x, y, w, h, lines, px, badge };
        placed.push(label.area());
        Some(label)
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxed(x: i32, y: i32, label: &str) -> Item { Item::Box { x, y, width: 160, height: 34, color: None, label: Some(label.into()), fill_alpha: None } }

    #[test]
    fn an_arrow_label_stays_behind_the_tail_and_a_circle_keeps_its_row() {
        let mut pen = Ink::default();
        let arrow = Item::Arrow { from_x: 480, from_y: 320, to_x: 560, to_y: 230, label: Some("Modifier".into()), color: None };
        let a = place(&[arrow], 1., &mut pen, None).remove(0).unwrap();
        assert!(a.x + a.w < 480);
        let circle = Item::Circle { cx: 450, cy: 360, rx: 30, ry: None, label: Some("Enregistrer".into()), color: None };
        let c = place(&[circle], 1., &mut pen, None).remove(0).unwrap();
        assert_eq!(c.y + c.h / 2, 360);
        assert!(c.x + c.w < 420);
    }

    #[test]
    fn labels_cover_neither_what_is_shown_nor_each_other() {
        let mut pen = Ink::default();
        for k in [1., 1.5] {
            let items = [boxed(400, 300, "Le premier réglage"), boxed(400, 345, "Le deuxième réglage"), boxed(400, 390, "Le troisième réglage"), boxed(600, 345, "À côté")];
            let labels: Vec<Label> = place(&items, k, &mut pen, None).into_iter().flatten().collect();
            assert_eq!(labels.len(), 4);
            for (i, a) in labels.iter().enumerate() {
                for item in &items { assert_eq!(overlap(a.area(), item.area().unwrap()), 0, "{a:?} sur {item:?}"); }
                for b in &labels[i + 1..] { assert_eq!(overlap(a.area(), b.area()), 0, "{a:?} {b:?}"); }
            }
        }
    }

    #[test]
    fn text_fits_its_card_and_steps_count_up() {
        let mut pen = Ink::default();
        let long = "Clique ici pour ouvrir les paramètres de confidentialité du navigateur, puis descends";
        let l = place(&[boxed(400, 300, long)], 1., &mut pen, None).remove(0).unwrap();
        assert_eq!(l.lines.len(), 2);
        for t in &l.lines { assert!(pen.width(t, l.px, true) + 24. <= l.w as f32 + 1.); }
        let step = |n| Item::Step { x: 100, y: 200 + n * 100, width: 90, height: 30, number: 0, label: None };
        let numbers: Vec<_> = place(&[step(0), step(1), step(2)], 1., &mut pen, None).into_iter().map(|l| l.unwrap().badge).collect();
        assert_eq!(numbers, [Some(1), Some(2), Some(3)]);
    }

    #[test]
    fn a_label_prefers_blank_paper_and_never_leaves_the_screen() {
        // Une page blanche avec du texte juste au-dessus et au-dessous du bouton.
        let (w, h) = (800, 600);
        let mut page = vec![255u8; (w * h * 4) as usize];
        for y in (200..290).chain(340..420) { for x in 100..300 { if x % 3 == 0 { let i = ((y * w + x) * 4) as usize; page[i..i + 3].fill(20); } } }
        let paper = Paper::read(&page, (0, 0, w, h));
        let mut pen = Ink::default();
        let l = place(&[boxed(120, 300, "Ici")], 1., &mut pen, Some(&paper)).remove(0).unwrap();
        assert!(l.x >= 280 || l.x + l.w <= 120, "à côté, pas sur le texte : {l:?}");
        for (x, y) in [(2, 2), (630, 2), (2, 560), (630, 560)] {
            let l = place(&[boxed(x, y, "Une étiquette assez longue")], 1., &mut pen, Some(&paper)).remove(0).unwrap();
            assert!(l.x >= 0 && l.y >= 0 && l.x + l.w <= w && l.y + l.h <= h, "{l:?}");
            assert_eq!(overlap(l.area(), boxed(x, y, "").area().unwrap()), 0);
        }
    }
}
