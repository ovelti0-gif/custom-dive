//! Mise en page : où va chaque mot. Tout est en pixels, dans une colonne qui commence à (0, 0).
use super::ink::Ink;
use super::text::{Block, Doc, Kind, Word};

/// Fond ou soulignement qui accompagne un mot et se dessine avec lui.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Back { Marker, Code, Link }

#[derive(Debug, Clone)]
pub struct Placed {
    pub text: String,
    pub x: f32,
    /// Ligne de base.
    pub y: f32,
    pub w: f32,
    pub px: f32,
    pub bold: bool,
    pub muted: bool,
    /// Un mot mis en avant par le modèle.
    pub key: bool,
    pub back: Option<Back>,
    /// Le fond continue jusqu'au mot suivant ; bords arrondis seulement aux deux bouts.
    pub back_to: f32,
    pub first: bool,
    pub last: bool,
    pub link: Option<u16>,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape { Dot, Line, Bar, Slab }
/// Un trait ou un fond qui apparaît avec le mot numéro `with`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Decor { pub shape: Shape, pub x: f32, pub y: f32, pub w: f32, pub h: f32, pub with: usize }

#[derive(Debug, Clone, Default)]
pub struct Flow { pub words: Vec<Placed>, pub decor: Vec<Decor>, pub width: f32, pub height: f32, pub lines: usize, air: f32 }

/// `room` : largeur maximale. `line` : hauteur de ligne, en tailles de texte. `heavy` : tout en demi-gras.
pub struct Setting { pub px: f32, pub room: f32, pub line: f32, pub heavy: bool, pub air: f32 }

pub fn lay(doc: &Doc, ink: &mut Ink, set: &Setting) -> Flow {
    let Setting { px, room, heavy, .. } = *set;
    let mut f = Flow { air: set.air, ..Default::default() };
    let line = (px * set.line).round();
    let mut y = 0f32;
    let mut previous: Option<&Block> = None;
    for block in &doc.blocks {
        let gap = match (previous, block) {
            (None, _) | (_, Block::Gap) | (Some(Block::Gap), _) => 0.,
            (_, Block::Text { kind: Kind::Heading, .. }) => px * 0.7,
            (Some(Block::Text { kind: Kind::Heading, .. }), _) => px * 0.2,
            (Some(Block::Text { kind: Kind::Body, .. }), Block::Text { kind: Kind::Body, .. }) => px * 0.22,
            (_, Block::Text { kind: Kind::Bullet(_) | Kind::Number(..), .. }) => px * 0.26,
            _ => px * 0.5,
        };
        y += gap;
        match block {
            Block::Gap => y += px * 0.62,
            Block::Rule => { f.decor.push(Decor { shape: Shape::Line, x: 0., y: y + px * 0.3, w: -1., h: (px / 15.).max(1.), with: f.words.len() }); y += px * 0.7; }
            Block::Text { words, kind } => {
                let (indent, size, bold, muted) = match kind {
                    Kind::Heading => (0., px * 1.14, true, false),
                    _ if heavy => match kind { Kind::Bullet(n) => (px * (1.15 + *n as f32 * 1.1), px, true, false), Kind::Number(_, n) => (px * (1.55 + *n as f32 * 1.1), px, true, false), Kind::Quote => (px * 0.9, px, true, true), _ => (0., px, true, false) },
                    Kind::Bullet(n) => (px * (1.15 + *n as f32 * 1.1), px, false, false),
                    Kind::Number(_, n) => (px * (1.55 + *n as f32 * 1.1), px, false, false),
                    Kind::Quote => (px * 0.9, px, false, true),
                    Kind::Body => (0., px, false, false),
                };
                let high = if *kind == Kind::Heading { (line * 1.1).round() } else { line };
                let base = y + high * 0.5 + size * 0.36;
                match kind {
                    Kind::Bullet(_) => f.decor.push(Decor { shape: Shape::Dot, x: indent - px * 0.72, y: base - size * 0.36, w: px * 0.17, h: 0., with: f.words.len() }),
                    Kind::Number(n, _) => {
                        let text = format!("{n}.");
                        let w = ink.width(&text, px, true);
                        f.words.push(Placed { text, x: (indent - px * 0.5 - w).max(0.), y: base, w, px, bold: true, muted: true, key: false, back: None, back_to: 0., first: true, last: true, link: None });
                    }
                    _ => {}
                }
                let from = (y, f.words.len());
                y = run(&mut f, ink, words, indent, room, y, high, size, bold, muted);
                if *kind == Kind::Quote { f.decor.push(Decor { shape: Shape::Bar, x: 0., y: from.0 + px * 0.15, w: (px * 0.18).max(2.), h: y - from.0 - px * 0.3, with: from.1 }); }
            }
            Block::Code(lines) => {
                let (pad, small) = (px * 0.75, px * 0.92);
                let high = (small * 1.5).round();
                let (from, with) = (y, f.words.len());
                y += pad * 0.8;
                for l in lines {
                    let indent = l.chars().take_while(|c| *c == ' ').count() as f32 * small * 0.5;
                    let words: Vec<Word> = l.split_whitespace().map(|w| Word { text: w.into(), style: Default::default(), joined: false, glued: false }).collect();
                    y = if words.is_empty() { y + high * 0.6 } else { run(&mut f, ink, &words, pad + indent, room - pad, y, high, small, false, false) };
                }
                y += pad * 0.8;
                f.decor.push(Decor { shape: Shape::Slab, x: 0., y: from, w: -1., h: y - from, with });
            }
            Block::Table { rows, header } => y = table(&mut f, ink, rows, *header, room, y, px, line),
        }
        previous = Some(block);
    }
    f.width = f.words.iter().map(|w| w.x + w.w).fold(0., f32::max).min(room);
    f.height = y;
    let mut tops: Vec<i32> = f.words.iter().map(|w| w.y as i32).collect();
    tops.dedup();
    f.lines = tops.len();
    f
}

/// Pose des mots à la suite et rend le bas de la dernière ligne.
#[allow(clippy::too_many_arguments)]
fn run(f: &mut Flow, ink: &mut Ink, words: &[Word], left: f32, right: f32, top: f32, line: f32, px: f32, bold: bool, muted: bool) -> f32 {
    let space = px * ink.space();
    // Un groupe ne se coupe pas : mots collés, « 20 % », « quoi ? ».
    let mut groups: Vec<Vec<&Word>> = Vec::new();
    for w in words { match groups.last_mut() { Some(g) if w.joined || w.glued => g.push(w), _ => groups.push(vec![w]) } }
    let (mut x, mut y) = (left, top);
    // Un surlignage ou un code respire : un peu d'air avant et après.
    let breath = f.air;
    let air = |w: &Word| if w.style.mark || w.style.code { px * breath } else { 0. };
    let mut before = 0f32;
    let base = |y: f32| y + line * 0.5 + px * 0.36;
    for g in groups {
        let widths: Vec<f32> = g.iter().map(|w| ink.width(&w.text, px, ink.heavy(bold || w.style.bold, w.style.mark))).collect();
        let edges: f32 = g.windows(2).map(|p| (air(p[0]) - air(p[1])).abs()).sum::<f32>() + (air(g[0]) - before).abs() + air(g[g.len() - 1]);
        let total: f32 = widths.iter().sum::<f32>() + g[1..].iter().filter(|w| !w.joined).count() as f32 * space + edges;
        if x > left && x + space + total > right { x = left; y += line; before = 0.; }
        for (n, (w, wide)) in g.iter().zip(widths).enumerate() {
            let heavy = bold || w.style.bold;
            if x > left && !(n > 0 && w.joined) { x += space; }
            x += (air(w) - before).abs();
            before = air(w);
            let mut text = w.text.as_str();
            let mut wide = wide;
            // Un mot plus large que la colonne (chemin, clé) se coupe où il faut.
            while x + wide > right + 0.5 {
                let mut cut = 0;
                let mut used = 0.;
                for (i, c) in text.char_indices() {
                    used += ink.width(c.encode_utf8(&mut [0; 4]), px, heavy);
                    if x + used > right { break; }
                    cut = i + c.len_utf8();
                }
                if cut == 0 { if x > left { x = left; y += line; continue; } break; }
                let (head, tail) = text.split_at(cut);
                let head_w = ink.width(head, px, heavy);
                put(f, w, head, x, base(y), head_w, px, heavy, muted, false);
                (x, y, text) = (left, y + line, tail);
                wide = ink.width(text, px, heavy);
                if text.is_empty() { break; }
            }
            if text.is_empty() { continue; }
            put(f, w, text, x, base(y), wide, px, heavy, muted, n > 0 && w.joined);
            x += wide;
        }
    }
    y + line
}

#[allow(clippy::too_many_arguments)]
fn put(f: &mut Flow, w: &Word, text: &str, x: f32, y: f32, wide: f32, px: f32, bold: bool, muted: bool, _joined: bool) {
    let back = if w.style.mark { Some(Back::Marker) } else if w.style.code { Some(Back::Code) } else if w.style.link.is_some() { Some(Back::Link) } else { None };
    let mut first = true;
    if back.is_some() && let Some(p) = f.words.last_mut() && p.back == back && p.link == w.style.link && p.y == y {
        (p.back_to, p.last, first) = (x, false, false);
    }
    f.words.push(Placed { text: text.into(), x, y, w: wide, px, bold, muted, key: w.style.bold || w.style.mark, back, back_to: x + wide, first, last: true, link: w.style.link });
}

#[allow(clippy::too_many_arguments)]
fn table(f: &mut Flow, ink: &mut Ink, rows: &[Vec<Vec<Word>>], header: bool, room: f32, top: f32, px: f32, line: f32) -> f32 {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0).min(8);
    if columns == 0 { return top; }
    let (gap, small) = (px * 1.3, px * 0.95);
    let natural = |ink: &mut Ink, c: &[Word], bold: bool| c.iter().map(|w| ink.width(&w.text, small, ink.heavy(bold || w.style.bold, w.style.mark)) + if w.joined { 0. } else { small * ink.space() }).sum::<f32>();
    let mut widths = vec![0f32; columns];
    for (r, row) in rows.iter().enumerate() { for (c, cell) in row.iter().take(columns).enumerate() { widths[c] = widths[c].max(natural(ink, cell, header && r == 0).ceil() + 1.); } }
    let space = (room - gap * (columns - 1) as f32).max(columns as f32 * px * 2.);
    // Trop large : les colonnes les plus larges cèdent d'abord.
    while widths.iter().sum::<f32>() > space {
        let widest = widths.iter().copied().fold(0., f32::max);
        let next = widths.iter().copied().filter(|w| *w < widest - 0.5).fold(0., f32::max);
        let many = widths.iter().filter(|w| **w > widest - 0.5).count() as f32;
        let over = (widths.iter().sum::<f32>() - space) / many;
        let to = (widest - over).max(next).max(px * 2.);
        if to >= widest - 0.5 { break; }
        for w in widths.iter_mut().filter(|w| **w > widest - 0.5) { *w = to; }
    }
    // Une colonne de nombres s'aligne à droite.
    let numbers: Vec<bool> = (0..columns).map(|c| {
        let cells: Vec<String> = rows.iter().skip(header as usize).filter_map(|r| r.get(c)).map(|c| c.iter().map(|w| w.text.as_str()).collect::<String>()).filter(|t| !t.is_empty()).collect();
        c > 0 && !cells.is_empty() && cells.iter().all(|t| t.chars().any(|c| c.is_ascii_digit()) && t.chars().filter(|c| c.is_alphabetic()).count() <= 3)
    }).collect();
    let pad = px * 0.3;
    let mut y = top;
    for (r, row) in rows.iter().enumerate() {
        let (from, with) = (y, f.words.len());
        let head = header && r == 0;
        let mut x = 0.;
        let mut low = y + pad * 2. + line;
        for (c, cell) in row.iter().take(columns).enumerate() {
            let begin = f.words.len();
            let end = run(f, ink, cell, x, x + widths[c], y + pad, line, small, head, head);
            low = low.max(end + pad);
            if numbers[c] && end - y - pad < line * 1.5 && let Some(last) = f.words[begin..].last() {
                let shift = x + widths[c] - (last.x + last.w);
                for w in &mut f.words[begin..] { w.x += shift; w.back_to += shift; }
            }
            x += widths[c] + gap;
        }
        y = low;
        let _ = from;
        if r + 1 < rows.len() { f.decor.push(Decor { shape: Shape::Line, x: 0., y, w: x - gap, h: if head { (px / 9.).max(1.5) } else { (px / 17.).max(1.) }, with }); }
    }
    y
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::answer::text::parse;

    fn check(text: &str, room: f32) -> Flow {
        let f = lay(&parse(text, true), &mut Ink::default(), &Setting { px: 17., room, line: 1.5, heavy: false, air: 0.17 });
        for w in &f.words { assert!(w.x >= -0.1 && w.x + w.w <= room + 1., "« {} » sort : {} + {}", w.text, w.x, w.w); }
        f
    }

    #[test]
    fn every_word_is_there_and_inside() {
        let long = "mot ".repeat(3000);
        assert_eq!(check(&long, 520.).words.len(), 3000, "rien n'est coupé");
        let path = r"C:\Users\quelquun\Documents\un\dossier\tres\long\avec\des\noms\interminables\et\un\fichier-final-version-définitive.txt";
        let f = check(&format!("Le fichier est dans `{path}` voilà"), 300.);
        assert_eq!(f.words.iter().filter(|w| w.back == Some(Back::Code)).map(|w| w.text.as_str()).collect::<String>(), path);
        check("| Une colonne très longue avec beaucoup de mots | Deux | Trois colonnes |\n|---|---|---|\n| encore beaucoup de mots dans cette case | 12 | non |", 260.);
    }

    #[test]
    fn a_line_never_starts_with_a_lone_sign() {
        for room in 80..400 {
            let f = check("Tu veux que je fasse quoi ? J'ai trouvé 1 234 567 vues, soit + 20 % !", room as f32);
            for (i, w) in f.words.iter().enumerate() { if i > 0 && w.y != f.words[i - 1].y { assert!(!matches!(w.text.as_str(), "?" | "%" | "!" | "234" | "567"), "{} en début de ligne ({room})", w.text); } }
        }
    }

    #[test]
    fn number_columns_line_up_on_the_right() {
        let f = check("| Vidéo | Vues |\n|---|---|\n| A | 5 210 |\n| B | 12 |", 500.);
        let right = |t: &str| f.words.iter().find(|w| w.text == t).map(|w| w.x + w.w).unwrap();
        assert!((right("210") - right("12")).abs() < 0.5);
    }
}
