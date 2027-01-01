//! Une réponse telle qu'elle est dessinée, sans fenêtre : trois allures, les mots qui arrivent, le défilement.
use super::flow::{lay, Back as Mark, Flow, Setting, Shape};
use super::ink::{slab, Clip, Ink, Rgb};
use super::paint::{halo, plate, rgb, strips};
use super::text::parse;
use buadive_core::style::{Arrive, Back as Ground, Bubble};
use std::time::{Duration, Instant};
use tiny_skia::{Color, LineCap, Paint, PathBuilder, Pixmap, Stroke, Transform};

/// Tous les mots déjà connus sont partis avant ce délai : une longue réponse n'attend pas plus qu'une courte.
const CASCADE: Duration = Duration::from_millis(190);
const STEP: Duration = Duration::from_millis(14);
/// Le bleu du logo, franc sur fond blanc.
const DEEP_BLUE: Rgb = (0x12, 0x4F, 0xE6);

/// Le fond derrière le texte : sa clarté, et s'il est chargé.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tone { pub light: bool, pub busy: bool }
impl Tone {
    pub const DARK: Tone = Tone { light: false, busy: true };
    /// `bgra` : l'écran sous la réponse. Près de la limite, l'ancien choix reste, pour ne pas clignoter.
    pub fn read(bgra: &[u8], was: Option<Tone>) -> Tone {
        let luma: Vec<i32> = bgra.chunks_exact(4).step_by(7).map(|p| (p[2] as i32 * 77 + p[1] as i32 * 150 + p[0] as i32 * 29) >> 8).collect();
        if luma.is_empty() { return was.unwrap_or(Tone::DARK); }
        let n = luma.len() as i32;
        let mean = luma.iter().sum::<i32>() / n;
        let limit = match was { Some(t) if t.light => 128, Some(_) => 172, None => 150 };
        // La part des points loin de la moyenne : une page de texte en a peu, une photo beaucoup.
        let far = luma.iter().filter(|l| (**l - mean).abs() > 46).count() as i32;
        Tone { light: mean > limit, busy: far * 100 > n * 4 }
    }
}

struct Look { px: f32, line: f32, heavy: bool, room: f32, pad: (f32, f32), edge: f32 }
fn look(b: &Bubble, k: f32, brief: bool) -> Look {
    let grow = if brief { 1.22 } else { 1. };
    // La marge laisse la place de l'ombre.
    let edge = match b.back { Ground::Halo => 30., Ground::Plate => b.shadow_size + b.shadow_drop.abs() + 2., Ground::Strips => b.shadow_size + b.shadow_drop.abs() + 4. };
    Look { px: (b.size * grow * k).round(), line: b.line, heavy: b.bold, room: (b.width * k).round(), pad: (b.padding[0] * k, b.padding[1] * k), edge: (edge * k).ceil() }
}

pub struct View {
    style: Bubble,
    /// Un mot se pose en ce temps.
    rise: Duration,
    look: Look,
    k: f32,
    tone: Tone,
    raw: String,
    whole: bool,
    links: Vec<String>,
    flow: Flow,
    ink: Ink,
    /// La plaque, gardée d'une image à l'autre.
    plate: Option<Pixmap>,
    /// Quand chaque mot commence à se poser.
    born: Vec<Instant>,
    /// Hauteur visible du texte, au plus, et défilement.
    tall: f32,
    scroll: f32,
    pub hovered: bool,
    pub on_cross: bool,
    moves: bool,
}

pub(super) fn ease(t: f32) -> f32 { let t = 1. - t.clamp(0., 1.); 1. - t * t * t }

impl View {
    /// `k` : échelle de l'écran. `screen` : sa taille. `moves` : les animations de Windows sont permises.
    #[allow(clippy::too_many_arguments)]
    pub fn new(style: &Bubble, k: f32, screen: (i32, i32), tone: Tone, raw: &str, whole: bool, moves: bool, now: Instant) -> Option<Self> {
        // Quelques mots arrivés d'un coup s'écrivent plus grand. Une réponse qui arrive encore garde la taille courante.
        let brief = whole && raw.split_whitespace().count() <= 6 && !raw.trim().contains('\n');
        let mut look = look(style, k, brief);
        look.room = look.room.min(screen.0 as f32 * 0.8);
        let tall = (screen.1 as f32 * 0.6).max(look.px * 4.);
        let moves = moves && style.arrive != Arrive::None && style.arrive_ms > 0;
        let mut v = Self { style: style.clone(), rise: Duration::from_millis(style.arrive_ms.max(1).into()), look, k, tone, raw: String::new(), whole: false, links: Vec::new(), flow: Flow::default(), ink: Ink::new(&style.font), plate: None, born: Vec::new(), tall, scroll: 0., hovered: false, on_cross: false, moves };
        v.write(raw, whole, now);
        (!v.flow.words.is_empty()).then_some(v)
    }

    /// Le texte jusqu'ici. Les mots déjà posés ne bougent pas, les nouveaux arrivent à la suite.
    pub fn write(&mut self, raw: &str, whole: bool, now: Instant) {
        if raw == self.raw && whole == self.whole { return; }
        (self.raw, self.whole) = (raw.to_owned(), whole);
        let doc = parse(raw, whole);
        let mut set = Setting { px: self.look.px, room: self.look.room, line: self.look.line, heavy: self.look.heavy, air: 0.14 };
        let mut flow = lay(&doc, &mut self.ink, &set);
        // Une réponse entière d'un coup : la colonne la plus étroite qui garde le même nombre de lignes. Pas de mot seul en bas.
        if whole && self.born.is_empty() && flow.lines > 1 && flow.lines < 40 {
            let (mut small, mut large) = (self.look.room * 0.55, self.look.room);
            while large - small > self.look.px * 0.4 {
                set.room = (small + large) / 2.;
                let next = lay(&doc, &mut self.ink, &set);
                if next.height <= flow.height { large = set.room; flow = next; } else { small = set.room; }
            }
            self.look.room = large;
        }
        if flow.words.is_empty() { return; }
        self.links = doc.links;
        let same = self.flow.words.iter().zip(&flow.words).take_while(|(a, b)| a.text == b.text).count();
        self.born.truncate(same.min(self.born.len()));
        let fresh = flow.words.len() - self.born.len();
        let step = STEP.min(CASCADE / fresh.max(1) as u32);
        let mut at = self.born.last().map_or(now, |t| (*t + step).max(now)).min(now + CASCADE);
        for _ in 0..fresh { self.born.push(if self.moves { at } else { now - self.rise }); at += step; }
        self.flow = flow;
        self.scroll = self.scroll.min(self.hidden());
    }

    pub fn set_tone(&mut self, tone: Tone) -> bool { let changed = tone != self.tone && self.style.back == Ground::Halo; self.tone = tone; changed }
    pub fn tone(&self) -> Tone { self.tone }
    /// Des mots se posent encore.
    pub fn lively(&self, now: Instant) -> bool { self.born.last().is_some_and(|t| now < *t + self.rise) }

    fn shown_height(&self) -> f32 { self.flow.height.min(self.tall) }
    fn hidden(&self) -> f32 { (self.flow.height - self.tall).max(0.) }
    /// La molette. Vrai si le texte a bougé.
    pub fn scroll(&mut self, notches: f32) -> bool {
        let to = (self.scroll - notches * self.look.px * self.look.line * 3.).clamp(0., self.hidden());
        std::mem::replace(&mut self.scroll, to) != to
    }

    /// Taille de l'image, marge de l'ombre comprise.
    pub fn size(&self) -> (i32, i32) {
        let (e, p) = (self.look.edge, self.look.pad);
        let least = if self.style.back == Ground::Plate { 64. * self.k } else { 0. };
        ((self.flow.width.max(least) + (p.0 + e) * 2.).ceil() as i32, (self.shown_height() + (p.1 + e) * 2.).ceil() as i32)
    }
    /// La marge autour de ce qui se voit.
    pub fn margin(&self) -> i32 { self.look.edge as i32 }
    fn cross(&self) -> (f32, f32) {
        let (w, e, k) = (self.size().0 as f32, self.look.edge, self.k);
        if self.style.back == Ground::Strips { (w - e, e) } else { (w - e - k, e + k) }
    }
    pub fn over_cross(&self, x: i32, y: i32) -> bool { let c = self.cross(); (x as f32 - c.0).hypot(y as f32 - c.1) <= 15. * self.k }
    /// La souris est sur la réponse, pas sur son ombre.
    pub fn over(&self, x: i32, y: i32) -> bool {
        let ((w, h), m) = (self.size(), self.margin() - (8. * self.k) as i32);
        (x >= m && y >= m && x < w - m && y < h - m) || (self.hovered && self.over_cross(x, y))
    }
    pub fn link_at(&self, x: i32, y: i32) -> Option<&str> {
        let (ox, oy) = self.origin();
        let (x, y) = (x as f32 - ox, y as f32 - oy);
        let w = self.flow.words.iter().find(|w| w.link.is_some() && x >= w.x && x <= w.back_to.max(w.x + w.w) && y >= w.y - w.px && y <= w.y + w.px * 0.4)?;
        self.links.get(w.link? as usize).map(String::as_str)
    }
    fn origin(&self) -> (f32, f32) { (self.look.edge + self.look.pad.0, self.look.edge + self.look.pad.1 - self.scroll) }

    pub fn image(&mut self, now: Instant) -> Option<Pixmap> {
        let (w, h) = self.size();
        let mut pix = Pixmap::new(w as u32, h as u32)?;
        let k = self.k;
        let (ox, oy) = self.origin();
        let e = self.look.edge;
        let typed = self.style.arrive == Arrive::Type;
        let come: Vec<f32> = self.born.iter().map(|t| ease(now.saturating_duration_since(*t).as_secs_f32() / self.rise.as_secs_f32())).map(|a| if typed && a > 0. { 1. } else { a }).collect();
        let long = self.hidden() > 0.;
        let fade = self.look.px * 1.6;
        let clip = Clip {
            top: if long { (e + self.look.pad.1) as i32 } else { 0 }, bottom: if long { (e + self.look.pad.1 + self.shown_height()) as i32 } else { h },
            fade_top: if self.scroll > 0.5 { fade } else { 0. }, fade_bottom: if self.scroll < self.hidden() - 0.5 { fade } else { 0. },
        };
        let light = self.style.back == Ground::Halo && self.tone.light;
        // Sans fond, une page claire demande des lettres sombres, quel que soit le style.
        let (body, strong, blue): (Rgb, Rgb, Rgb) = if light { ((18, 18, 21), DEEP_BLUE, DEEP_BLUE) } else { (rgb(self.style.text), rgb(self.style.strong), rgb(self.style.accent)) };
        match self.style.back {
            Ground::Plate => {
                if self.plate.as_ref().is_none_or(|p| (p.width(), p.height()) != (w as u32, h as u32)) {
                    let mut p = Pixmap::new(w as u32, h as u32)?;
                    plate(&mut p, (e, e, w as f32 - e * 2., h as f32 - e * 2.), k, &self.style);
                    self.plate = Some(p);
                }
                pix.data_mut().copy_from_slice(self.plate.as_ref()?.data());
            }
            Ground::Strips => {
                let (px, py) = self.look.pad;
                // La bande s'ouvre avec le mot qui arrive.
                let lines = self.flow.words.iter().zip(&come).filter(|(_, a)| **a > 0.).map(|(p, a)| (oy + p.y - p.px * 1.14 - py, oy + p.y + p.px * 0.44 + py, ox + p.x + p.w * ease(a * 1.6) + px));
                strips(&mut pix, ox - px, lines, self.look.px * 0.5, k, &self.style, clip);
            }
            Ground::Halo => {}
        }
        for d in &self.flow.decor {
            let a = come.get(d.with).copied().unwrap_or(1.);
            let (x, y) = (ox + d.x, oy + d.y);
            let wide = if d.w < 0. { self.flow.width } else { d.w };
            match d.shape {
                Shape::Dot => slab(&mut pix, (x - d.w, y - d.w, d.w * 2., d.w * 2.), d.w, blue, a, clip),
                Shape::Line => slab(&mut pix, (x, y, wide, d.h), d.h, body, a * 0.2, clip),
                Shape::Bar => slab(&mut pix, (x, y, d.w, d.h), d.w, blue, a * 0.8, clip),
                Shape::Slab => slab(&mut pix, (x, y, wide, d.h), 9. * k, body, a * 0.09, clip),
            }
        }
        for (p, a) in self.flow.words.iter().zip(&come) {
            let a = *a;
            if a <= 0. { continue; }
            let far = (1. - a) * k;
            let (dx, dy) = match self.style.arrive { Arrive::Rise => (0., 6. * far), Arrive::Drop => (0., -8. * far), Arrive::Slide => (-14. * far, 0.), _ => (0., 0.) };
            let (x, y) = (ox + p.x + dx, oy + p.y + dy);
            if y - p.px > clip.bottom as f32 || y + p.px < clip.top as f32 { continue; }
            let to = ox + p.back_to;
            let marked = p.back == Some(Mark::Marker);
            match p.back {
                Some(Mark::Marker) => {
                    let air = p.px * 0.16;
                    let (l, r) = (if p.first { x - air } else { x - 1. }, to + if p.last { air } else { 1. });
                    slab(&mut pix, (l, y - p.px * 0.98, r - l, p.px * 1.3), if p.first || p.last { 5. * k } else { 0. }, rgb(self.style.marker), a, clip);
                }
                Some(Mark::Code) => { let air = p.px * 0.2; slab(&mut pix, (x - air, y - p.px * 0.98, to - x + air * 2., p.px * 1.34), 5. * k, body, a * 0.13, clip); }
                Some(Mark::Link) => slab(&mut pix, (x, y + p.px * 0.2, to - x, (1.2 * k).max(1.)), 0., blue, a * 0.55, clip),
                None => {}
            }
            // Le numéro d'une liste prend le bleu, comme les points.
            let number = p.muted && p.bold && p.text.strip_suffix('.').is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()));
            let rgb = if marked { (24, 20, 4) } else if number || p.link.is_some() { blue } else if p.key { strong } else { body };
            self.ink.draw(&mut pix, &p.text, p.px, p.bold || marked, x, y, rgb, if p.muted && !number { a * 0.75 } else { a }, clip);
        }
        if self.style.back == Ground::Halo { 
            let air = 5. * k;
            let lines: Vec<_> = self.flow.words.iter().zip(&come).filter(|(_, a)| **a > 0.).map(|(p, a)| (ox + p.x - air, oy + p.y - p.px * 0.92, ox + p.back_to.max(p.x + p.w) + air, oy + p.y + p.px * 0.34, *a)).collect();
            pix = halo(&pix, k, light, self.tone.busy, &lines)?;
        }
        if long {
            // Où on en est : un trait fin au bord.
            let (x, top, tall) = (w as f32 - e - 8. * k, e + self.look.pad.1, self.shown_height());
            let part = tall / self.flow.height;
            slab(&mut pix, (x, top + (tall - tall * part) * self.scroll / self.hidden(), 3. * k, tall * part), 1.5 * k, body, 0.34, Clip::all(h));
        }
        if self.hovered { self.draw_cross(&mut pix); }
        Some(pix)
    }

    fn draw_cross(&self, pix: &mut Pixmap) {
        let (k, (x, y)) = (self.k, self.cross());
        let all = Clip::all(pix.height() as i32);
        let r = 11. * k;
        slab(pix, (x - r, y - r, r * 2., r * 2.), r, (78, 78, 84), 1., all);
        slab(pix, (x - r + k, y - r + k, r * 2. - 2. * k, r * 2. - 2. * k), r, if self.on_cross { (62, 62, 68) } else { (22, 22, 25) }, 1., all);
        let d = 3.6 * k;
        let mut b = PathBuilder::new();
        b.move_to(x - d, y - d); b.line_to(x + d, y + d); b.move_to(x + d, y - d); b.line_to(x - d, y + d);
        let mut paint = Paint { anti_alias: true, ..Default::default() };
        paint.set_color(Color::from_rgba8(240, 240, 244, 255));
        if let Some(p) = b.finish() { pix.stroke_path(&p, &paint, &Stroke { width: 1.6 * k, line_cap: LineCap::Round, ..Default::default() }, Transform::identity(), None); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use buadive_core::config::AnswerStyle::{self, *};
    const STYLES: [AnswerStyle; 3] = [Clear, Glass, Subtitle];
    const LONG: &str = "Le **ciel** est bleu parce que l'air disperse mieux les petites longueurs d'onde.\n- un point\n- un autre, avec [un lien](https://example.com/page)\n";

    fn view(style: AnswerStyle, text: &str, whole: bool, now: Instant) -> View { View::new(&Bubble::of(style), 1., (1920, 1080), Tone::DARK, text, whole, true, now).unwrap() }

    #[test]
    fn the_first_words_show_at_once_and_the_last_ones_very_soon() {
        for style in STYLES {
            let now = Instant::now();
            let long = LONG.repeat(12);
            let mut v = view(style, &long, true, now);
            let seen = |v: &mut View, ms: u64| v.image(now + Duration::from_millis(ms)).unwrap().pixels().iter().filter(|p| p.alpha() > 0).count();
            assert!(seen(&mut v, 16) > 200, "{style:?}");
            assert!(v.lively(now + Duration::from_millis(100)) && !v.lively(now + Duration::from_millis(330)), "{style:?}");
            assert!(v.size().1 < 1080, "une longue réponse reste dans l'écran et défile");
            assert!(v.scroll(-2.) && v.scroll(50.) && !v.scroll(1.));
            assert!(View::new(&Bubble::of(style), 1., (1920, 1080), Tone::DARK, "  ", true, true, now).is_none());
        }
    }

    #[test]
    fn written_words_never_move_while_the_answer_arrives() {
        for style in STYLES {
            let now = Instant::now();
            let ends: Vec<usize> = LONG.char_indices().filter(|(_, c)| c.is_whitespace()).map(|(i, _)| i).collect();
            let mut v = view(style, &LONG[..ends[1]], false, now);
            for (n, end) in ends[2..].iter().enumerate() {
                let was: Vec<(String, i32, i32)> = v.flow.words.iter().map(|w| (w.text.clone(), w.x as i32, w.y as i32)).collect();
                v.write(&LONG[..*end], false, now + Duration::from_millis(40 * n as u64));
                let kept = v.flow.words.iter().zip(&was).filter(|(w, o)| (&w.text, w.x as i32, w.y as i32) == (&o.0, o.1, o.2)).count();
                assert!(kept + 1 >= was.len(), "{style:?} {end}");
            }
            v.write(LONG, true, now + Duration::from_secs(1));
            let link = v.flow.words.iter().find(|w| w.link.is_some()).unwrap();
            let (ox, oy) = v.origin();
            assert_eq!(v.link_at((ox + link.x + 3.) as i32, (oy + link.y - 4.) as i32), Some("https://example.com/page"));
        }
    }

    #[test]
    fn every_style_reads_on_every_background() {
        let lum = |p: [f32; 3]| { let f = |v: f32| (v / 255.).powf(2.2); 0.2126 * f(p[0]) + 0.7152 * f(p[1]) + 0.0722 * f(p[2]) };
        for style in STYLES {
            for back in [[255u8; 3], [250, 246, 238], [30, 30, 32], [18, 28, 60], [120, 120, 120], [205, 190, 60]] {
                let bgra: Vec<u8> = back.iter().rev().copied().chain([255]).cycle().take(4 * 700).collect();
                let now = Instant::now();
                let mut v = View::new(&Bubble::of(style), 1., (1920, 1080), Tone::read(&bgra, None), "HHHHHHHH HHHHHHHH", true, false, now).unwrap();
                let p = v.image(now).unwrap();
                let over = |i: usize| { let s = &p.data()[i * 4..i * 4 + 4]; let r = 1. - s[3] as f32 / 255.; lum([s[0] as f32 + back[0] as f32 * r, s[1] as f32 + back[1] as f32 * r, s[2] as f32 + back[2] as f32 * r]) };
                // La lettre et ce qui la touche, sur la ligne du milieu.
                let y = v.origin().1 + v.flow.words[0].y - v.look.px * 0.2;
                let x0 = v.origin().0 as usize;
                let row: Vec<f32> = (x0..x0 + v.look.px as usize * 3).map(|x| over(y as usize * p.width() as usize + x)).collect();
                let (lo, hi) = row.iter().fold((f32::MAX, 0f32), |(l, h), v| (l.min(*v), h.max(*v)));
                assert!((hi + 0.05) / (lo + 0.05) > 4.5, "{style:?} sur {back:?} : {:.1}", (hi + 0.05) / (lo + 0.05));
            }
        }
    }
}
