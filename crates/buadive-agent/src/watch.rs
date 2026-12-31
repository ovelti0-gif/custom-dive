//! Attendre sans rien dépenser : le PC surveille quelques petites zones de l'écran et ne réveille Claude que si elles changent.
use std::time::{Duration, Instant};

/// Une zone réduite à une petite grille de gris.
type Glance = Vec<u8>;
const GRID: usize = 32;
/// Laisse passer un clignotement ou un compteur qui défile d'un chiffre.
const LEAST: Duration = Duration::from_millis(1_500);

fn shrink(bgra: &[u8], w: usize, h: usize) -> Glance {
    let (cols, rows) = (GRID.min(w), GRID.min(h));
    (0..cols * rows).map(|i| {
        let (cx, cy) = (i % cols, i / cols);
        let (x0, x1, y0, y1) = (cx * w / cols, ((cx + 1) * w / cols).max(cx * w / cols + 1), cy * h / rows, ((cy + 1) * h / rows).max(cy * h / rows + 1));
        let (mut s, mut n) = (0u32, 0u32);
        for y in (y0..y1).step_by(2) { for x in (x0..x1).step_by(2) { let p = &bgra[(y * w + x) * 4..]; s += p[0] as u32 + 2 * p[1] as u32 + p[2] as u32; n += 4; } }
        (s / n.max(1)) as u8
    }).collect()
}

/// Part de la zone qui a vraiment changé.
fn change(a: &Glance, b: &Glance) -> f32 {
    if a.len() != b.len() || a.is_empty() { return 1.; }
    a.iter().zip(b).filter(|(x, y)| x.abs_diff(**y) > 18).count() as f32 / a.len() as f32
}

/// Regarde quatre fois par seconde. Rend la phrase pour Claude.
pub fn areas(list: &[[i32; 4]], ms: u64, stop: &dyn Fn() -> bool) -> String {
    let look = |a: &[i32; 4]| buadive_cursor::capture_exact(a[0], a[1], a[2], a[3]).ok().map(|px| shrink(&px, a[2] as usize, a[3] as usize));
    run(list.len(), ms, &mut |i| look(&list[i]), &mut |d| std::thread::sleep(d), stop)
}

fn run(count: usize, ms: u64, look: &mut dyn FnMut(usize) -> Option<Glance>, sleep: &mut dyn FnMut(Duration), stop: &dyn Fn() -> bool) -> String {
    let began = Instant::now();
    let total = Duration::from_millis(ms);
    let step = Duration::from_millis(250);
    let mut spent = Duration::ZERO;
    buadive_core::daily::pause_until(Some(began + total));
    let first: Vec<Option<Glance>> = (0..count).map(&mut *look).collect();
    let mut last = first.clone();
    let mut out = None;
    while spent < total {
        sleep(step);
        spent += step;
        if stop() { out = Some("Waiting stopped: the user said stop or the window is gone.".to_string()); break; }
        if spent < LEAST { continue; }
        let now: Vec<Option<Glance>> = (0..count).map(&mut *look).collect();
        let changed: Vec<String> = (0..count).filter_map(|i| {
            let (f, l, n) = (first[i].as_ref()?, last[i].as_ref()?, now[i].as_ref()?);
            let much = change(f, n);
            // Différent du début, et stable depuis le dernier regard, ou très différent.
            (much > 0.04 && (change(l, n) < 0.02 || much > 0.25)).then(|| format!("area {} ({:.0} %)", i + 1, much * 100.))
        }).collect();
        last = now;
        if !changed.is_empty() { out = Some(format!("Changed after {:.0} s: {}. Look at it now.", spent.as_secs_f32(), changed.join(", "))); break; }
    }
    buadive_core::daily::pause_until(None);
    out.unwrap_or_else(|| format!("Nothing changed during {} s.", total.as_secs()))
}

#[test]
fn waiting_ends_only_on_a_real_and_stable_change() {
    let flat = |v: u8| -> Glance { vec![v; 1024] };
    let part = |n: usize| -> Glance { (0..1024).map(|i| if i < n { 200 } else { 40 }).collect() };
    let go = |frames: Vec<Glance>, ms: u64| {
        let mut k = 0;
        run(1, ms, &mut |_| { let f = frames[k.min(frames.len() - 1)].clone(); k += 1; Some(f) }, &mut |_| {}, &|| false)
    };
    assert!(go(vec![flat(40)], 4_000).starts_with("Nothing changed"));
    assert!(go(vec![part(0), part(10)], 4_000).starts_with("Nothing changed"), "a digit or a blink");
    assert!(go(vec![part(0), part(100), part(100), part(100)], 4_000).contains("area 1"));
    assert!(run(1, 60_000, &mut |_| Some(flat(1)), &mut |_| {}, &|| true).contains("stopped"));
    assert_eq!(buadive_core::daily::pause_left(), None);
}
