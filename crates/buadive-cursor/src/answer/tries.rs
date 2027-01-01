//! Deux ou trois styles côte à côte, numérotés, dessinés pour de vrai : il choisit en voyant.
use super::ink::{slab, Clip, Ink};
use super::view::{Tone, View};
use buadive_core::style::Look;
use std::time::Instant;
use tiny_skia::{Pixmap, PixmapPaint, Transform};

/// L'image des essais, sans fond. `width` : la largeur permise.
pub fn sheet(looks: &[Look], text: &str, k: f32, width: i32) -> Option<Pixmap> {
    let now = Instant::now();
    let gap = 14. * k;
    let one = ((width as f32 - gap * (looks.len() as f32 - 1.)) / looks.len().max(1) as f32).max(260. * k);
    let mut images = Vec::new();
    for l in looks {
        let mut b = l.bubble.clone();
        // Réduits à leur part de l'écran, sans toucher au style lui-même.
        b.width = b.width.min(one / k - 2. * b.padding[0] - 70.);
        let mut v = View::new(&b, k, (width * 2, 4000), Tone::DARK, text, true, false, now)?;
        images.push((v.image(now)?, v.margin()));
    }
    let badge = 30. * k;
    let w = images.iter().map(|i| i.0.width()).sum::<u32>() + (gap * (images.len() as f32 - 1.)) as u32;
    let h = images.iter().map(|i| i.0.height()).max()? + badge as u32;
    let mut out = Pixmap::new(w.min(8_000), h.min(4_000))?;
    let mut ink = Ink::new("");
    let mut x = 0;
    for (n, (p, m)) in images.iter().enumerate() {
        out.draw_pixmap(x, badge as i32, p.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
        // Le numéro garde toujours la même allure : il doit se lire quel que soit l'essai.
        let label = format!("{}  {}", n + 1, looks[n].name);
        let px = 14. * k;
        let wide = ink.width(&label, px, true) + 20. * k;
        let (bx, by, all) = (x as f32 + *m as f32, *m as f32 - 4. * k, Clip::all(out.height() as i32));
        slab(&mut out, (bx, by, wide, 25. * k), 12.5 * k, (12, 12, 14), 0.96, all);
        ink.draw(&mut out, &label, px, true, bx + 10. * k, by + 17.5 * k, (255, 255, 255), 1., all);
        x += p.width() as i32 + gap as i32;
    }
    Some(out)
}

#[cfg(windows)]
mod live {
    use super::*;
    use crate::panel::{escape_down, monitor_at, scale_at, Panel};
    use parking_lot::Mutex;
    use std::sync::mpsc;
    use std::time::Duration;
    static OPEN: Mutex<Option<mpsc::Sender<()>>> = Mutex::new(None);

    pub fn show(looks: Vec<Look>, text: String) -> bool {
        hide();
        let (tx, rx) = mpsc::channel::<()>();
        let (ready_tx, ready) = mpsc::channel();
        let started = std::thread::Builder::new().name("tries".into()).spawn(move || {
            let near = crate::cursor_pos().unwrap_or((0, 0));
            let Some(s) = monitor_at(near.0, near.1) else { return };
            let k = scale_at((s.0 + s.2) / 2, (s.1 + s.3) / 2);
            let Some(pix) = sheet(&looks, &text, k, ((s.2 - s.0) as f32 * 0.92) as i32) else { return };
            let Ok(panel) = Panel::new("CustomDiveTries", "Styles") else { return };
            panel.present((s.0 + s.2 - pix.width() as i32) / 2, (s.1 + s.3 - pix.height() as i32) / 2, &pix, 1.);
            panel.set_visible(true);
            panel.raise();
            drop(pix);
            let _ = ready_tx.send(());
            let end = Instant::now() + Duration::from_secs(120);
            // Fermée par son choix, par Échap, ou au bout de deux minutes.
            while Instant::now() < end && !escape_down() && matches!(rx.recv_timeout(Duration::from_millis(60)), Err(mpsc::RecvTimeoutError::Timeout)) { crate::panel::pump_messages(); }
            panel.set_visible(false);
        }).is_ok();
        *OPEN.lock() = Some(tx);
        started && ready.recv_timeout(Duration::from_secs(5)).is_ok()
    }
    pub fn hide() { OPEN.lock().take(); }
}
#[cfg(windows)]
pub use live::{hide as hide_tries, show as show_tries};
/// Les réponses à l'écran n'ont leur propre fenêtre que sous Windows.
#[cfg(not(windows))]
pub fn show_tries(_: Vec<Look>, _: String) -> bool { false }
#[cfg(not(windows))]
pub fn hide_tries() {}

#[test]
fn the_tries_are_numbered_and_fit_the_screen() {
    use buadive_core::config::AnswerStyle::*;
    let looks = [Look::of(Glass), Look::of(Clear), Look::of(Subtitle)];
    for width in [1000, 1800] {
        let p = sheet(&looks, "Voilà à quoi ressembleront mes **réponses**.", 1., width).unwrap();
        assert!(p.width() as i32 <= width + 40, "{} pour {width}", p.width());
        assert!(p.pixels().iter().filter(|p| p.alpha() > 0).count() > 5_000);
    }
}
