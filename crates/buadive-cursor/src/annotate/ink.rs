//! One screen-space clock drives both the pen tip and the revealed ink.
use super::AnnotationItem;
use std::sync::Arc;
use std::time::{Duration, Instant};

type Point = (i32, i32);
/// Rayon des coins : celui d'un contrôle de Windows, jamais plus rond que sa hauteur ne le permet.
pub fn corner(w: f32, h: f32, k: f32) -> f32 { (6. * k).min(w.min(h) * 0.3) }

/// Une flèche un peu courbe, comme tracée à la main.
pub fn arrow_points(from: Point, to: Point) -> Vec<Point> { arrow_curve(from, to).into_iter().map(|p| (p.0.round() as i32, p.1.round() as i32)).collect() }
pub fn arrow_curve(from: Point, to: Point) -> Vec<(f32, f32)> {
    let (dx, dy) = ((to.0 - from.0) as f32, (to.1 - from.1) as f32);
    let len = dx.hypot(dy);
    if len < 40. { return vec![(from.0 as f32, from.1 as f32), (to.0 as f32, to.1 as f32)]; }
    // Le creux est toujours du côté du haut de l'écran.
    let bend = (len * 0.14).min(44.) * if dx >= 0. { 1. } else { -1. };
    let c = (from.0 as f32 + dx / 2. + dy / len * bend, from.1 as f32 + dy / 2. - dx / len * bend);
    const N: i32 = 28;
    (0..=N).map(|i| {
        let t = i as f32 / N as f32;
        let (a, b, e) = ((1. - t) * (1. - t), 2. * t * (1. - t), t * t);
        (a * from.0 as f32 + b * c.0 + e * to.0 as f32, a * from.1 as f32 + b * c.1 + e * to.1 as f32)
    }).collect()
}

/// Un rond fait d'un geste, comme au feutre : il part en haut à droite, passe par la gauche et déborde un peu sur lui-même.
pub fn circle_curve(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<(f32, f32)> {
    // Toujours autour de ce qui est montré, jamais dessus.
    let (wide, tight) = ((rx.min(ry) * 0.24).clamp(3., 13.), 1.);
    const N: usize = 96;
    (0..=N).map(|i| {
        let t = i as f32 / N as f32;
        let angle = (-38. - 402. * t).to_radians();
        let out = tight + (wide - tight) * (1. - t).powf(1.4) + (t * 9.).sin() * 0.8;
        // Un peu carré : un geste autour d'un bouton large, sans couper ses coins.
        let square = |v: f32| v.signum() * v.abs().powf(0.8);
        (cx + (rx + out) * square(angle.cos()), cy + (ry + out) * square(angle.sin()))
    }).collect()
}

#[derive(Clone)]
pub struct Ink {
    pub(crate) start: Instant,
    pub(crate) approach: Duration,
    pub(crate) duration: Duration,
    points: Arc<[Point]>,
    lengths: Arc<[f32]>,
}

impl Ink {
    pub fn new(item: &AnnotationItem, start: Instant, glide_ms: u64) -> Option<Self> {
        let mut points = Vec::new();
        let mut arc = |x: f32, y: f32, rx: f32, ry: f32, from: f32, sweep: f32, segments| {
            for i in 0..=segments {
                let angle = (from + sweep * i as f32 / segments as f32).to_radians();
                points.push((
                    (x + rx * angle.cos()).round() as i32,
                    (y + ry * angle.sin()).round() as i32,
                ));
            }
        };
        match item {
            AnnotationItem::Box { x, y, width, height, .. } | AnnotationItem::Step { x, y, width, height, .. } | AnnotationItem::Spotlight { x, y, width, height, .. } => {
                let (x, y, w, h) = (
                    *x as f32,
                    *y as f32,
                    (*width).max(6) as f32,
                    (*height).max(6) as f32,
                );
                let r = corner(w, h, 1.);
                arc(x + r, y + r, r, r, 180., 90., 8);
                arc(x + w - r, y + r, r, r, 270., 90., 8);
                arc(x + w - r, y + h - r, r, r, 0., 90., 8);
                arc(x + r, y + h - r, r, r, 90., 90., 8);
                points.push(points[0]);
            }
            AnnotationItem::Circle { cx, cy, rx, ry, .. } => {
                points = circle_curve(*cx as f32, *cy as f32, rx.unsigned_abs().max(6) as f32, ry.unwrap_or(*rx).unsigned_abs().max(6) as f32).into_iter().map(|p| (p.0.round() as i32, p.1.round() as i32)).collect();
            }
            AnnotationItem::Arrow { from_x, from_y, to_x, to_y, .. } => points = arrow_points((*from_x, *from_y), (*to_x, *to_y)),
            AnnotationItem::Marker { x, y, width, height, lines, .. } => {
                let whole = [(*x, *y, *width, *height)];
                for l in if lines.is_empty() { &whole[..] } else { lines } { points.extend([(l.0, l.1 + l.3 / 2), (l.0 + l.2, l.1 + l.3 / 2)]); }
            }
            AnnotationItem::Line { points: path, .. } if path.len() <= 4096 => {
                points.clone_from(path)
            }
            _ => return None,
        }
        points.dedup();
        if points.len() < 2 {
            return None;
        }
        let mut lengths = vec![0.];
        for p in points.windows(2) {
            let dx = p[1].0 as f32 - p[0].0 as f32;
            let dy = p[1].1 as f32 - p[0].1 as f32;
            lengths.push(lengths.last()? + dx.hypot(dy));
        }
        let duration =
            Duration::from_millis((130. + *lengths.last()? * 0.35).clamp(170., 290.) as u64);
        Some(Self {
            start,
            approach: Duration::from_millis(glide_ms.clamp(60, 110)),
            duration,
            points: points.into(),
            lengths: lengths.into(),
        })
    }

    pub fn end(&self) -> Instant {
        self.start + self.approach + self.duration
    }

    pub fn progress(&self, now: Instant) -> f32 {
        let t = (now
            .saturating_duration_since(self.start + self.approach)
            .as_secs_f32()
            / self.duration.as_secs_f32())
        .min(1.);
        t * t * (3. - 2. * t)
    }

    // Arc length, rather than point count, keeps long straight segments at the same speed as curves.
    pub(crate) fn sample(&self, progress: f32) -> (usize, Point) {
        let total = self.lengths[self.lengths.len() - 1];
        let d = total * progress.clamp(0., 1.);
        let i = self
            .lengths
            .partition_point(|&v| v < d)
            .clamp(1, self.points.len() - 1);
        let f =
            (d - self.lengths[i - 1]) / (self.lengths[i] - self.lengths[i - 1]).max(f32::EPSILON);
        let mix = |a: i32, b: i32| (a as f32 + (b as f32 - a as f32) * f).round() as i32;
        let (a, b) = (self.points[i - 1], self.points[i]);
        (i, (mix(a.0, b.0), mix(a.1, b.1)))
    }

    /// Le chemin déjà parcouru.
    pub(super) fn trail(&self, progress: f32) -> Vec<Point> {
        let (i, tip) = self.sample(progress);
        let mut points = self.points[..i].to_vec();
        points.push(tip);
        points
    }

    /// Sans pointeur qui dessine : les marques apparaissent l'une après l'autre, en se chevauchant.
    pub fn chorus(items: &[AnnotationItem], now: Instant) -> Vec<Self> {
        items.iter().enumerate().map(|(i, item)| {
            // Une étiquette seule n'a pas de trait : elle suit le même rythme.
            let mut ink = Self::new(item, now, 85).unwrap_or(Self { start: now, approach: Duration::ZERO, duration: Duration::from_millis(1), points: [(0, 0), (1, 0)].into(), lengths: [0., 1.].into() });
            // Toutes finies en moins de 400 ms, qu'il y en ait deux ou huit.
            ink.start = now + Duration::from_millis((60 * i as u64).min(130 * i as u64 / (items.len() - 1).max(1) as u64));
            ink.approach = Duration::ZERO;
            ink.duration = ink.duration.min(Duration::from_millis(260));
            ink
        }).collect()
    }
}

#[test]
fn pen_and_ink_agree_across_uneven_intervals() {
    let now = Instant::now();
    let item = AnnotationItem::Line {
        points: vec![(-50, 20), (-50, 20), (-49, 20), (50, 20)],
        color: None,
        width: None,
    };
    let ink = Ink::new(&item, now, 160).unwrap();
    assert_eq!(ink.sample(ink.progress(now)).1, (-50, 20));
    let mid = now + ink.approach + ink.duration / 2;
    assert_eq!(ink.sample(ink.progress(mid)).1, (0, 20));
    assert_eq!(ink.trail(ink.progress(mid)).last(), Some(&(0, 20)));
    assert_eq!(ink.sample(ink.progress(ink.end())).1, (50, 20));
}

#[test]
fn marks_are_drawn_in_less_than_400_ms() {
    let now = Instant::now();
    let b = |i: i32| AnnotationItem::Box { x: 0, y: 60 * i, width: 1200, height: 700, color: None, label: None, fill_alpha: None };
    for n in 1..=8 { let all: Vec<_> = (0..n).map(b).collect(); assert!(Ink::chorus(&all, now).iter().all(|i| i.end() <= now + Duration::from_millis(400)), "{n}"); }
    assert!(Ink::new(&b(0), now, 500).unwrap().end() <= now + Duration::from_millis(400));
}
