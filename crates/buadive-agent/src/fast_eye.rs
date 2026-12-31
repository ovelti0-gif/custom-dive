//! « Œil rapide » : regarde l'écran en rafale sur le PC et réagit sans attendre le modèle.
//! Sert aux jeux où une case s'allume brièvement (Sequence Memory) et aux tests de réflexe.
use anyhow::{Result, bail};
use std::time::Duration;

type Pt = (i32, i32);

/// Image BGRA réduite et le rectangle d'écran qu'elle représente.
pub struct Frame {
    pub bgra: Vec<u8>,
    pub w: usize,
    pub h: usize,
    pub left: i32,
    pub top: i32,
    pub sw: i32,
    pub sh: i32,
}

pub trait Io {
    fn frame(&mut self) -> Result<Frame>;
    fn click(&mut self, at: Pt) -> Result<()>;
    fn key(&mut self, key: &str) -> Result<()>;
    fn now_ms(&self) -> u64;
    fn sleep(&mut self, ms: u64);
    fn cancelled(&self) -> bool;
    /// Couleur du feu, par le chemin le plus rapide disponible.
    fn glance(&mut self) -> Result<Light> { Ok(light(&self.frame()?)) }
    /// Clic le plus direct possible.
    fn strike(&mut self, at: Pt) -> Result<()> { self.click(at) }
    fn rest(&mut self) { self.sleep(2); }
}

/// Case blanche pleine et à peu près carrée.
#[derive(Debug, Clone, Copy)]
struct Tile {
    at: Pt,
    side: i32,
}

fn close(a: Pt, b: Pt, side: i32) -> bool {
    (a.0 - b.0).abs().max((a.1 - b.1).abs()) * 2 < side
}

fn tiles(f: &Frame) -> Vec<Tile> {
    let mut white: Vec<bool> = f.bgra.chunks_exact(4).take(f.w * f.h).map(|p| p[0].min(p[1]).min(p[2]) >= 225).collect();
    white.resize(f.w * f.h, false);
    let (min, max) = ((f.h * 45 / 1000).max(5), f.h * 45 / 100);
    let (mut found, mut stack) = (Vec::new(), Vec::new());
    for start in 0..white.len() {
        if !white[start] { continue; }
        white[start] = false;
        stack.push(start);
        let (mut x0, mut x1, mut y0, mut y1, mut n) = (f.w, 0, f.h, 0, 0usize);
        while let Some(i) = stack.pop() {
            let (x, y) = (i % f.w, i / f.w);
            x0 = x0.min(x); x1 = x1.max(x); y0 = y0.min(y); y1 = y1.max(y); n += 1;
            let mut visit = |j: usize| if white[j] { white[j] = false; stack.push(j); };
            if x > 0 { visit(i - 1); }
            if x + 1 < f.w { visit(i + 1); }
            if y > 0 { visit(i - f.w); }
            if y + 1 < f.h { visit(i + f.w); }
        }
        let (bw, bh) = (x1 - x0 + 1, y1 - y0 + 1);
        if bw < min || bh < min || bw > max || bh > max || bw * 4 < bh * 3 || bh * 4 < bw * 3 || n * 100 < bw * bh * 82 { continue; }
        let at = (
            f.left + ((x0 + x1 + 1) as i32 * f.sw) / (2 * f.w as i32),
            f.top + ((y0 + y1 + 1) as i32 * f.sh) / (2 * f.h as i32),
        );
        found.push(Tile { at, side: bw as i32 * f.sw / f.w as i32 });
    }
    found
}

struct Lit { tile: Tile, since: u64, absent: u8, counted: bool }

/// Attend une séquence complète. Renvoie les cases dans l'ordre, ou rien si le jeu s'est arrêté.
fn watch(io: &mut dyn Io, previous: &[Pt], echo: Option<Pt>, deadline: u64) -> Result<Option<Vec<Pt>>> {
    const FADE: u64 = 300;
    const GAVE_UP: u64 = 8_000;
    const FIXED: u64 = 2_500;
    let start = io.now_ms();
    let mut last = start;
    let mut first = true;
    let mut lit: Vec<Lit> = Vec::new();
    let mut seen: Vec<Pt> = Vec::new();
    loop {
        if io.cancelled() { bail!("Cancelled by user"); }
        let now_tiles = tiles(&io.frame()?);
        let now = io.now_ms();
        for l in &mut lit {
            if now_tiles.iter().any(|t| close(t.at, l.tile.at, l.tile.side)) { l.absent = 0 } else { l.absent += 1 }
        }
        lit.retain(|l| {
            if l.absent >= 2 && l.counted { last = now; }
            l.absent < 2
        });
        for tile in now_tiles {
            if lit.iter().any(|l| close(tile.at, l.tile.at, l.tile.side)) { continue; }
            // Déjà blanc au départ, ou simple effet visuel de notre dernier clic.
            let ours = echo.is_some_and(|e| close(e, tile.at, tile.side)) && now < start + FADE;
            let counted = !first && !ours;
            if counted { seen.push(tile.at); last = now; }
            lit.push(Lit { tile, since: now, absent: 0, counted });
        }
        for l in &mut lit {
            if l.counted && now > l.since + FIXED {
                // Un vrai élément de la page, pas un flash.
                l.counted = false;
                if let Some(i) = seen.iter().rposition(|p| *p == l.tile.at) { seen.remove(i); }
            }
        }
        first = false;
        let quiet = now.saturating_sub(last);
        if !seen.is_empty() && !lit.iter().any(|l| l.counted) {
            let complete = seen.len() == previous.len() + 1;
            if quiet >= if complete && !previous.is_empty() { 700 } else { 1_300 } {
                // La suite reprend toujours la précédente : un flash manqué se retrouve.
                if !complete && !previous.is_empty() {
                    let new = seen[seen.len() - 1];
                    seen = previous.to_vec();
                    seen.push(new);
                }
                return Ok(Some(seen));
            }
        }
        if seen.is_empty() && quiet > GAVE_UP || now > deadline { return Ok(None); }
        io.sleep(8);
    }
}

/// Joue à Sequence Memory. Renvoie le nombre de niveaux joués.
pub fn sequence(io: &mut dyn Io, begin: Option<Pt>, rounds: usize) -> Result<usize> {
    let deadline = io.now_ms() + 900_000;
    if let Some(at) = begin { io.click(at)?; io.sleep(60); }
    let mut previous: Vec<Pt> = Vec::new();
    let mut echo = begin;
    for level in 0..rounds {
        let Some(order) = watch(io, &previous, echo, deadline)? else { return Ok(level) };
        for at in &order {
            if io.cancelled() { bail!("Cancelled by user"); }
            io.click(*at)?;
            io.sleep(110);
        }
        echo = order.last().copied();
        previous = order;
    }
    Ok(rounds)
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Light { Red, Green, Other }

fn light(f: &Frame) -> Light {
    light_in(f, (f.w * 3 / 10, f.h / 4, f.w * 7 / 10, f.h * 9 / 20), 3)
}

fn light_in(f: &Frame, area: (usize, usize, usize, usize), step: usize) -> Light {
    let (mut red, mut green, mut n) = (0, 0, 0);
    for y in (area.1..area.3).step_by(step) {
        for x in (area.0..area.2).step_by(step) {
            let p = &f.bgra[(y * f.w + x) * 4..];
            let (b, g, r) = (p[0] as i32, p[1] as i32, p[2] as i32);
            n += 1;
            green += (g > r + 50 && g > b + 50) as i32;
            red += (r > g + 80 && r > b + 60) as i32;
        }
    }
    if green * 10 > n * 6 { Light::Green } else if red * 10 > n * 6 { Light::Red } else { Light::Other }
}

/// Clique dès que la zone centrale passe au vert. Renvoie les temps mesurés sur le PC.
pub fn reaction(io: &mut dyn Io, rounds: usize) -> Result<Vec<u64>> {
    let mut times = Vec::new();
    let f = io.frame()?;
    let at = (f.left + f.sw / 2, f.top + f.sh * 35 / 100);
    if light(&f) == Light::Other { io.click(at)?; io.sleep(150); }
    let (mut since, mut idle, mut nudges) = (io.now_ms(), None, 0);
    while times.len() < rounds {
        if io.cancelled() { bail!("Cancelled by user"); }
        let now = io.now_ms();
        match io.glance()? {
            Light::Green => {
                let seen = io.now_ms();
                io.strike(at)?;
                times.push(io.now_ms() - seen);
                io.sleep(500);
                if times.len() < rounds { io.click(at)?; io.sleep(150); }
                (since, idle, nudges) = (io.now_ms(), None, 0);
            }
            _ if now > since + 15_000 => break,
            Light::Red => { idle = None; io.rest(); }
            // Ni rouge ni vert : la partie attend un clic, ou elle est finie.
            Light::Other => {
                if now > *idle.get_or_insert(now) + 1_200 {
                    if nudges == 2 { break; }
                    io.click(at)?;
                    io.sleep(150);
                    (idle, nudges) = (None, nudges + 1);
                }
                io.rest();
            }
        }
    }
    Ok(times)
}

/// Règle écrite par le modèle : « quand cette couleur est là, fais ça ».
#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    pub rgb: [i32; 3],
    pub tolerance: i32,
    /// Zone à surveiller, en pixels d'écran.
    pub area: Option<[i32; 4]>,
    pub min_size: i32,
    pub max_size: i32,
    /// `None` : clic au centre de la forme.
    pub key: Option<String>,
    /// Agit seulement quand la forme arrive, pas tant qu'elle reste.
    pub on_appear: bool,
    pub cooldown_ms: u64,
}

fn parse_color(v: &serde_json::Value) -> Option<[i32; 3]> {
    if let Some(a) = v.as_array() {
        let c: Vec<i32> = a.iter().filter_map(|n| n.as_i64().map(|n| n.clamp(0, 255) as i32)).collect();
        return c.try_into().ok();
    }
    let hex = v.as_str()?.trim().trim_start_matches('#');
    if hex.len() != 6 || !hex.is_ascii() { return None; }
    let part = |i: usize| i32::from_str_radix(&hex[i..i + 2], 16).ok();
    Some([part(0)?, part(2)?, part(4)?])
}

/// Touches de jeu seulement : jamais Entrée, Échap, Suppr ni raccourci.
fn game_key(key: &str) -> bool {
    let k = key.trim().to_ascii_lowercase();
    k.len() == 1 && k.bytes().all(|b| b.is_ascii_alphanumeric()) || matches!(k.as_str(), "space" | "up" | "down" | "left" | "right")
}

pub fn parse_rules(args: &serde_json::Value) -> Result<Vec<Rule>> {
    let list = args.get("rules").and_then(|r| r.as_array()).filter(|r| !r.is_empty() && r.len() <= 8);
    let Some(list) = list else { bail!("mode \"rules\" needs 1 to 8 rules") };
    list.iter().map(|r| {
        let Some(rgb) = r.get("color").and_then(parse_color) else { bail!("each rule needs color \"#RRGGBB\"") };
        let int = |k: &str, d: i64, lo: i64, hi: i64| r.get(k).and_then(|v| v.as_i64()).unwrap_or(d).clamp(lo, hi);
        let key = r.get("key").and_then(|v| v.as_str()).map(|k| k.trim().to_ascii_lowercase()).filter(|k| !k.is_empty());
        if key.as_deref().is_some_and(|k| !game_key(k)) { bail!("rule key must be a letter, a digit, space or an arrow"); }
        let area = match r.get("area").and_then(|a| a.as_array()) {
            Some(a) => {
                let a: Vec<i32> = a.iter().filter_map(|n| n.as_i64().map(|n| n as i32)).collect();
                let Ok([x0, y0, x1, y1]) = <[i32; 4]>::try_from(a) else { bail!("area is [left,top,right,bottom]") };
                if x1 <= x0 || y1 <= y0 { bail!("area is empty"); }
                Some([x0, y0, x1, y1])
            }
            None => None,
        };
        Ok(Rule {
            rgb, area, key,
            tolerance: int("tolerance", 36, 4, 120) as i32,
            min_size: int("min_size", 14, 4, 2_000) as i32,
            max_size: int("max_size", 420, 6, 4_000) as i32,
            on_appear: r.get("on").and_then(|v| v.as_str()) == Some("appear"),
            cooldown_ms: int("cooldown_ms", 220, 30, 10_000) as u64,
        })
    }).collect()
}

/// Formes de la couleur demandée, de la plus grande à la plus petite.
fn shapes(f: &Frame, r: &Rule) -> Vec<Tile> {
    let sx = |x: usize| f.left + (x as i32 * f.sw) / f.w as i32;
    let sy = |y: usize| f.top + (y as i32 * f.sh) / f.h as i32;
    let mut on: Vec<bool> = (0..f.w * f.h).map(|i| {
        let (x, y) = (sx(i % f.w), sy(i / f.w));
        if r.area.is_some_and(|a| x < a[0] || y < a[1] || x >= a[2] || y >= a[3]) { return false; }
        let p = &f.bgra[i * 4..];
        (p[2] as i32 - r.rgb[0]).abs().max((p[1] as i32 - r.rgb[1]).abs()).max((p[0] as i32 - r.rgb[2]).abs()) <= r.tolerance
    }).collect();
    let (mut found, mut stack) = (Vec::new(), Vec::new());
    for start in 0..on.len() {
        if !on[start] { continue; }
        on[start] = false;
        stack.push(start);
        let (mut x0, mut x1, mut y0, mut y1) = (f.w, 0, f.h, 0);
        while let Some(i) = stack.pop() {
            let (x, y) = (i % f.w, i / f.w);
            x0 = x0.min(x); x1 = x1.max(x); y0 = y0.min(y); y1 = y1.max(y);
            let mut visit = |j: usize| if on[j] { on[j] = false; stack.push(j); };
            if x > 0 { visit(i - 1); }
            if x + 1 < f.w { visit(i + 1); }
            if y > 0 { visit(i - f.w); }
            if y + 1 < f.h { visit(i + f.w); }
        }
        let side = (sx(x1 + 1) - sx(x0)).max(sy(y1 + 1) - sy(y0));
        if side < r.min_size || side > r.max_size { continue; }
        found.push(Tile { at: ((sx(x0) + sx(x1 + 1)) / 2, (sy(y0) + sy(y1 + 1)) / 2), side });
    }
    found.sort_by_key(|t| -t.side);
    found
}

/// Applique les règles en boucle. Renvoie le nombre d'actions faites.
pub fn rules(io: &mut dyn Io, begin: Option<Pt>, rules: &[Rule], seconds: u64, max_actions: usize) -> Result<usize> {
    const IDLE: u64 = 12_000;
    if let Some(at) = begin { io.click(at)?; io.sleep(60); }
    let start = io.now_ms();
    let mut last_action = start;
    let mut done = 0;
    let mut there = vec![false; rules.len()];
    let mut pressed = vec![0u64; rules.len()];
    let mut clicked: Vec<(Pt, i32, u64)> = Vec::new();
    while done < max_actions && io.now_ms() < start + seconds * 1_000 && io.now_ms() < last_action + IDLE {
        if io.cancelled() { bail!("Cancelled by user"); }
        let f = io.frame()?;
        for (i, r) in rules.iter().enumerate() {
            let found = shapes(&f, r);
            let now = io.now_ms();
            let arrived = !there[i];
            there[i] = !found.is_empty();
            if found.is_empty() || (r.on_appear && !arrived) { continue; }
            if let Some(key) = &r.key {
                if pressed[i] != 0 && now < pressed[i] + r.cooldown_ms { continue; }
                io.key(key)?;
                pressed[i] = now;
            } else {
                clicked.retain(|c| now < c.2 + r.cooldown_ms);
                let Some(t) = found.iter().find(|t| !clicked.iter().any(|c| close(c.0, t.at, c.1.max(t.side)))) else { continue };
                io.click(t.at)?;
                clicked.push((t.at, t.side, now));
            }
            done += 1;
            last_action = now;
            // L'image a changé : on reprend avec une neuve.
            break;
        }
        io.sleep(2);
    }
    Ok(done)
}

/// Écran et souris réels.
pub struct Screen<F: Fn() -> bool> {
    pub fine: bool,
    pub window: isize,
    pub rect: (i32, i32, i32, i32),
    pub stop: F,
    pub t0: std::time::Instant,
    pub watch: Option<Watch>,
}

/// Petit coin du feu, livré par la carte graphique dès qu'il change.
#[derive(Default)]
pub struct Watch {
    #[cfg(windows)]
    camera: Option<buadive_cursor::FastCamera>,
    seen: Option<Light>,
    checked: u64,
}

impl Watch {
    pub fn open(rect: (i32, i32, i32, i32)) -> Self {
        let _ = rect;
        #[cfg(windows)]
        {
            // À gauche du texte, à la hauteur du clic.
            let spot = (rect.0 + rect.2 * 30 / 100, rect.1 + rect.3 * 35 / 100 - 24, 48, 48);
            let camera = buadive_cursor::FastCamera::patch(spot, (12, 12)).inspect_err(|e| tracing::warn!("Fast light unavailable: {e:#}")).ok();
            return Self { camera, ..Self::default() };
        }
        #[cfg(not(windows))]
        Self::default()
    }
    pub fn kind(&self) -> &'static str {
        #[cfg(windows)]
        if self.camera.is_some() { return "fast"; }
        "slow"
    }
}

impl<F: Fn() -> bool> Io for Screen<F> {
    #[cfg(windows)]
    fn glance(&mut self) -> Result<Light> {
        let now = self.now_ms();
        if let Some(watch) = &mut self.watch && let Some(camera) = &mut watch.camera {
            // Une photo classique au départ, puis de temps en temps par sécurité.
            if watch.seen.is_some() && now < watch.checked + 2_500 {
                match camera.next(8) {
                    Ok(Some((bgra, _))) => {
                        let f = Frame { bgra, w: 12, h: 12, left: 0, top: 0, sw: 12, sh: 12 };
                        watch.seen = Some(light_in(&f, (0, 0, 12, 12), 1));
                    }
                    Ok(None) => {}
                    Err(e) => { tracing::warn!("Fast light lost: {e:#}"); watch.camera = None; }
                }
                if let Some(seen) = watch.seen { return Ok(seen); }
            }
        }
        let seen = light(&self.frame()?);
        if let Some(watch) = &mut self.watch { (watch.seen, watch.checked) = (Some(seen), now); }
        Ok(seen)
    }
    #[cfg(windows)]
    fn strike(&mut self, at: Pt) -> Result<()> { buadive_cursor::tap(at.0, at.1) }
    fn rest(&mut self) {
        // La caméra rapide attend déjà la prochaine image.
        #[cfg(windows)]
        if self.watch.as_ref().is_some_and(|w| w.camera.is_some()) { return; }
        self.sleep(2);
    }
    fn frame(&mut self) -> Result<Frame> {
        let (left, top, width, height) = self.rect;
        let f = buadive_cursor::capture_raw_bgra_frame(
            if self.fine { buadive_cursor::ScreenResolution::P360 } else { buadive_cursor::ScreenResolution::P240 },
            buadive_cursor::ScreenshotScope::Region { left, top, width, height },
        )?;
        Ok(Frame { bgra: f.bgra, w: f.width as usize, h: f.height as usize, left, top, sw: width, sh: height })
    }
    fn click(&mut self, at: Pt) -> Result<()> {
        buadive_cursor::mouse_click(self.window, at.0, at.1, false, false)
    }
    fn key(&mut self, key: &str) -> Result<()> { buadive_cursor::send_hotkey(key) }
    fn now_ms(&self) -> u64 { self.t0.elapsed().as_millis() as u64 }
    fn sleep(&mut self, ms: u64) { std::thread::sleep(Duration::from_millis(ms)); }
    fn cancelled(&self) -> bool { (self.stop)() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Faux Sequence Memory : grille 3x3, flashs blancs de 400 ms, pause de 1 s entre les niveaux.
    struct Game { t: u64, order: Vec<usize>, level: usize, shown_at: u64, typed: usize, echo: Option<(usize, u64)>, lost: bool, started: bool, drop: Option<(usize, usize)> }
    const FLASH: u64 = 400;
    const STEP: u64 = 520;

    impl Game {
        fn new() -> Self {
            Game { t: 0, order: vec![4, 4, 0, 8, 1, 1, 1, 5, 3, 7, 2, 6, 6, 0, 4], level: 1, shown_at: 0, typed: 0, echo: None, lost: false, started: false, drop: None }
        }
        fn center(cell: usize) -> Pt { (760 + 200 * (cell % 3) as i32, 300 + 200 * (cell / 3) as i32) }
        fn on(&self) -> Vec<usize> {
            let mut on = Vec::new();
            if self.started && !self.lost && self.t >= self.shown_at {
                let i = ((self.t - self.shown_at) / STEP) as usize;
                if i < self.level && (self.t - self.shown_at) % STEP < FLASH && self.drop != Some((self.level, i)) { on.push(self.order[i]); }
            }
            if let Some((c, at)) = self.echo { if self.t < at + 150 { on.push(c); } }
            on
        }
    }

    impl Io for Game {
        fn frame(&mut self) -> Result<Frame> {
            self.t += 16;
            let (w, h) = (426usize, 240usize);
            let mut bgra = [200u8, 135, 43, 255].repeat(w * h);
            let mut fill = |x0: i32, y0: i32, x1: i32, y1: i32| for y in y0 * 240 / 1080..y1 * 240 / 1080 { for x in x0 * 426 / 1920..x1 * 426 / 1920 {
                bgra[(y as usize * w + x as usize) * 4..][..3].fill(255);
            }};
            fill(0, 0, 1920, 90); // barre du site
            fill(100, 900, 200, 1000); // carré blanc fixe
            for c in self.on() { let (x, y) = Game::center(c); fill(x - 90, y - 90, x + 90, y + 90); }
            Ok(Frame { bgra, w, h, left: 0, top: 0, sw: 1920, sh: 1080 })
        }
        fn click(&mut self, at: Pt) -> Result<()> {
            if !self.started { self.started = true; self.shown_at = self.t + 500; return Ok(()); }
            let shown = self.t >= self.shown_at + STEP * self.level as u64 - (STEP - FLASH);
            let cell = (0..9).find(|c| close(Game::center(*c), at, 180)).expect("clic hors de la grille");
            if !shown || self.order[self.typed] != cell { self.lost = true; return Ok(()); }
            self.echo = Some((cell, self.t));
            self.typed += 1;
            if self.typed == self.level { self.level += 1; self.typed = 0; self.shown_at = self.t + 1_000; }
            Ok(())
        }
        fn key(&mut self, _: &str) -> Result<()> { unreachable!() }
        fn now_ms(&self) -> u64 { self.t }
        fn sleep(&mut self, ms: u64) { self.t += ms; }
        fn cancelled(&self) -> bool { false }
    }

    #[test]
    fn plays_twelve_levels_with_repeated_tiles() {
        let mut g = Game::new();
        assert_eq!(sequence(&mut g, Some((960, 700)), 12).unwrap(), 12);
        assert!(!g.lost);
        assert_eq!(g.level, 13);
    }

    #[test]
    fn recovers_a_missed_flash_from_the_previous_level() {
        let mut g = Game::new();
        g.drop = Some((5, 2));
        assert_eq!(sequence(&mut g, Some((960, 700)), 8).unwrap(), 8);
        assert!(!g.lost);
    }

    #[test]
    fn stops_when_the_game_is_over() {
        let mut g = Game::new();
        g.started = true;
        g.lost = true;
        assert_eq!(sequence(&mut g, None, 5).unwrap(), 0);
    }

    struct Lights { t: u64, green_at: u64, state: u8, bad: bool }
    impl Io for Lights {
        fn frame(&mut self) -> Result<Frame> {
            self.t += 10;
            let c: [u8; 4] = match self.state { 1 if self.t >= self.green_at => [106, 219, 75, 255], 1 => [54, 38, 206, 255], _ => [209, 135, 43, 255] };
            Ok(Frame { bgra: c.repeat(426 * 240), w: 426, h: 240, left: 0, top: 0, sw: 1920, sh: 1080 })
        }
        fn click(&mut self, _: Pt) -> Result<()> {
            if self.state == 1 { if self.t < self.green_at { self.bad = true; } self.state = 0; } else { self.state = 1; self.green_at = self.t + 2_000; }
            Ok(())
        }
        fn key(&mut self, _: &str) -> Result<()> { unreachable!() }
        fn now_ms(&self) -> u64 { self.t }
        fn sleep(&mut self, ms: u64) { self.t += ms; }
        fn cancelled(&self) -> bool { false }
    }

    #[test]
    fn clicks_only_when_the_light_is_green() {
        let mut l = Lights { t: 0, green_at: 0, state: 0, bad: false };
        assert_eq!(reaction(&mut l, 5).unwrap().len(), 5);
        assert!(!l.bad);
    }

    /// Faux Aim Trainer : 30 cibles rouges, une à la fois.
    struct Aim { t: u64, hits: usize, missed: usize, at: Pt }
    impl Io for Aim {
        fn frame(&mut self) -> Result<Frame> {
            self.t += 16;
            let (w, h) = (640usize, 360usize);
            let mut bgra = [209u8, 135, 43, 255].repeat(w * h);
            if self.hits < 30 { for y in 0..h { for x in 0..w {
                let (dx, dy) = (x as i32 * 3 - self.at.0, y as i32 * 3 - self.at.1);
                if dx * dx + dy * dy < 45 * 45 { bgra[(y * w + x) * 4..][..3].copy_from_slice(&[40, 50, 220]); }
            }}}
            Ok(Frame { bgra, w, h, left: 0, top: 0, sw: 1920, sh: 1080 })
        }
        fn click(&mut self, p: Pt) -> Result<()> {
            let (dx, dy) = (p.0 - self.at.0, p.1 - self.at.1);
            if dx * dx + dy * dy < 45 * 45 {
                self.hits += 1;
                let n = self.hits as i32;
                self.at = (200 + n * 397 % 1500, 200 + n * 211 % 700);
            } else { self.missed += 1; }
            Ok(())
        }
        fn key(&mut self, _: &str) -> Result<()> { unreachable!() }
        fn now_ms(&self) -> u64 { self.t }
        fn sleep(&mut self, ms: u64) { self.t += ms; }
        fn cancelled(&self) -> bool { false }
    }

    #[test]
    fn learned_rule_hits_every_target() {
        let r = parse_rules(&serde_json::json!({"rules": [{"color": "#DC3228"}]})).unwrap();
        let mut a = Aim { t: 0, hits: 0, missed: 0, at: (900, 500) };
        assert_eq!(rules(&mut a, None, &r, 60, 30).unwrap(), 30);
        assert_eq!((a.hits, a.missed), (30, 0));
        assert!(a.t < 30 * 60, "{} ms", a.t);
    }

    /// Deux couloirs : une note verte arrive dans la zone, il faut sa touche, une seule fois.
    struct Lanes { t: u64, keys: Vec<(u64, String)> }
    impl Io for Lanes {
        fn frame(&mut self) -> Result<Frame> {
            self.t += 16;
            let (w, h) = (640usize, 360usize);
            let mut bgra = [10u8, 10, 10, 255].repeat(w * h);
            let beat = self.t / 400;
            if beat > 0 && beat <= 10 && self.t % 400 < 200 {
                let x0 = if beat % 2 == 0 { 200 } else { 400 };
                for y in 300..320 { for x in x0..x0 + 20 { bgra[(y * w + x) * 4..][..3].copy_from_slice(&[60, 220, 60]); } }
            }
            Ok(Frame { bgra, w, h, left: 0, top: 0, sw: 1920, sh: 1080 })
        }
        fn click(&mut self, _: Pt) -> Result<()> { unreachable!() }
        fn key(&mut self, k: &str) -> Result<()> { self.keys.push((self.t, k.into())); Ok(()) }
        fn now_ms(&self) -> u64 { self.t }
        fn sleep(&mut self, ms: u64) { self.t += ms; }
        fn cancelled(&self) -> bool { false }
    }

    #[test]
    fn learned_rules_press_the_right_key_once_per_note() {
        let r = parse_rules(&serde_json::json!({"rules": [
            {"color": [60, 220, 60], "area": [500, 850, 760, 1000], "key": "d", "on": "appear"},
            {"color": [60, 220, 60], "area": [1100, 850, 1360, 1000], "key": "k", "on": "appear"}]})).unwrap();
        let mut l = Lanes { t: 0, keys: vec![] };
        assert_eq!(rules(&mut l, None, &r, 6, 50).unwrap(), 10);
        assert!(l.keys.iter().enumerate().all(|(i, (_, k))| k == if i % 2 == 0 { "k" } else { "d" }), "{:?}", l.keys);
    }

    #[test]
    fn rules_refuse_risky_keys_and_bad_input() {
        for bad in [serde_json::json!({}), serde_json::json!({"rules": []}), serde_json::json!({"rules": [{"color": "red"}]}),
            serde_json::json!({"rules": [{"color": "#FF0000", "key": "enter"}]}), serde_json::json!({"rules": [{"color": "#FF0000", "key": "alt+f4"}]}),
            serde_json::json!({"rules": [{"color": "#FF0000", "area": [10, 10, 5, 50]}]})] {
            assert!(parse_rules(&bad).is_err(), "{bad}");
        }
    }
}
