//! La marque suit ce qu'elle montre : fenêtre déplacée, page qui défile. Perdue de vue, elle s'efface.
//! Les pixels lus servent à cette comparaison et sont oubliés aussitôt : rien n'est enregistré ni envoyé.

pub const BINS: usize = 16;
pub type Row = [u8; BINS];

/// Chaque ligne de pixels réduite à seize clartés moyennes.
pub fn rows(bgra: &[u8], w: usize) -> Vec<Row> {
    if w < BINS { return Vec::new(); }
    bgra.chunks_exact(w * 4).map(|line| {
        let mut out = [0u8; BINS];
        for (b, o) in out.iter_mut().enumerate() {
            let (from, to) = (b * w / BINS, (b + 1) * w / BINS);
            let sum: u32 = line[from * 4..to * 4].chunks_exact(4).map(|p| (p[2] as u32 * 77 + p[1] as u32 * 150 + p[0] as u32 * 29) >> 8).sum();
            *o = (sum / (to - from) as u32) as u8;
        }
        out
    }).collect()
}

fn alike(a: &Row, b: &Row) -> bool { a.iter().zip(b).map(|(a, b)| a.abs_diff(*b) as u32).sum::<u32>() < 6 * BINS as u32 }

/// L'aspect de ce qui est montré. Seules les lignes qui portent un dessin comptent.
pub struct Template { rows: Vec<Row>, marks: Vec<usize> }
impl Template {
    pub fn new(rows: Vec<Row>) -> Option<Self> {
        let marks: Vec<usize> = (0..rows.len()).filter(|&i| {
            let (lo, hi) = rows[i].iter().fold((255, 0), |(l, h), v| (v.min(&l).to_owned(), v.max(&h).to_owned()));
            hi - lo > 14
        }).collect();
        (marks.len() >= 6).then_some(Self { rows, marks })
    }
    pub fn len(&self) -> usize { self.rows.len() }
    /// Part des lignes retrouvées si le modèle commence à `at`.
    pub fn score(&self, strip: &[Row], at: i32) -> f32 {
        let same = self.marks.iter().filter(|&&m| usize::try_from(at + m as i32).ok().and_then(|i| strip.get(i)).is_some_and(|r| alike(r, &self.rows[m]))).count();
        same as f32 / self.marks.len() as f32
    }
    /// Nouvelle place dans la bande. Deux endroits semblables : le plus proche, s'il est bien net, sinon rien.
    pub fn find(&self, strip: &[Row], near: i32) -> Option<i32> {
        let last = strip.len() as i32 - self.rows.len() as i32 / 2;
        let all: Vec<(i32, f32)> = (-(self.rows.len() as i32) / 2..last).map(|at| (at, self.score(strip, at))).filter(|s| s.1 >= 0.6).collect();
        let best = all.iter().copied().max_by(|a, b| a.1.total_cmp(&b.1).then((b.0 - near).abs().cmp(&(a.0 - near).abs())))?;
        let rivals = all.iter().filter(|s| (s.0 - best.0).abs() > 4 && s.1 > best.1 - 0.12);
        match rivals.min_by_key(|s| (s.0 - near).abs()) {
            None => Some(best.0),
            Some(_) if best.1 < 0.8 => None,
            Some(r) => Some(if (r.0 - near).abs() < (best.0 - near).abs() { r.0 } else { best.0 }),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seen { Still, Moved(i32, i32), Lost }

#[cfg(windows)]
pub use eye::Follow;
#[cfg(windows)]
mod eye {
    use super::{rows, Seen, Template};
    use crate::annotate::Area;
    use crate::screenshot::capture_exact;
    use windows::Win32::Foundation::{HWND, POINT, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible, WindowFromPoint, GA_ROOT};

    /// Hauteur et largeur du modèle, au plus.
    const TALL: i32 = 160;
    const WIDE: i32 = 360;
    /// Essais manqués de suite avant d'effacer : une bulle d'aide qui passe ne suffit pas.
    const PATIENCE: u32 = 4;

    pub struct Follow { hwnd: isize, window: Area, area: Area, column: (i32, i32), top: i32, template: Option<Template>, looks: u32, misses: u32 }

    fn window_rect(h: isize) -> Option<Area> {
        let mut r = RECT::default();
        unsafe {
            let h = HWND(h as *mut _);
            if IsIconic(h).as_bool() || !IsWindowVisible(h).as_bool() { return None; }
            GetWindowRect(h, &mut r).ok()?;
        }
        Some((r.left, r.top, r.right, r.bottom))
    }
    fn under(x: i32, y: i32) -> isize {
        unsafe { let h = WindowFromPoint(POINT { x, y }); let root = GetAncestor(h, GA_ROOT); if root.0.is_null() { h.0 as isize } else { root.0 as isize } }
    }
    fn ours(h: isize) -> bool { let mut pid = 0; unsafe { GetWindowThreadProcessId(HWND(h as *mut _), Some(&mut pid)); } pid == std::process::id() }

    impl Follow {
        /// `pixels` : les fenêtres de l'assistant sont bien absentes des captures.
        pub fn new(area: Area, pixels: bool) -> Option<Self> {
            let hwnd = under((area.0 + area.2) / 2, (area.1 + area.3) / 2);
            let window = window_rect(hwnd)?;
            let mut f = Self { hwnd, window, area, column: (0, 0), top: 0, template: None, looks: 0, misses: 0 };
            if pixels { f.learn(); }
            Some(f)
        }
        fn learn(&mut self) {
            let (l, t, r, b) = self.area;
            let left = (l - 24).max(self.window.0 + 8);
            let width = (r + 24).min(self.window.2 - 8).min(left + WIDE) - left;
            let middle = (t + b) / 2;
            let (top, bottom) = ((t - 14).max(middle - TALL / 2).max(self.window.1), (b + 14).min(middle + TALL / 2).min(self.window.3));
            if width < 48 || bottom - top < 16 { return; }
            self.column = (left, width);
            self.top = top;
            self.template = capture_exact(left, top, width, bottom - top).ok().and_then(|p| Template::new(rows(&p, width as usize)));
        }
        fn shift(&mut self, dx: i32, dy: i32) {
            for (v, d) in [(&mut self.area.0, dx), (&mut self.area.2, dx), (&mut self.area.1, dy), (&mut self.area.3, dy)] { *v += d; }
            self.column.0 += dx;
            self.top += dy;
        }
        fn missed(&mut self) -> Seen { self.misses += 1; if self.misses >= PATIENCE { Seen::Lost } else { Seen::Still } }

        pub fn look(&mut self) -> Seen {
            self.looks += 1;
            let Some(now) = window_rect(self.hwnd) else { return Seen::Lost };
            let was = self.window;
            if now != was {
                if (now.2 - now.0, now.3 - now.1) != (was.2 - was.0, was.3 - was.1) { return Seen::Lost; }
                self.window = now;
                let (dx, dy) = (now.0 - was.0, now.1 - was.1);
                self.shift(dx, dy);
                return Seen::Moved(dx, dy);
            }
            let middle = ((self.area.0 + self.area.2) / 2, (self.area.1 + self.area.3) / 2);
            if middle.1 < now.1 || middle.1 > now.3 { return Seen::Lost; }
            let top = under(middle.0, middle.1);
            if top != self.hwnd && !ours(top) { return self.missed(); }
            let Some(template) = &self.template else { self.misses = 0; return Seen::Still };
            let (left, width) = self.column;
            let Ok(here) = capture_exact(left, self.top, width, template.len() as i32) else { return Seen::Still };
            if template.score(&rows(&here, width as usize), 0) >= 0.6 { self.misses = 0; return Seen::Still; }
            let Ok(strip) = capture_exact(left, now.1, width, now.3 - now.1) else { return Seen::Still };
            match template.find(&rows(&strip, width as usize), self.top - now.1) {
                Some(at) => {
                    let dy = at + now.1 - self.top;
                    self.misses = 0;
                    if dy == 0 { return Seen::Still; }
                    self.shift(0, dy);
                    Seen::Moved(0, dy)
                }
                // Change dès le début : une vidéo ou une animation. Seule la fenêtre compte alors.
                None if self.looks <= 3 => { self.template = None; Seen::Still }
                None => self.missed(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une page de lignes toutes différentes, comme du texte.
    fn page(n: usize) -> Vec<Row> {
        (0..n).map(|y| std::array::from_fn(|b| if y % 28 < 14 { let n = (y as u32 * 16 + b as u32 + 7).wrapping_mul(2_654_435_761); (n >> 24) as u8 } else { 250 })).collect()
    }

    #[test]
    fn the_mark_finds_its_line_after_a_scroll() {
        let page = page(1600);
        let t = Template::new(page[600..660].to_vec()).unwrap();
        // La fenêtre montre 1000 lignes. La page monte de 137, puis descend de 80.
        assert!(t.score(&page[..1000], 600) > 0.99);
        assert_eq!(t.find(&page[137..1137], 600), Some(463));
        let mut down = vec![[250; BINS]; 80];
        down.extend_from_slice(&page[..920]);
        assert_eq!(t.find(&down, 600), Some(680));
        // Sortie de l'écran : perdue.
        assert_eq!(t.find(&page[700..1600], 600), None);
    }

    #[test]
    fn a_hover_does_not_lose_it_and_a_new_page_does() {
        let page = page(1000);
        let t = Template::new(page[300..380].to_vec()).unwrap();
        let mut hovered = page.clone();
        for r in &mut hovered[308..330] { for v in r.iter_mut() { *v = v.saturating_sub(40); } }
        assert!(t.score(&hovered, 300) >= 0.6);
        let other: Vec<Row> = (0..1000).map(|y| std::array::from_fn(|b| ((y * 31 + b * 17) % 255) as u8)).collect();
        assert_eq!(t.find(&other, 300), None);
    }

    #[test]
    fn identical_rows_keep_the_nearest_and_blank_areas_are_not_tracked() {
        let one = page(28);
        let list: Vec<Row> = (0..1008).map(|y| one[y % 28]).collect();
        let t = Template::new(list[280..336].to_vec()).unwrap();
        assert_eq!(t.find(&list[10..], 280), Some(270));
        assert!(Template::new(vec![[255; BINS]; 80]).is_none());
    }

    #[test]
    fn pixels_become_sixteen_values_per_row() {
        let mut p = vec![255u8; 32 * 2 * 4];
        p[..8].fill(0);
        let r = rows(&p, 32);
        assert_eq!((r.len(), r[0][0], r[0][1], r[1][0]), (2, 0, 255, 255));
    }
}
